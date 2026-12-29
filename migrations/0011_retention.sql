-- SUL-122: Löschfristen. Wann nach Ablauf der Frist zuletzt Fotos bzw. Aufzeichnungen des Einsatzes
-- entfernt wurden (ms seit Epoch, UTC). Gesetzt, sobald ein Lauf nichts mehr übrig gelassen hat.
ALTER TABLE missions ADD COLUMN photos_deleted_at_ms INTEGER;
ALTER TABLE missions ADD COLUMN videos_deleted_at_ms INTEGER;
