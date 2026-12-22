-- Recherche du lieu nommé le plus proche d'un point (itinéraires, panneau
-- de point) : sans index spatial, chaque requête parcourt toute la vue.
create index if not exists name_query_geom_idx
    on name_query using gist (geom);
