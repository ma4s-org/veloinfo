-- Dernière grille d'analyse CaLDAS-NSRPS utilisée à la fois pour l'état
-- enneigé des villes et pour les détails de neige au clic sur un point.
-- Une seule ligne (id = 1) est conservée : la grille la plus récente.
CREATE TABLE IF NOT EXISTS snow_analysis_grid (
    id smallint PRIMARY KEY DEFAULT 1 CHECK (id = 1),
    source text NOT NULL,
    measured_at timestamptz NOT NULL,
    width integer NOT NULL,
    height integer NOT NULL,
    grid_left double precision NOT NULL,
    top double precision NOT NULL,
    pixel_width double precision NOT NULL,
    pixel_height double precision NOT NULL,
    pixels bytea NOT NULL,
    imported_at timestamptz NOT NULL DEFAULT now()
);

DROP TABLE IF EXISTS snow_observation;
