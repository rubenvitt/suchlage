//! Löschfristen (SUL-122): Fotos und Aufzeichnungen abgeschlossener Einsätze fallen nach der
//! eingestellten Zahl von Tagen. Einsatz, Flüge, Spuren und Kartenelemente bleiben, auch bei
//! Einsätzen, die im Einsatztagebuch verknüpft sind. Ohne Frist wird nichts gelöscht.

use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::contract::RetentionSettings;
use crate::deletion::{Deleter, S3_TIMEOUT, ensure_ended, remove_file};
use crate::error::AppError;
use crate::settings::SettingsHandle;
use crate::store;
use crate::store::missions::{ClosedMission, Media};

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
/// Längste einstellbare Frist (10 Jahre).
pub const MAX_DAYS: u32 = 3650;
/// So lange löscht eine neue oder geänderte Frist noch nichts: Ein Tippfehler lässt sich beheben.
pub const GRACE_MS: i64 = DAY_MS;
const CLEANUP_EVERY: Duration = Duration::from_secs(60 * 60);

/// Gespeicherte Fristen; die Vorgabe löscht nichts.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Retention {
    pub photo_days: Option<u32>,
    pub video_days: Option<u32>,
    pub changed_at_ms: i64,
}

impl Retention {
    pub fn view(&self) -> RetentionSettings {
        RetentionSettings {
            photo_days: self.photo_days,
            video_days: self.video_days,
        }
    }

    pub fn photos_due_at(&self, from_ms: i64) -> Option<i64> {
        self.due_at(self.photo_days, from_ms)
    }

    pub fn videos_due_at(&self, from_ms: i64) -> Option<i64> {
        self.due_at(self.video_days, from_ms)
    }

    fn due_at(&self, days: Option<u32>, from_ms: i64) -> Option<i64> {
        days.map(|d| (from_ms + i64::from(d) * DAY_MS).max(self.changed_at_ms + GRACE_MS))
    }
}

/// Was ein Lauf gelöscht hat.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Removed {
    pub photos: u64,
    pub videos: u64,
    /// Nie übernommene Uploads im Eingang.
    pub inbox: u64,
}

/// Zeitgrenze je Schritt am Fotospeicher.
async fn limited<T>(step: impl Future<Output = Result<T, AppError>>) -> Result<T, AppError> {
    tokio::time::timeout(S3_TIMEOUT, step)
        .await
        .map_err(|_| AppError::Unavailable("Fotospeicher antwortet nicht".into()))?
}

impl Deleter {
    /// Ein Lauf. Fotos und Aufzeichnungen sind unabhängig: Fehlt eine Ablage, fällt das andere
    /// trotzdem. Was scheitert, holt der nächste Lauf nach.
    pub async fn apply_retention(&self, r: &Retention, now_ms: i64) -> Result<Removed, AppError> {
        let mut removed = Removed::default();
        if r.photo_days.is_none() && r.video_days.is_none() {
            return Ok(removed);
        }
        let due = |at: Option<i64>| at.is_some_and(|at| at <= now_ms);
        let closed = store::missions::closed(&self.pool).await?;
        for m in closed
            .iter()
            .filter(|m| due(r.photos_due_at(m.closed_at_ms)))
        {
            let result = self.expire_photos(m, now_ms, &mut removed.photos).await;
            if !go_on("Fotos", m.id, result) {
                break;
            }
        }
        for m in closed
            .iter()
            .filter(|m| due(r.videos_due_at(m.closed_at_ms)))
        {
            let result = self.expire_videos(m, now_ms, &mut removed.videos).await;
            if !go_on("Aufzeichnungen", m.id, result) {
                break;
            }
        }
        // Uploads ohne Callback kennt kein Einsatz; für sie zählt die Frist ab dem Upload.
        if r.photo_days.is_some() && self.photos.storage().is_ok() {
            match self
                .photos
                .clean_inbox(|uploaded| due(r.photos_due_at(uploaded)))
                .await
            {
                Ok(n) => removed.inbox = n,
                Err(e) => tracing::warn!(error = ?e, "Eingang der Fotos nicht aufgeräumt"),
            }
        }
        Ok(removed)
    }

    /// Foto für Foto (Speicher, Eingang, Vorschaubild, Zeile): Die Einsatzsperre ist immer nur kurz
    /// gehalten, ein Einsatz lässt sich auch während eines langen Laufs starten.
    async fn expire_photos(
        &self,
        m: &ClosedMission,
        now_ms: i64,
        removed: &mut u64,
    ) -> Result<(), AppError> {
        let flights = store::flights::of_mission(&self.pool, m.id).await?;
        ensure_ended(&flights)?;
        let before = *removed;
        for id in self.mission_photos(m.id, &flights).await? {
            let _serial = self.missions.serial().await;
            // Unter der Sperre lesen: Eine inzwischen gelöschte ID ist weg oder neu vergeben.
            let Some(photo) = store::photos::get(&self.pool, id).await? else {
                continue;
            };
            let ours = photo.mission_id == Some(m.id)
                || flights.iter().any(|f| photo.flight_id == Some(f.id));
            let Some(key) = store::photos::object_key(&self.pool, id)
                .await?
                .filter(|_| ours)
            else {
                continue;
            };
            limited(self.photos.delete_object(&key)).await?;
            limited(self.photos.delete_from_inbox(&key)).await?;
            remove_file(&self.photos.thumb_path(id)).await?;
            *removed += store::photos::delete_ids(&self.pool, &[id]).await?;
        }
        self.expired(m.id, Media::Photos, *removed > before, now_ms)
            .await
    }

    /// Segmente der Flüge und alles, was im Zeitfenster des Einsatzes am Boden lief. Was ein Flug
    /// außerhalb des Einsatzes braucht, bleibt.
    async fn expire_videos(
        &self,
        m: &ClosedMission,
        now_ms: i64,
        removed: &mut u64,
    ) -> Result<(), AppError> {
        let _serial = self.missions.serial().await;
        let flights = store::flights::of_mission(&self.pool, m.id).await?;
        ensure_ended(&flights)?;
        let before = *removed;
        let window = m.started_at_ms.map(|start| (start, m.closed_at_ms));
        for path in self.videos_within(&flights, window).await? {
            remove_file(&path).await?;
            *removed += 1;
        }
        self.expired(m.id, Media::Videos, *removed > before, now_ms)
            .await
    }

    async fn expired(
        &self,
        id: i64,
        media: Media,
        removed: bool,
        now_ms: i64,
    ) -> Result<(), AppError> {
        if store::missions::mark_expired(&self.pool, id, media, removed, now_ms).await? {
            self.missions.changed();
        }
        Ok(())
    }
}

/// `false`, wenn die Ablage fehlt: Dann scheitern auch die übrigen Einsätze, eine Meldung genügt.
fn go_on(what: &str, mission: i64, result: Result<(), AppError>) -> bool {
    match result {
        Ok(()) => true,
        Err(e) => {
            tracing::warn!(mission, error = ?e, "{what} nach Ablauf der Frist nicht gelöscht");
            !matches!(e, AppError::Unavailable(_))
        }
    }
}

/// Löscht stündlich, was fällig ist, bis der Server stoppt; der erste Lauf folgt gleich.
pub async fn cleanup_loop(
    deleter: Deleter,
    settings: SettingsHandle,
    mut stop: watch::Receiver<bool>,
) {
    loop {
        let retention = settings.current().retention;
        match deleter
            .apply_retention(&retention, crate::time::now_ms())
            .await
        {
            Ok(r) if r == Removed::default() => {}
            Ok(r) => tracing::info!(
                photos = r.photos,
                videos = r.videos,
                inbox = r.inbox,
                "nach Ablauf der Löschfrist gelöscht"
            ),
            Err(e) => tracing::warn!(error = ?e, "Löschfristen nicht angewandt"),
        }
        tokio::select! {
            () = tokio::time::sleep(CLEANUP_EVERY) => {}
            _ = stop.changed() => return,
        }
    }
}

#[cfg(test)]
mod tests {
    use axum::http::StatusCode;
    use serde_json::json;

    use super::*;
    use crate::contract::Role;
    use crate::deletion::tests::{MIN, T, filled, flight, mission, photo, segment};
    use crate::storage::fake;
    use crate::testing::{TestApp, get, put_json, send, test_app, with_cookie};

    /// Abschluss des Einsatzes aus `filled`.
    const CLOSED: i64 = T + 30 * MIN;

    fn days(photo_days: Option<u32>, video_days: Option<u32>) -> Retention {
        Retention {
            photo_days,
            video_days,
            changed_at_ms: 0,
        }
    }

    async fn run(app: &TestApp, r: &Retention, now_ms: i64) -> Removed {
        app.state.deleter.apply_retention(r, now_ms).await.unwrap()
    }

    async fn summary(app: &TestApp, id: i64, r: &Retention) -> crate::contract::MissionSummary {
        store::missions::summaries(&app.state.pool, r)
            .await
            .unwrap()
            .into_iter()
            .find(|s| s.mission_id == id)
            .unwrap()
    }

    #[test]
    fn due_after_the_days_but_never_within_the_grace_period() {
        let mut r = days(Some(30), None);
        assert_eq!(r.photos_due_at(T), Some(T + 30 * DAY_MS));
        assert_eq!(r.videos_due_at(T), None);
        r.changed_at_ms = T + 100 * DAY_MS;
        assert_eq!(r.photos_due_at(T), Some(T + 101 * DAY_MS));
    }

    #[tokio::test]
    async fn without_a_period_nothing_is_ever_deleted() {
        let app = test_app().await;
        let seen = app.with_photo_storage().await;
        let f = filled(&app, &seen).await;
        assert_eq!(app.state.settings.current().retention, Retention::default());
        let r = app.state.settings.current().retention;
        assert_eq!(run(&app, &r, i64::MAX).await, Removed::default());
        assert_eq!(seen.lock().unwrap().objects.len(), 2);
        assert!(f.segments.iter().all(|p| p.exists()));
    }

    #[tokio::test]
    async fn expired_media_is_gone_from_db_storage_and_disk_the_mission_stays() {
        let app = test_app().await;
        let seen = app.with_photo_storage().await;
        let f = filled(&app, &seen).await;
        // Verknüpft im Einsatztagebuch: Der Einsatz ist gesperrt, seine Aufnahmen nicht.
        app.state
            .missions
            .link_einsatztagebuch(f.mission, CLOSED)
            .await
            .unwrap();
        // Foto des Nachbarflugs ohne Einsatz und ein Rest im Eingang.
        let other = photo(&app, &seen, "DJI_9_W.JPG", Some(2)).await;
        seen.lock().unwrap().objects.insert(
            format!("/{}/fotos/RC1/DJI_1_T.JPG", fake::INBOX),
            b"jpg".to_vec(),
        );
        let ground = segment(&app, "RC7", T + 25 * MIN);
        let later = segment(&app, "RC7", T + 60 * MIN);
        let r = days(Some(30), Some(30));
        let due = CLOSED + 30 * DAY_MS;
        assert_eq!(
            summary(&app, f.mission, &r).await.photos_delete_at_ms,
            Some(due)
        );

        // Knapp davor bleibt alles (der Rest im Eingang ist älter und hat seine eigene Frist).
        let early = run(&app, &r, due - 1).await;
        assert_eq!((early.photos, early.videos), (0, 0));
        assert!(f.segments.iter().all(|p| p.exists()));

        let mut changed = app.state.missions.subscribe();
        let gone = run(&app, &r, due).await;
        assert_eq!((gone.photos, gone.videos), (2, 4));
        assert!(changed.try_recv().is_ok(), "missions_changed");
        for id in &f.photos {
            assert_eq!(
                store::photos::get(&app.state.pool, *id).await.unwrap(),
                None
            );
            assert!(!app.state.photos.thumb_path(*id).exists());
        }
        assert!(
            store::photos::get(&app.state.pool, other)
                .await
                .unwrap()
                .is_some()
        );
        assert_eq!(
            seen.lock().unwrap().objects.keys().collect::<Vec<_>>(),
            [&format!("/{}/fotos/RC1/DJI_9_W.JPG", fake::BUCKET)]
        );
        // Auch die Aufnahme bei 20 min ohne Flug gehört in das Zeitfenster des Einsatzes.
        let left: Vec<bool> = f.segments.iter().map(|p| p.exists()).collect();
        assert_eq!(left, [false, false, false, true]);
        assert_eq!((ground.exists(), later.exists()), (false, true));
        assert_eq!(
            store::missions::counts(&app.state.pool, f.mission)
                .await
                .unwrap(),
            (1, 0, 1),
            "Flug und Kartenelement bleiben"
        );
        let s = summary(&app, f.mission, &r).await;
        assert_eq!(
            (s.photos_deleted_at_ms, s.videos_deleted_at_ms),
            (Some(due), Some(due))
        );

        // Ein weiterer Lauf ändert nichts mehr, auch nicht den Zeitpunkt.
        assert_eq!(run(&app, &r, due + DAY_MS).await, Removed::default());
        assert_eq!(
            summary(&app, f.mission, &r).await.photos_deleted_at_ms,
            Some(due)
        );
    }

    #[tokio::test]
    async fn periods_for_photos_and_videos_are_independent() {
        let app = test_app().await;
        let seen = app.with_photo_storage().await;
        let f = filled(&app, &seen).await;
        let gone = run(&app, &days(None, Some(1)), CLOSED + DAY_MS).await;
        assert_eq!((gone.photos, gone.videos), (0, 3));
        assert_eq!(seen.lock().unwrap().objects.len(), 2);
        let s = summary(&app, f.mission, &days(None, Some(1))).await;
        assert_eq!(s.photos_delete_at_ms, None);
        assert_eq!(s.photos_deleted_at_ms, None);
    }

    #[tokio::test]
    async fn running_and_prepared_missions_are_never_due() {
        let app = test_app().await;
        let seen = app.with_photo_storage().await;
        let id = mission(&app, "Lang").await;
        app.state.missions.start(id, T).await.unwrap();
        photo(&app, &seen, "DJI_1_T.JPG", None).await;
        let seg = segment(&app, "RC1", T + MIN);
        let r = days(Some(1), Some(1));
        let gone = run(&app, &r, T + 400 * DAY_MS).await;
        assert_eq!((gone.photos, gone.videos), (0, 0));
        assert!(seg.exists());
        assert_eq!(seen.lock().unwrap().objects.len(), 1);
        assert_eq!(summary(&app, id, &r).await.photos_delete_at_ms, None);
    }

    #[tokio::test]
    async fn a_missing_store_is_retried_and_does_not_hold_up_the_other() {
        let app = test_app().await;
        let seen = app.with_photo_storage().await;
        let f = filled(&app, &seen).await;
        let r = days(Some(1), Some(1));
        let due = CLOSED + DAY_MS;
        seen.lock().unwrap().down = true;
        let gone = run(&app, &r, due).await;
        assert_eq!((gone.photos, gone.videos), (0, 3));
        let s = summary(&app, f.mission, &r).await;
        assert_eq!((s.photos, s.photos_deleted_at_ms), (2, None));
        seen.lock().unwrap().down = false;
        std::fs::remove_dir_all(app.state.boot.video_dir()).unwrap();
        assert_eq!(run(&app, &r, due).await.photos, 2);
    }

    #[tokio::test]
    async fn a_running_flight_in_a_closed_mission_postpones_its_media() {
        let app = test_app().await;
        let seen = app.with_photo_storage().await;
        let f = filled(&app, &seen).await;
        store::flights::insert(&app.state.pool, &flight(3, "RC3", CLOSED + MIN, None))
            .await
            .unwrap();
        app.state
            .missions
            .assign_flight(
                3,
                crate::contract::MissionAssign {
                    mission_id: f.mission,
                },
            )
            .await
            .unwrap();
        let gone = run(&app, &days(Some(1), Some(1)), CLOSED + DAY_MS).await;
        assert_eq!((gone.photos, gone.videos), (0, 0));
        assert!(f.segments.iter().all(|p| p.exists()));
    }

    #[tokio::test]
    async fn uploads_without_callback_leave_the_inbox_by_upload_time() {
        let app = test_app().await;
        let seen = app.with_photo_storage().await;
        {
            let mut s = seen.lock().unwrap();
            for name in ["a", "b", "c", "d"] {
                s.objects
                    .insert(format!("/{}/fotos/RC1/{name}.JPG", fake::INBOX), vec![]);
            }
            s.modified.insert(
                format!("/{}/fotos/RC1/b.JPG", fake::INBOX),
                "2026-10-20T12:00:00.000Z".into(),
            );
        }
        // Ohne Fotofrist bleibt der Eingang unberührt.
        assert_eq!(
            run(&app, &days(None, Some(1)), T + 9 * DAY_MS).await.inbox,
            0
        );
        let gone = run(&app, &days(Some(1), None), T + DAY_MS).await;
        assert_eq!(gone.inbox, 3, "über mehrere Seiten");
        assert_eq!(
            seen.lock().unwrap().objects.keys().collect::<Vec<_>>(),
            [&format!("/{}/fotos/RC1/b.JPG", fake::INBOX)]
        );
    }

    #[tokio::test]
    async fn admin_sets_periods_and_an_unchanged_save_keeps_the_grace_period() {
        let app = test_app().await;
        let admin = app.cookie(Role::Admin).await;
        let operator = app.cookie(Role::Operator).await;
        let put = |cookie: &str, body: serde_json::Value| {
            with_cookie(put_json("/api/settings/retention", body), cookie)
        };
        let body = json!({"photo_days": 90, "video_days": null});
        assert_eq!(
            send(&app.router, put(&operator, body.clone())).await.0,
            StatusCode::FORBIDDEN
        );
        for bad in [0, 3651] {
            let (status, answer) = send(
                &app.router,
                put(&admin, json!({"photo_days": null, "video_days": bad})),
            )
            .await;
            assert_eq!(status, StatusCode::BAD_REQUEST, "{bad}");
            assert!(answer["error"].as_str().unwrap().contains("Aufzeichnungen"));
        }
        let (status, view) = send(&app.router, put(&admin, body.clone())).await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(view["retention"], body);
        let settings = &app.state.settings;
        let stored = settings.current().retention;
        assert!(stored.changed_at_ms > 0);
        settings
            .update_retention(stored.view(), stored.changed_at_ms + 5)
            .await
            .unwrap();
        assert_eq!(settings.current().retention, stored);
        let reloaded = SettingsHandle::load(app.state.pool.clone()).await.unwrap();
        assert_eq!(reloaded.current().retention, stored);
        let (_, view) = send(&app.router, with_cookie(get("/api/settings"), &admin)).await;
        assert_eq!(view["retention"], body);
    }
}
