-- Chargement de la neige (Info Neige).
--
-- Les tronçons proviennent du réseau Géobase de la Ville de Montréal, tel que
-- publié par infoneige.ca. On conserve le code brut renvoyé par la source :
-- le mapping vers un statut lisible pourra être corrigé sans réimporter les
-- données, une fois les codes confirmés pendant une opération réelle.
CREATE TABLE IF NOT EXISTS public.snow_removal (
    id bigint PRIMARY KEY,
    code smallint NOT NULL,
    geom public.geometry(LineString, 3857) NOT NULL,
    imported_at timestamptz NOT NULL DEFAULT now()
);

CREATE INDEX IF NOT EXISTS snow_removal_geom_idx
    ON public.snow_removal USING GIST (geom);

COMMENT ON TABLE public.snow_removal IS
    'Tronçons de rue et état du chargement de la neige, importés depuis infoneige.ca (données de la Ville de Montréal, CC BY 4.0).';

COMMENT ON COLUMN public.snow_removal.code IS
    'Code brut renvoyé par genxml2.php. Le mapping provisoire est dans la vue snow_removal_status.';

CREATE OR REPLACE VIEW public.snow_removal_status AS
SELECT
    id,
    code,
    geom,
    imported_at,
    CASE code
        -- 0 : aucune information / aucune opération en cours.
        WHEN 0 THEN 'no_info'
        -- 1, 2 : vert, chargement terminé.
        WHEN 1 THEN 'completed'
        WHEN 2 THEN 'completed'
        -- 3, 6 : jaune, chargement planifié.
        WHEN 3 THEN 'planned'
        WHEN 6 THEN 'planned'
        -- 4, 7 : rouge, chargement en cours.
        WHEN 4 THEN 'in_progress'
        WHEN 7 THEN 'in_progress'
        -- 5 : cyan, aucun chargement planifié.
        WHEN 5 THEN 'not_planned'
        -- 8, 9 : autres états (observations, remorquage…).
        ELSE 'other'
    END AS status
FROM public.snow_removal;
