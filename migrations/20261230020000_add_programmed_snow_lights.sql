-- Feux clignotants programmés de la Ville de Québec.
--
-- La source distingue « En fonction », « Programmé », « Éteint » et « Hors
-- service ». On mappe désormais « Programmé » vers l'état `planned` et
-- « En fonction » vers `in_progress` (sans dépendre uniquement du champ
-- stationnement), afin de pouvoir afficher les feux programmés sur la carte.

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
        WHEN raw_status ILIKE '%programm%' THEN 'planned'
        WHEN raw_status ILIKE '%termin%' THEN 'completed'
        WHEN raw_status ILIKE '%complété%' THEN 'completed'
        -- La couche « Opération déneigement en cours » ne contient que des
        -- opérations actives : on l'affiche même si le libellé change.
        WHEN kind = 'operation' THEN 'in_progress'
        WHEN raw_status ILIKE '%allumé%' THEN 'in_progress'
        WHEN raw_status ILIKE '%en fonction%' THEN 'in_progress'
        WHEN detail ILIKE '%interdit%' THEN 'in_progress'
        WHEN raw_status ILIKE '%éteint%' THEN 'not_planned'
        WHEN raw_status ILIKE '%hors service%' THEN 'other'
        ELSE 'other'
    END AS status
FROM public.snow_removal;
