-- Recherche par catégorie : « Café » doit trouver les commerces tagués
-- amenity=cafe. La recherche filtre name_query par tags (opérateur @>) ; cet
-- index GIN évite un parcours complet de la vue matérialisée.
-- import.sh recrée la vue name_query et ses index lors d'un import.
create index if not exists name_query_tags_idx
    on name_query using gin (tags);
