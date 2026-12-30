-- Recherche plus rapide et plus fiable, notamment pour les requêtes à
-- plusieurs mots.
--
-- 1. Index GIN d'expression sur address_node : la recherche d'adresse calculait
--    to_tsvector à la volée sur ~4,7M de lignes (seq scan complet à chaque
--    tentative).
-- 2. Index B-tree sur housenumber pour accompagner la recherche texte.
-- 3. prefix_tsquery(text) : construit un tsquery avec :* sur chaque mot
--    (pas seulement le dernier), gère les mots composés (Saint-Den,
--    St-Denis...) et développe les abréviations usuelles (st -> saint/sainte,
--    ste -> sainte, av -> avenue, bd -> boulevard, etc.).
--    Ex. « rue St-Den » -> 'rue':* & ('saint-den':* | 'sainte-den':* | 'st-den':* | 'street-den':*)
--
-- Les fonctions restent en place lors d'un import ; import.sh recrée les
-- index sur les tables recréées.

create or replace function public.immutable_unaccent(text)
returns text
language sql
immutable
parallel safe
strict
as $$
    select public.unaccent('public.unaccent'::regdictionary, $1);
$$;

create or replace function prefix_tsquery(query text)
returns tsquery
language sql
stable
parallel safe
set jit = off
as $$
    with recursive aliases(abbr, expansion) as (
        values
            -- Saint / Sainte / rues (fr et en)
            ('st', 'saint'),
            ('st', 'sainte'),
            ('ste', 'sainte'),
            ('st', 'street'),
            ('ste', 'suite'),
            -- Types de voie (français)
            ('av', 'avenue'),
            ('ave', 'avenue'),
            ('bd', 'boulevard'),
            ('boul', 'boulevard'),
            ('blvd', 'boulevard'),
            ('ch', 'chemin'),
            ('rte', 'route'),
            ('rg', 'rang'),
            ('rge', 'rang'),
            ('pl', 'place'),
            ('cr', 'croissant'),
            ('cres', 'crescent'),
            ('imp', 'impasse'),
            ('all', 'allee'),
            ('prom', 'promenade'),
            ('sent', 'sentier'),
            ('espl', 'esplanade'),
            ('mtee', 'montee'),
            ('cte', 'cote'),
            ('aut', 'autoroute'),
            ('qu', 'quai'),
            -- Titres
            ('mgr', 'monseigneur'),
            ('dr', 'docteur'),
            ('pr', 'professeur'),
            -- Types de voie (anglais, Ontario / Nouveau-Brunswick)
            ('rd', 'road'),
            ('hwy', 'highway'),
            ('ln', 'lane'),
            ('pkwy', 'parkway'),
            ('sq', 'square'),
            ('terr', 'terrace'),
            ('trl', 'trail'),
            ('cir', 'circle'),
            ('ct', 'court'),
            ('dr', 'drive'),
            -- Directions
            ('o', 'ouest'),
            ('e', 'est'),
            ('n', 'nord'),
            ('s', 'sud')
    ),
    tokens AS (
        SELECT token, ord
        FROM regexp_split_to_table(
            lower(public.immutable_unaccent(coalesce(query, ''))),
            '[^[:alnum:]-]+'
        ) WITH ORDINALITY AS t(token, ord)
        WHERE token <> '' AND token <> '-'
    ),
    token_parts AS (
        SELECT tok.ord AS token_ord, part, part_ord,
               count(*) OVER (PARTITION BY tok.ord) AS part_count
        FROM tokens tok
        CROSS JOIN LATERAL regexp_split_to_table(tok.token, '-')
            WITH ORDINALITY AS p(part, part_ord)
        WHERE part <> ''
    ),
    part_alts AS (
        SELECT DISTINCT tp.token_ord, tp.part_ord, tp.part_count, alt, is_prefix
        FROM token_parts tp
        CROSS JOIN LATERAL (
            SELECT
                tp.part AS alt,
                NOT EXISTS (
                    SELECT 1 FROM aliases a
                    WHERE a.abbr = tp.part OR a.expansion = tp.part
                ) AS is_prefix
            UNION
            SELECT a.expansion, false
            FROM aliases a
            WHERE a.abbr = tp.part
            UNION
            SELECT a.abbr, false
            FROM aliases a
            WHERE a.expansion = tp.part AND length(a.abbr) >= 2
            UNION
            SELECT (mm.m[1] || f.suffix)::text, false
            FROM (SELECT regexp_match(tp.part, '^([0-9]+)(ere|re|er|e|eme)$') AS m) mm
            CROSS JOIN (VALUES ('re'), ('er'), ('e'), ('ere'), ('eme')) AS f(suffix)
            WHERE mm.m IS NOT NULL
              AND (
                  f.suffix = 'e'
                  OR (mm.m[1] = '1' AND f.suffix IN ('re', 'er', 'ere'))
                  OR (mm.m[1] <> '1' AND f.suffix = 'eme')
              )
        ) alts
    ),
    -- Mot simple : préfixe, ou forme exacte si c'est une abréviation connue.
    simple_tokens AS (
        SELECT token_ord,
               '(' || string_agg(
                   quote_literal(alt) || CASE WHEN is_prefix THEN ':*' ELSE '' END,
                   ' | '
               ) || ')' AS clause
        FROM part_alts
        WHERE part_count = 1
        GROUP BY token_ord
    ),
    -- Mot composé (Saint-Denis, St-Den...) : on développe chaque partie puis on
    -- exige le lexème composé, ce qui garde la recherche précise (pas de
    -- correspondance entre « Denault » et « Saint-Jean »).
    compound_variants AS (
        SELECT token_ord, part_ord, alt AS phrase, part_count
        FROM part_alts
        WHERE part_count > 1 AND part_ord = 1
        UNION ALL
        SELECT cv.token_ord, pa.part_ord, cv.phrase || '-' || pa.alt, cv.part_count
        FROM compound_variants cv
        JOIN part_alts pa
          ON pa.token_ord = cv.token_ord
         AND pa.part_ord = cv.part_ord + 1
    ),
    compound_tokens AS (
        SELECT token_ord,
               '(' || string_agg(quote_literal(phrase) || ':*', ' | ') || ')' AS clause
        FROM compound_variants
        WHERE part_ord = part_count
        GROUP BY token_ord
    ),
    token_clauses AS (
        SELECT token_ord, clause FROM simple_tokens
        UNION ALL
        SELECT token_ord, clause FROM compound_tokens
    )
    SELECT string_agg(clause, ' & ' ORDER BY token_ord)::tsquery
    FROM token_clauses;
$$;

create index if not exists address_node_tsvector_idx
    on address_node using gin (
        to_tsvector(
            'simple',
            public.immutable_unaccent(coalesce(street, '') || ' ' || coalesce(city, ''))
        )
    );

create index if not exists address_node_housenumber_idx
    on address_node (housenumber);

analyze address_node;
