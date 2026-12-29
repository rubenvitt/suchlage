import type { MissionSummary } from '../contract/generated/MissionSummary';
import { nextDeletionMs, photosExpiry, videosExpiry } from './missionInfo';

const summary = (extra: Partial<MissionSummary>): MissionSummary => ({
  mission_id: 1,
  flights: 1,
  flight_ms: 0,
  photos: 3,
  map_elements: 0,
  photos_delete_at_ms: null,
  videos_delete_at_ms: null,
  photos_deleted_at_ms: null,
  videos_deleted_at_ms: null,
  ...extra,
});

test('Löschfrist: ohne Frist kein Termin, sonst der frühere von beiden', () => {
  expect(nextDeletionMs(summary({}))).toBeNull();
  expect(nextDeletionMs(summary({ photos_delete_at_ms: 30, videos_delete_at_ms: 14 }))).toBe(14);
});

test('Löschfrist: Abgelaufenes zählt nicht mehr als Termin', () => {
  const s = summary({ photos_delete_at_ms: 30, videos_delete_at_ms: 14, videos_deleted_at_ms: 15 });
  expect(videosExpiry(s)).toEqual({ atMs: 15, past: true });
  expect(nextDeletionMs(s)).toBe(30);
  expect(nextDeletionMs({ ...s, photos: 0, photos_deleted_at_ms: 31 })).toBeNull();
});

test('Löschfrist: nachträglich zugeordnete Fotos stehen wieder an', () => {
  const s = summary({ photos: 2, photos_delete_at_ms: 30, photos_deleted_at_ms: 31 });
  expect(photosExpiry(s)).toEqual({ atMs: 30, past: false });
});
