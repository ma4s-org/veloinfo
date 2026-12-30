-- Rattachement des sessions de statistiques à l'utilisateur connecté.
--
-- Le visiteur anonyme est identifié par un cookie first-party `vi_visitor`
-- (UUID), avec le `localStorage` comme secours. Quand un utilisateur est
-- connecté (compte Fédivers relié au cookie `uuid`, ou compte Keycloak dans
-- `userinfo`), la session porte aussi son identifiant utilisateur. Cela permet
-- de regrouper ses sessions même si le cookie visiteur a été perdu ou changé.

alter table usage_session
    add column user_id uuid;

create index usage_session_user_idx
    on usage_session (user_id, last_seen desc)
    where user_id is not null;
