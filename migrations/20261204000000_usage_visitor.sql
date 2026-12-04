-- Identifiant visiteur anonyme, distinct de la session.
--
-- Il est conservé dans le `localStorage` du navigateur et permet de relier les
-- sessions successives d'un même navigateur (par exemple après le délai de
-- 30 minutes qui ferme une session). Ce n'est pas un compte utilisateur : il
-- ne contient aucune donnée personnelle et reste propre au navigateur.

alter table usage_session
    add column visitor_id uuid;

create index usage_session_visitor_idx
    on usage_session (visitor_id, last_seen desc)
    where visitor_id is not null;
