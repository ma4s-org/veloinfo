-- Déneigement de la Ville de Québec.
--
-- La couche ne contenait que les tronçons linéaires de Montréal. Québec
-- publie des polygones d'opération en cours et des feux clignotants : la
-- table est donc généralisée avec la ville, le type d'objet et son statut
-- brut. Les identifiants de chaque source ne sont uniques que par ville et
-- par type (OBJECTID côté Québec, identifiant Géobase côté Montréal).

DROP VIEW IF EXISTS public.snow_removal_status;

ALTER TABLE public.snow_removal
    ADD COLUMN IF NOT EXISTS city text NOT NULL DEFAULT 'montreal',
    ADD COLUMN IF NOT EXISTS kind text NOT NULL DEFAULT 'street',
    ADD COLUMN IF NOT EXISTS name text,
    ADD COLUMN IF NOT EXISTS raw_status text,
    ADD COLUMN IF NOT EXISTS detail text;

ALTER TABLE public.snow_removal ALTER COLUMN code DROP NOT NULL;

ALTER TABLE public.snow_removal
    ALTER COLUMN geom TYPE public.geometry(Geometry, 3857)
    USING public.ST_SetSRID(geom, 3857);

ALTER TABLE public.snow_removal DROP CONSTRAINT IF EXISTS snow_removal_pkey;
ALTER TABLE public.snow_removal ADD PRIMARY KEY (city, kind, id);

COMMENT ON TABLE public.snow_removal IS
    'État du déneigement (Montréal et Québec). Montréal : tronçons de rue importés via infoneige.ca (Ville de Montréal, CC BY 4.0). Québec : opérations en cours et feux clignotants importés du service ArcGIS de la Ville de Québec (CC BY 4.0).';

COMMENT ON COLUMN public.snow_removal.city IS
    'Ville source : montreal ou quebec.';

COMMENT ON COLUMN public.snow_removal.kind IS
    'Type d''objet : street (tronçon Montréal), operation (opération Québec), light (feu clignotant Québec).';

COMMENT ON COLUMN public.snow_removal.name IS
    'Nom lisible fourni par la source (rue ou numéro de feu clignotant).';

COMMENT ON COLUMN public.snow_removal.code IS
    'Code brut renvoyé par genxml2.php (Montréal seulement). Le mapping est dans la vue snow_removal_status.';

COMMENT ON COLUMN public.snow_removal.raw_status IS
    'Statut brut renvoyé par la source (STATUT côté Québec).';

COMMENT ON COLUMN public.snow_removal.detail IS
    'Information complémentaire de la source, par exemple l''état du stationnement pour un feu clignotant.';

CREATE OR REPLACE VIEW public.snow_removal_status AS
SELECT
    id,
    city,
    kind,
    code,
    name,
    raw_status,
    detail,
    geom,
    imported_at,
    CASE
        WHEN city = 'montreal' THEN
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
            END
        -- Québec : les libellés sont en français et peuvent varier. On les
        -- rapproche des mêmes états que Montréal sans dépendre d'un code.
        WHEN raw_status ILIKE '%planifi%' THEN 'planned'
        WHEN raw_status ILIKE '%prévu%' THEN 'planned'
        WHEN raw_status ILIKE '%termin%' THEN 'completed'
        WHEN raw_status ILIKE '%complété%' THEN 'completed'
        -- La couche « Opération déneigement en cours » ne contient que des
        -- opérations actives : on l'affiche même si le libellé change.
        WHEN kind = 'operation' THEN 'in_progress'
        WHEN raw_status ILIKE '%allumé%' THEN 'in_progress'
        WHEN detail ILIKE '%interdit%' THEN 'in_progress'
        WHEN raw_status ILIKE '%éteint%' THEN 'not_planned'
        WHEN raw_status ILIKE '%hors service%' THEN 'other'
        ELSE 'other'
    END AS status
FROM public.snow_removal;
