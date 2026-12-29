//! S3 mit Signatur Version 4, nur was Suchlage braucht: `HEAD`, `GET`, `PUT` und `DELETE` eines Objekts im
//! Path-Style (`<endpoint>/<bucket>/<key>`) und die Liste eines Buckets. Kein AWS-SDK: Das zöge einen zweiten HTTP- und
//! TLS-Stack herein. Die Signatur ist eine reine Funktion und gegen die AWS-Testvektoren geprüft.

use chrono::{DateTime, Utc};
use sha2::{Digest, Sha256};

use crate::error::AppError;

/// SHA-256 des leeren Bodys.
pub const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

#[derive(Debug, Clone, PartialEq)]
pub struct Credentials {
    pub access_key_id: String,
    pub secret_access_key: String,
}

/// Bucket an einem S3-Endpunkt.
#[derive(Debug, Clone, PartialEq)]
pub struct Bucket {
    /// Ohne Schrägstrich am Ende, z. B. `http://fotos:3900`.
    pub endpoint: String,
    pub name: String,
    pub region: String,
}

const BLOCK: usize = 64;

/// HMAC-SHA256 (RFC 2104).
fn hmac(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut block = [0u8; BLOCK];
    if key.len() > BLOCK {
        block[..32].copy_from_slice(&Sha256::digest(key));
    } else {
        block[..key.len()].copy_from_slice(key);
    }
    let pad = |byte: u8| block.map(|b| b ^ byte);
    let inner = Sha256::new()
        .chain_update(pad(0x36))
        .chain_update(data)
        .finalize();
    Sha256::new()
        .chain_update(pad(0x5c))
        .chain_update(inner)
        .finalize()
        .into()
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

/// URI-Kodierung nach AWS: alles außer `A–Z a–z 0–9 - _ . ~` (und `/` im Pfad) als `%XX`.
pub fn uri_encode(value: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(value.len());
    for b in value.bytes() {
        let unreserved = b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~');
        if unreserved || (keep_slash && b == b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Eine zu signierende Anfrage. `path` ist schon kodiert, `headers` haben kleine Namen und
/// enthalten `host` und `x-amz-date`.
pub struct Canonical<'a> {
    pub method: &'a str,
    pub path: &'a str,
    pub query: &'a [(String, String)],
    pub headers: &'a [(String, String)],
    pub payload_sha256: &'a str,
}

/// Query-Parameter kodiert und sortiert, wie sie signiert und verschickt werden.
fn canonical_query(query: &[(String, String)]) -> String {
    let mut query: Vec<(String, String)> = query
        .iter()
        .map(|(k, v)| (uri_encode(k, false), uri_encode(v, false)))
        .collect();
    query.sort();
    query
        .iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&")
}

fn canonical_request(r: &Canonical) -> (String, String) {
    let query = canonical_query(r.query);
    let mut headers: Vec<(String, String)> = r
        .headers
        .iter()
        .map(|(k, v)| (k.to_ascii_lowercase(), v.trim().to_string()))
        .collect();
    headers.sort();
    let signed = headers
        .iter()
        .map(|(k, _)| k.as_str())
        .collect::<Vec<_>>()
        .join(";");
    let lines: String = headers.iter().map(|(k, v)| format!("{k}:{v}\n")).collect();
    let request = format!(
        "{}\n{}\n{}\n{}\n{}\n{}",
        r.method, r.path, query, lines, signed, r.payload_sha256
    );
    (request, signed)
}

/// Wert des `Authorization`-Headers.
pub fn authorization(
    r: &Canonical,
    creds: &Credentials,
    region: &str,
    service: &str,
    at: DateTime<Utc>,
) -> String {
    let (request, signed) = canonical_request(r);
    let date = at.format("%Y%m%d").to_string();
    let amz_date = at.format("%Y%m%dT%H%M%SZ").to_string();
    let scope = format!("{date}/{region}/{service}/aws4_request");
    let to_sign = format!(
        "AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}",
        sha256_hex(request.as_bytes())
    );
    let key = [region, service, "aws4_request"].iter().fold(
        hmac(
            format!("AWS4{}", creds.secret_access_key).as_bytes(),
            date.as_bytes(),
        ),
        |key, part| hmac(&key, part.as_bytes()),
    );
    let signature = hex::encode(hmac(&key, to_sign.as_bytes()));
    format!(
        "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed}, Signature={signature}",
        creds.access_key_id
    )
}

fn unreachable(e: reqwest::Error) -> AppError {
    tracing::warn!(error = %e, "Fotospeicher nicht erreichbar");
    AppError::Unavailable("Fotospeicher nicht erreichbar".into())
}

/// Signierte Anfrage an ein Objekt; `body` mit Inhaltstyp nur bei `PUT`, `extra` wird mitsigniert.
async fn send(
    http: &reqwest::Client,
    bucket: &Bucket,
    creds: &Credentials,
    method: reqwest::Method,
    key: &str,
    body: Option<(Vec<u8>, &str)>,
    extra: Vec<(String, String)>,
) -> Result<reqwest::Response, AppError> {
    let path = format!(
        "/{}/{}",
        uri_encode(&bucket.name, false),
        uri_encode(key, true)
    );
    request(http, bucket, creds, method, &path, &[], body, extra).await
}

/// Signierte Anfrage an einen schon kodierten Pfad.
#[expect(clippy::too_many_arguments, reason = "nur `send` und `list` rufen sie")]
async fn request(
    http: &reqwest::Client,
    bucket: &Bucket,
    creds: &Credentials,
    method: reqwest::Method,
    path: &str,
    query: &[(String, String)],
    body: Option<(Vec<u8>, &str)>,
    extra: Vec<(String, String)>,
) -> Result<reqwest::Response, AppError> {
    let mut url = url::Url::parse(&format!("{}{path}", bucket.endpoint))
        .map_err(|_| AppError::Unavailable("S3-Adresse des Fotospeichers ungültig".into()))?;
    if !query.is_empty() {
        url.set_query(Some(&canonical_query(query)));
    }
    let host = match (url.host_str(), url.port()) {
        (Some(h), Some(p)) => format!("{h}:{p}"),
        (Some(h), None) => h.to_string(),
        (None, _) => {
            return Err(AppError::Unavailable(
                "S3-Adresse des Fotospeichers ungültig".into(),
            ));
        }
    };
    let now = Utc::now();
    let payload = body
        .as_ref()
        .map_or(EMPTY_SHA256.to_string(), |(b, _)| sha256_hex(b));
    let mut headers = vec![
        ("host".to_string(), host),
        ("x-amz-content-sha256".to_string(), payload.clone()),
        (
            "x-amz-date".to_string(),
            now.format("%Y%m%dT%H%M%SZ").to_string(),
        ),
    ];
    if let Some((_, content_type)) = &body {
        headers.push(("content-type".to_string(), content_type.to_string()));
    }
    headers.extend(extra);
    let auth = authorization(
        &Canonical {
            method: method.as_str(),
            path,
            query,
            headers: &headers,
            payload_sha256: &payload,
        },
        creds,
        &bucket.region,
        "s3",
        now,
    );
    let mut req = http.request(method, url).header("authorization", auth);
    for (k, v) in headers.into_iter().filter(|(k, _)| k != "host") {
        req = req.header(k, v);
    }
    if let Some((bytes, _)) = body {
        req = req.body(bytes);
    }
    req.send().await.map_err(unreachable)
}

fn refused(res: &reqwest::Response) -> AppError {
    tracing::warn!(status = %res.status(), "Fotospeicher lehnt ab");
    AppError::Unavailable(format!(
        "Fotospeicher lehnt ab (HTTP {})",
        res.status().as_u16()
    ))
}

/// Größe des Objekts oder `None`, wenn es fehlt.
pub async fn head(
    http: &reqwest::Client,
    bucket: &Bucket,
    creds: &Credentials,
    key: &str,
) -> Result<Option<u64>, AppError> {
    let res = send(
        http,
        bucket,
        creds,
        reqwest::Method::HEAD,
        key,
        None,
        vec![],
    )
    .await?;
    match res.status() {
        // Bei HEAD steht die Größe nur im Header; `content_length()` meint den (leeren) Body.
        s if s.is_success() => Ok(Some(
            res.headers()
                .get(reqwest::header::CONTENT_LENGTH)
                .and_then(|v| v.to_str().ok()?.parse().ok())
                .unwrap_or(0),
        )),
        reqwest::StatusCode::NOT_FOUND => Ok(None),
        _ => Err(refused(&res)),
    }
}

/// Antwort mit dem Objekt als Strom; `NotFound`, wenn es fehlt.
pub async fn get(
    http: &reqwest::Client,
    bucket: &Bucket,
    creds: &Credentials,
    key: &str,
) -> Result<reqwest::Response, AppError> {
    let res = send(http, bucket, creds, reqwest::Method::GET, key, None, vec![]).await?;
    match res.status() {
        s if s.is_success() => Ok(res),
        reqwest::StatusCode::NOT_FOUND => Err(AppError::NotFound),
        _ => Err(refused(&res)),
    }
}

pub async fn put(
    http: &reqwest::Client,
    bucket: &Bucket,
    creds: &Credentials,
    key: &str,
    body: Vec<u8>,
    content_type: &str,
) -> Result<(), AppError> {
    let res = send(
        http,
        bucket,
        creds,
        reqwest::Method::PUT,
        key,
        Some((body, content_type)),
        vec![],
    )
    .await?;
    if res.status().is_success() {
        Ok(())
    } else {
        Err(refused(&res))
    }
}

/// Kopiert `key` aus `source_bucket` unter gleichem Namen nach `bucket`. Garage verweist dabei nur
/// auf dieselben Blöcke, die Daten werden nicht neu geschrieben. `NotFound`, wenn die Quelle fehlt.
pub async fn copy(
    http: &reqwest::Client,
    bucket: &Bucket,
    creds: &Credentials,
    source_bucket: &str,
    key: &str,
) -> Result<(), AppError> {
    let source = format!(
        "/{}/{}",
        uri_encode(source_bucket, false),
        uri_encode(key, true)
    );
    let res = send(
        http,
        bucket,
        creds,
        reqwest::Method::PUT,
        key,
        None,
        vec![("x-amz-copy-source".to_string(), source)],
    )
    .await?;
    match res.status() {
        s if s.is_success() => Ok(()),
        reqwest::StatusCode::NOT_FOUND => Err(AppError::NotFound),
        _ => Err(refused(&res)),
    }
}

/// Löscht das Objekt; fehlt es schon, ist das auch erledigt.
pub async fn delete(
    http: &reqwest::Client,
    bucket: &Bucket,
    creds: &Credentials,
    key: &str,
) -> Result<(), AppError> {
    let res = send(
        http,
        bucket,
        creds,
        reqwest::Method::DELETE,
        key,
        None,
        vec![],
    )
    .await?;
    if res.status().is_success() || res.status() == reqwest::StatusCode::NOT_FOUND {
        Ok(())
    } else {
        Err(refused(&res))
    }
}

/// Ein Objekt aus der Liste eines Buckets.
#[derive(Debug, Clone, PartialEq)]
pub struct Listed {
    pub key: String,
    pub modified_at_ms: i64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    pub objects: Vec<Listed>,
    /// Es gibt mehr: mit dem letzten Schlüssel als `after` weiterfragen.
    pub truncated: bool,
}

/// Objekte des Buckets nach Schlüssel sortiert, höchstens 1000 je Seite, hinter `after`
/// (`ListObjectsV2`). Fehlt der Bucket, ist die Liste leer.
pub async fn list(
    http: &reqwest::Client,
    bucket: &Bucket,
    creds: &Credentials,
    after: Option<&str>,
) -> Result<Page, AppError> {
    let path = format!("/{}", uri_encode(&bucket.name, false));
    let mut query = vec![("list-type".to_string(), "2".to_string())];
    if let Some(after) = after {
        query.push(("start-after".into(), after.into()));
    }
    let res = request(
        http,
        bucket,
        creds,
        reqwest::Method::GET,
        &path,
        &query,
        None,
        vec![],
    )
    .await?;
    match res.status() {
        s if s.is_success() => parse_page(&res.text().await.map_err(unreachable)?)
            .ok_or_else(|| AppError::Unavailable("Liste des Fotospeichers nicht lesbar".into())),
        reqwest::StatusCode::NOT_FOUND => Ok(Page::default()),
        _ => Err(refused(&res)),
    }
}

/// Text des ersten Elements `tag` in `xml`.
fn element<'a>(xml: &'a str, tag: &str) -> Option<&'a str> {
    let (_, rest) = xml.split_once(&format!("<{tag}>"))?;
    rest.split_once(&format!("</{tag}>")).map(|(text, _)| text)
}

/// Liest die flache Antwort von `ListObjectsV2`. `None`, wenn sie anders aussieht als erwartet:
/// Was wir nicht verstehen, löschen wir nicht.
fn parse_page(xml: &str) -> Option<Page> {
    if !xml.contains("<ListBucketResult") {
        return None;
    }
    let objects = xml
        .split("<Contents>")
        .skip(1)
        .map(|part| {
            let entry = part.split_once("</Contents>")?.0;
            Some(Listed {
                // `&amp;` zuletzt, sonst würde aus `&amp;lt;` ein `<`.
                key: element(entry, "Key")?
                    .replace("&lt;", "<")
                    .replace("&gt;", ">")
                    .replace("&quot;", "\"")
                    .replace("&apos;", "'")
                    .replace("&amp;", "&"),
                modified_at_ms: DateTime::parse_from_rfc3339(element(entry, "LastModified")?)
                    .ok()?
                    .timestamp_millis(),
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Page {
        objects,
        truncated: element(xml, "IsTruncated") == Some("true"),
    })
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;

    #[test]
    fn hmac_matches_rfc_4231() {
        // Testfall 2
        assert_eq!(
            hex::encode(hmac(b"Jefe", b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
        // Testfall 6: Schlüssel länger als ein Block
        assert_eq!(
            hex::encode(hmac(
                &[0xaa; 131],
                b"Test Using Larger Than Block-Size Key - Hash Key First"
            )),
            "60e431591ee0b67f0d8a26aacbf5b77f8e0bc6213728c5140546040f0ee37f54"
        );
    }

    /// `get-vanilla` aus der AWS-Testsuite für Signatur Version 4.
    #[test]
    fn signature_matches_the_aws_test_suite() {
        let creds = Credentials {
            access_key_id: "AKIDEXAMPLE".into(),
            secret_access_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
        };
        let at = Utc.with_ymd_and_hms(2015, 8, 30, 12, 36, 0).unwrap();
        let headers = [
            ("Host".to_string(), "example.amazonaws.com".to_string()),
            ("X-Amz-Date".to_string(), "20150830T123600Z".to_string()),
        ];
        let auth = authorization(
            &Canonical {
                method: "GET",
                path: "/",
                query: &[],
                headers: &headers,
                payload_sha256: EMPTY_SHA256,
            },
            &creds,
            "us-east-1",
            "service",
            at,
        );
        assert_eq!(
            auth,
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, \
             SignedHeaders=host;x-amz-date, \
             Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
        );
    }

    #[test]
    fn keys_are_encoded_like_aws_expects() {
        assert_eq!(
            uri_encode("fotos/RC1/DJI 1_T.JPG", true),
            "fotos/RC1/DJI%201_T.JPG"
        );
        assert_eq!(uri_encode("a/b+c~", false), "a%2Fb%2Bc~");
        assert_eq!(uri_encode("ä", true), "%C3%A4");
    }

    /// Fake-S3: prüft Pfad, Signatur-Header und liefert ein Objekt.
    async fn fake_s3() -> String {
        use axum::extract::Request;
        use axum::http::StatusCode;
        use axum::response::IntoResponse;
        let app = axum::Router::new().fallback(|req: Request| async move {
            let auth = req
                .headers()
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
                .to_string();
            if !auth.starts_with("AWS4-HMAC-SHA256 Credential=GK1/")
                || !auth.contains("host;x-amz-content-sha256;x-amz-date, Signature=")
            {
                return StatusCode::FORBIDDEN.into_response();
            }
            match (req.method().as_str(), req.uri().path()) {
                ("HEAD", "/fotos/fotos/RC1/DJI_1_T.JPG") => {
                    ([("content-length", "3")], "").into_response()
                }
                ("GET", "/fotos/fotos/RC1/DJI_1_T.JPG") => "jpg".into_response(),
                ("PUT", "/fotos/fotos/RC1/neu.jpg") => StatusCode::OK.into_response(),
                _ => StatusCode::NOT_FOUND.into_response(),
            }
        });
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}")
    }

    #[tokio::test]
    async fn head_get_and_put_reach_the_object_with_a_signature() {
        let bucket = Bucket {
            endpoint: fake_s3().await,
            name: "fotos".into(),
            region: "garage".into(),
        };
        let creds = Credentials {
            access_key_id: "GK1".into(),
            secret_access_key: "geheim".into(),
        };
        let http = reqwest::Client::new();
        assert_eq!(
            head(&http, &bucket, &creds, "fotos/RC1/DJI_1_T.JPG")
                .await
                .unwrap(),
            Some(3)
        );
        assert_eq!(
            head(&http, &bucket, &creds, "fotos/RC1/fehlt.jpg")
                .await
                .unwrap(),
            None
        );
        let body = get(&http, &bucket, &creds, "fotos/RC1/DJI_1_T.JPG")
            .await
            .unwrap()
            .bytes()
            .await
            .unwrap();
        assert_eq!(&body[..], b"jpg");
        assert!(matches!(
            get(&http, &bucket, &creds, "fotos/RC1/fehlt.jpg").await,
            Err(AppError::NotFound)
        ));
        put(
            &http,
            &bucket,
            &creds,
            "fotos/RC1/neu.jpg",
            b"x".to_vec(),
            "image/jpeg",
        )
        .await
        .unwrap();
        let wrong = Credentials {
            access_key_id: "GK2".into(),
            ..creds
        };
        assert!(matches!(
            head(&http, &bucket, &wrong, "fotos/RC1/DJI_1_T.JPG").await,
            Err(AppError::Unavailable(_))
        ));
    }

    #[tokio::test]
    async fn delete_signs_and_treats_404_as_done() {
        let (url, seen) = crate::storage::fake::start().await;
        let (bucket, creds) = crate::storage::server_access(&crate::storage::fake::settings(&url));
        let http = reqwest::Client::new();
        put(
            &http,
            &bucket,
            &creds,
            "fotos/RC1/a.jpg",
            b"x".to_vec(),
            "image/jpeg",
        )
        .await
        .unwrap();
        delete(&http, &bucket, &creds, "fotos/RC1/a.jpg")
            .await
            .unwrap();
        assert!(seen.lock().unwrap().objects.is_empty());
        // Zweiter Versuch trifft auf 404 und gilt als erledigt.
        delete(&http, &bucket, &creds, "fotos/RC1/a.jpg")
            .await
            .unwrap();
        seen.lock().unwrap().down = true;
        assert!(matches!(
            delete(&http, &bucket, &creds, "fotos/RC1/a.jpg").await,
            Err(AppError::Unavailable(_))
        ));
    }

    #[test]
    fn a_page_is_read_completely_or_not_at_all() {
        let xml = r#"<?xml version="1.0"?><ListBucketResult xmlns="x"><IsTruncated>true</IsTruncated>
            <Contents><Key>fotos/RC1/a&amp;b.jpg</Key><LastModified>2026-10-18T12:00:00.000Z</LastModified></Contents>
            <Contents><Key>fotos/RC1/c.jpg</Key><LastModified>2026-10-18T12:00:01.000Z</LastModified></Contents></ListBucketResult>"#;
        let page = parse_page(xml).unwrap();
        assert!(page.truncated);
        assert_eq!(
            page.objects[0],
            Listed {
                key: "fotos/RC1/a&b.jpg".into(),
                modified_at_ms: 1_792_324_800_000
            }
        );
        assert_eq!(page.objects.len(), 2);
        assert_eq!(
            parse_page("<ListBucketResult></ListBucketResult>"),
            Some(Page::default())
        );
        assert_eq!(parse_page("<html>"), None);
        assert_eq!(parse_page(&xml.replace("2026-10-18T", "gestern ")), None);
    }

    #[test]
    fn query_is_sorted_and_encoded() {
        let q = |k: &str, v: &str| (k.to_string(), v.to_string());
        assert_eq!(
            canonical_query(&[q("start-after", "a/b c"), q("list-type", "2")]),
            "list-type=2&start-after=a%2Fb%20c"
        );
    }
}
