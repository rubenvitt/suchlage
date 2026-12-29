import { screen, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { http, HttpResponse } from 'msw';
import { missionList, settingsEmpty, settingsView } from '../contract/fixtures.generated';
import type { Mission } from '../contract/generated/Mission';
import { server } from '../test/server';
import { renderWithApp } from '../test/render';
import { BrokerForm, FlugmappeForm, PhotoStorageForm, RetentionForm, secretOrNull } from './SettingsForms';

test('leeres Geheimnis behält den gespeicherten Wert', () => {
  expect(secretOrNull('')).toBeNull();
  expect(secretOrNull('  ')).toBeNull();
  expect(secretOrNull(undefined)).toBeNull();
  expect(secretOrNull('neu')).toBe('neu');
});

test('Broker speichern sendet null für das unveränderte Passwort und meldet Erfolg', async () => {
  let body: unknown;
  server.use(
    http.put('/api/settings/broker', async ({ request }) => {
      body = await request.json();
      return HttpResponse.json(settingsView);
    }),
  );
  renderWithApp(<BrokerForm view={settingsView.broker} />);
  expect(screen.getByLabelText('Admin-Passwort')).toHaveAttribute(
    'placeholder',
    'gespeichert – leer lassen zum Behalten',
  );
  await userEvent.click(screen.getByRole('button', { name: 'Broker speichern' }));
  expect(await screen.findByText('Gespeichert.')).toBeInTheDocument();
  expect(body).toEqual({
    host: 'mqtt',
    port: 1883,
    admin_username: 'suchlage-admin',
    admin_password: null,
    rc_url: 'tcp://100.64.0.10:1883',
  });
});

test('ein neues Passwort geht mit und das Feld ist danach wieder leer', async () => {
  let body: unknown;
  server.use(
    http.put('/api/settings/broker', async ({ request }) => {
      body = await request.json();
      return HttpResponse.json(settingsView);
    }),
  );
  renderWithApp(<BrokerForm view={settingsView.broker} />);
  await userEvent.type(screen.getByLabelText('Admin-Passwort'), 'neu-geheim');
  await userEvent.click(screen.getByRole('button', { name: 'Broker speichern' }));
  expect(await screen.findByText('Gespeichert.')).toBeInTheDocument();
  expect(body).toMatchObject({ admin_password: 'neu-geheim' });
  // Das Zurücksetzen hängt das Feld neu ein: neu abfragen.
  expect(screen.getByLabelText('Admin-Passwort')).toHaveValue('');
});

test('Fehler des Servers stehen am Formular', async () => {
  server.use(
    http.put('/api/settings/broker', () =>
      HttpResponse.json({ error: 'Adresse für die Fernsteuerung muss mit tcp:// beginnen' }, { status: 400 }),
    ),
  );
  renderWithApp(<BrokerForm view={settingsView.broker} />);
  await userEvent.click(screen.getByRole('button', { name: 'Broker speichern' }));
  expect(await screen.findByText(/muss mit tcp:\/\/ beginnen/)).toBeInTheDocument();
  expect(screen.queryByText('Gespeichert.')).not.toBeInTheDocument();
});

test('ohne gespeichertes Passwort gibt es keinen Behalten-Hinweis', () => {
  renderWithApp(<BrokerForm view={null} />);
  expect(screen.getByLabelText('Admin-Passwort')).not.toHaveAttribute('placeholder');
});

test('Fotospeicher speichern behält beide Geheimnisse, wenn die Felder leer bleiben', async () => {
  let body: unknown;
  server.use(
    http.put('/api/settings/photo_storage', async ({ request }) => {
      body = await request.json();
      return HttpResponse.json(settingsView);
    }),
  );
  renderWithApp(<PhotoStorageForm view={settingsView.photo_storage} />);
  expect(screen.getByLabelText('Admin-Token')).toHaveAttribute(
    'placeholder',
    'gespeichert – leer lassen zum Behalten',
  );
  await userEvent.click(screen.getByRole('button', { name: 'Fotospeicher speichern' }));
  expect(await screen.findByText('Gespeichert.')).toBeInTheDocument();
  expect(body).toEqual({
    s3_url: 'http://fotos:3900',
    rc_url: 'http://100.64.0.10:3900',
    admin_url: 'http://fotos:3903',
    bucket: 'suchlage-fotos',
    region: 'garage',
    access_key_id: 'GK31c2f218a2e44f485b94239e',
    secret_access_key: null,
    admin_token: null,
  });
});

const chip = (wort: string) => screen.getByText(wort, { selector: '[data-lfh="status-chip"] span' });

test('Flugmappe: aus, einschalten mit Client-ID und Adresse, der Server bereinigt die Adresse', async () => {
  let body: unknown;
  server.use(
    http.put('/api/settings/flugmappe', async ({ request }) => {
      body = await request.json();
      return HttpResponse.json({
        ...settingsEmpty,
        flugmappe: { client_id: 'flugmappe-pwa', allowed_origin: 'https://uav.iuk-ue.de' },
      });
    }),
  );
  renderWithApp(<FlugmappeForm view={null} />);
  expect(chip('aus')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Ausschalten' })).not.toBeInTheDocument();
  expect(
    screen.getByText('Client-ID der Flugmappe aus Pocket ID – nicht die von Suchlage'),
  ).toBeInTheDocument();
  await userEvent.type(screen.getByLabelText('Client-ID'), 'flugmappe-pwa');
  await userEvent.type(screen.getByLabelText('Adresse der Flugmappe'), 'https://uav.iuk-ue.de/');
  await userEvent.click(screen.getByRole('button', { name: 'Flugmappe speichern' }));
  expect(await screen.findByText('Gespeichert.')).toBeInTheDocument();
  expect(body).toEqual({ client_id: 'flugmappe-pwa', allowed_origin: 'https://uav.iuk-ue.de/' });
  expect(chip('an')).toBeInTheDocument();
  expect(screen.getByLabelText('Adresse der Flugmappe')).toHaveValue('https://uav.iuk-ue.de');
});

test('Flugmappe ausschalten: DELETE, Zustand aus, die Felder bleiben zum Wiedereinschalten', async () => {
  let removed = false;
  server.use(
    http.delete('/api/settings/flugmappe', () => {
      removed = true;
      return HttpResponse.json(settingsEmpty);
    }),
  );
  renderWithApp(<FlugmappeForm view={settingsView.flugmappe} />);
  expect(chip('an')).toBeInTheDocument();
  await userEvent.click(screen.getByRole('button', { name: 'Ausschalten' }));
  expect(await screen.findByText('Ausgeschaltet.')).toBeInTheDocument();
  expect(removed).toBe(true);
  expect(chip('aus')).toBeInTheDocument();
  expect(screen.queryByRole('button', { name: 'Ausschalten' })).not.toBeInTheDocument();
  expect(screen.getByLabelText('Adresse der Flugmappe')).toHaveValue('https://uav.example.org');
});

test('Flugmappe: Fehler des Servers stehen am Formular, der Zustand bleibt', async () => {
  server.use(
    http.put('/api/settings/flugmappe', () =>
      HttpResponse.json({ error: 'Adresse der Flugmappe: ohne Pfad angeben' }, { status: 400 }),
    ),
  );
  renderWithApp(<FlugmappeForm view={null} />);
  await userEvent.type(screen.getByLabelText('Client-ID'), 'fm');
  await userEvent.type(screen.getByLabelText('Adresse der Flugmappe'), 'https://uav.iuk-ue.de/pfad');
  await userEvent.click(screen.getByRole('button', { name: 'Flugmappe speichern' }));
  expect(await screen.findByText('Adresse der Flugmappe: ohne Pfad angeben')).toBeInTheDocument();
  expect(screen.queryByText('Gespeichert.')).not.toBeInTheDocument();
  expect(chip('aus')).toBeInTheDocument();
});

describe('Löschfristen', () => {
  const none = { photo_days: null, video_days: null };
  const closedAgo = (id: number, days: number): Mission => ({
    ...missionList[0]!,
    id,
    state: 'closed',
    closed_at_ms: Date.now() - days * 86_400_000,
  });
  const serve = (missions: Mission[]) => {
    const bodies: unknown[] = [];
    server.use(
      http.get('/api/missions', () => HttpResponse.json(missions)),
      http.put('/api/settings/retention', async ({ request }) => {
        bodies.push(await request.json());
        return HttpResponse.json(settingsView);
      }),
    );
    return bodies;
  };
  const save = () => userEvent.click(screen.getByRole('button', { name: 'Löschfristen speichern' }));

  test('leere Felder heißen nie löschen; ohne alte Einsätze speichert es ohne Rückfrage', async () => {
    const bodies = serve([closedAgo(1, 3)]);
    const { client } = renderWithApp(<RetentionForm view={none} />);
    await vi.waitFor(() => expect(client.getQueryData(['missions'])).toBeDefined());
    expect(screen.getByLabelText('Fotos löschen nach Abschluss')).toHaveAttribute('placeholder', 'nie löschen');
    await userEvent.type(screen.getByLabelText('Videos löschen nach Abschluss'), '14');
    await save();
    expect(await screen.findByText('Gespeichert.')).toBeInTheDocument();
    expect(bodies).toEqual([{ photo_days: null, video_days: 14 }]);
  });

  test('sind Einsätze schon älter, fragt es nach; Abbrechen speichert nichts', async () => {
    const bodies = serve([closedAgo(1, 3), closedAgo(2, 20), closedAgo(3, 40)]);
    const { client } = renderWithApp(<RetentionForm view={none} />);
    await vi.waitFor(() => expect(client.getQueryData(['missions'])).toBeDefined());
    await userEvent.type(screen.getByLabelText('Fotos löschen nach Abschluss'), '30');
    await userEvent.type(screen.getByLabelText('Videos löschen nach Abschluss'), '14');
    await save();
    const dialog = await screen.findByRole('dialog', { name: 'Aufnahmen älterer Einsätze löschen?' });
    expect(dialog).toHaveTextContent('Bei 2 abgeschlossenen Einsätzen');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Abbrechen' }));
    expect(bodies).toEqual([]);
    await save();
    await userEvent.click(await screen.findByRole('button', { name: 'Speichern und löschen' }));
    expect(await screen.findByText('Gespeichert.')).toBeInTheDocument();
    expect(bodies).toEqual([{ photo_days: 30, video_days: 14 }]);
  });
});
