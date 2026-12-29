-- Les requêtes de nommage (panneau de point, lieux des itinéraires) font des
-- recherches ST_DWithin / plus proche voisin sur les vues matérialisées. Après
-- un import, import.sh recrée ces vues : les index spatiaux doivent être
-- recréés eux aussi (ils sont normalement créés dans import.sh, cette
-- migration répare les bases où l'import les avait supprimés).
create index if not exists name_query_geom_idx
    on name_query using gist (geom);

create index if not exists address_range_geom_idx
    on address_range using gist (geom);
