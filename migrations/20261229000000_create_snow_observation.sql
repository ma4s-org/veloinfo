-- Observations ponctuelles de neige au sol (stations météo ECCC/SWOB).
-- Utilisées pour afficher, pour un point cliqué sur la carte, la quantité de
-- neige, le moment de la mesure, la source et la distance à la station.
CREATE TABLE IF NOT EXISTS snow_observation (
    source text NOT NULL,
    station_id text NOT NULL,
    station_name text NOT NULL,
    geom geometry(Point, 4326) NOT NULL,
    depth_cm double precision NOT NULL,
    measured_at timestamptz NOT NULL,
    qa integer,
    imported_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (source, station_id)
);

CREATE INDEX IF NOT EXISTS snow_observation_geom_idx
    ON snow_observation USING GIST (geom);

CREATE INDEX IF NOT EXISTS snow_observation_measured_at_idx
    ON snow_observation (measured_at);
