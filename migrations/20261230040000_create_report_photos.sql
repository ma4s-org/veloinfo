-- Photos multiples des signalements et de leurs réponses.
-- Les noms de fichiers sont stockés sans répertoire : l'URL publique est
-- toujours /images/{nom}.
CREATE TABLE IF NOT EXISTS report_photo (
    id SERIAL PRIMARY KEY,
    report_id INTEGER NOT NULL REFERENCES report(id) ON DELETE CASCADE,
    comment_id INTEGER REFERENCES report_comment(id) ON DELETE CASCADE,
    filename TEXT NOT NULL,
    thumb_filename TEXT NOT NULL,
    map_filename TEXT NOT NULL,
    width INTEGER NOT NULL DEFAULT 0,
    height INTEGER NOT NULL DEFAULT 0,
    position SMALLINT NOT NULL DEFAULT 0,
    created_at TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS report_photo_report_idx
    ON report_photo (report_id, comment_id, position, id);
CREATE INDEX IF NOT EXISTS report_photo_comment_idx
    ON report_photo (comment_id);

-- Reprise des photos existantes des signalements.
WITH legacy AS (
    SELECT
        r.id AS report_id,
        COALESCE(
            NULLIF(
                NULLIF(regexp_replace(btrim(r.photo_path), '^.*/', ''), 'null'),
                ''
            ),
            NULLIF(
                NULLIF(regexp_replace(btrim(r.photo_path_thumbnail), '^.*/', ''), 'null'),
                ''
            )
        ) AS filename,
        COALESCE(
            NULLIF(
                NULLIF(regexp_replace(btrim(r.photo_path_thumbnail), '^.*/', ''), 'null'),
                ''
            ),
            NULLIF(
                NULLIF(regexp_replace(btrim(r.photo_path), '^.*/', ''), 'null'),
                ''
            )
        ) AS thumb_filename,
        r.created_at
    FROM report r
    WHERE (
            (r.photo_path IS NOT NULL AND btrim(r.photo_path) <> '' AND btrim(r.photo_path) <> 'null')
            OR
            (r.photo_path_thumbnail IS NOT NULL AND btrim(r.photo_path_thumbnail) <> '' AND btrim(r.photo_path_thumbnail) <> 'null')
        )
      AND NOT EXISTS (
          SELECT 1 FROM report_photo p
          WHERE p.report_id = r.id AND p.comment_id IS NULL
      )
), filtered AS (
    SELECT * FROM legacy WHERE filename IS NOT NULL AND thumb_filename IS NOT NULL
)
INSERT INTO report_photo
    (report_id, comment_id, filename, thumb_filename, map_filename, position, created_at)
SELECT
    report_id,
    NULL,
    filename,
    thumb_filename,
    CASE
        WHEN thumb_filename ~* '(_thumbnail)?\.(jpe?g|png|webp)$'
            THEN regexp_replace(thumb_filename, '(_thumbnail)?\.(jpe?g|png|webp)$', '_map.jpg', 'i')
        ELSE thumb_filename || '_map.jpg'
    END,
    0,
    created_at
FROM filtered;

-- Reprise des photos existantes des réponses. Seule une vignette avait été
-- conservée : elle sert d'image pleine taille, de vignette panneau et de
-- source pour la vignette carte.
WITH legacy AS (
    SELECT
        rc.id AS comment_id,
        rc.report_id,
        regexp_replace(btrim(rc.photo_path_thumbnail), '^.*/', '') AS thumb_filename,
        rc.created_at
    FROM report_comment rc
    WHERE rc.photo_path_thumbnail IS NOT NULL
      AND btrim(rc.photo_path_thumbnail) <> ''
      AND btrim(rc.photo_path_thumbnail) <> 'null'
      AND NOT EXISTS (
          SELECT 1 FROM report_photo p WHERE p.comment_id = rc.id
      )
)
INSERT INTO report_photo
    (report_id, comment_id, filename, thumb_filename, map_filename, position, created_at)
SELECT
    report_id,
    comment_id,
    thumb_filename,
    thumb_filename,
    CASE
        WHEN thumb_filename ~* '(_thumbnail)?\.(jpe?g|png|webp)$'
            THEN regexp_replace(thumb_filename, '(_thumbnail)?\.(jpe?g|png|webp)$', '_map.jpg', 'i')
        ELSE thumb_filename || '_map.jpg'
    END,
    0,
    created_at
FROM legacy;
