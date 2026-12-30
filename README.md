# install
Do 'docker-compose up'

When everything is there connect to the dev container. 
with VSCode install the remote development plugin.

Do 'Attach to running container'

# Import the data
run import.sh

when it is done reload the martin server: 
docker-compose restart martin

look at the map from localhost:3000

# Travaux routiers

Les travaux en cours sont importés au démarrage de l'application puis chaque
nuit à 1 h (heure de Montréal), et recalés sur le réseau routier
OpenStreetMap. Seuls les travaux actifs sont conservés : les entraves
planifiées ou à venir sont ignorées.

| Source | Données | Remarque |
| --- | --- | --- |
| Montréal | WFS `entraves-polygonales` | Une seule requête GeoJSON remplace l'ancien parcours de tuiles vectorielles. Les zones sont découpées sur les rues et les pistes cyclables OSM (`transportation` + `all_way`) pour un affichage en lignes ; les zones hors rue restent des polygones. |
| Westmount | `InfoTravauxPublic*`, état « en cours » | |
| Québec | Flux WZDX `event_status = active` | |
| Laval | Service ArcGIS `ing/Obstruction_14_jours` | Couches « rues barrées » et « entrave partielle » ; l'opération `identify` est utilisée car `query` ne renvoie pas les géométries. Données de la Ville de Laval (CC-BY 4.0). |
| Lévis | Service ArcGIS `TravauxInfra` | Couches « pavage » et « infrastructure linéaire en cours » ; les travaux ponctuels ne sont pas encore importés. Données de la Ville de Lévis. |
| Dorval | ArcGIS `Entraves2410_Vue` | Entraves ponctuelles actives. |
| Hampstead | ArcGIS `Reseau_Infotravaux_2023_Hampstead_L` | Tronçons de rue avec `Travaux <> 0`. |
| Mont-Royal | API publique Opatech `public/get_projects` | Tronçons des projets en cours. |
| Dollard-des-Ormeaux | Variable `actMapData` de la carte interactive | Points des travaux `en-cours`, hors parcs. |
| Gatineau | API publique Opatech `public/get_projects` | Tronçons des projets en cours. |
| Sherbrooke | ArcGIS `Travaux/FeatureServer/0` | Travaux en cours. |
| Longueuil | ArcGIS `Gestion_des_entraves_Diffusion/FeatureServer/1` | Zones d'entraves découpées sur le réseau OSM. |
| Trois-Rivières | GeoJSON « Avis de grands travaux » | Zones découpées sur le réseau OSM. |
| Saguenay | GeoJSON « Chantiers - 511 » | Tronçons en cours. |
| Repentigny | API Open511 `/api/events/` | Événements actifs. |
| Drummondville | ArcGIS `Travaux_2023/FeatureServer/1` | Tronçons avec `EtatTravaux = 1`. |
| Ottawa | API JSON de la carte de circulation `traffic.ottawa.ca/map/service/events` | Événements `CONSTRUCTION` actifs (Ville d'Ottawa, LRT et MTO), géométries ponctuelles et linéaires déjà alignées. Données de la Ville d'Ottawa (licence de données ouvertes v2.0). |

Les autres municipalités de l'île (Baie-D'Urfé, Beaconsfield, Côte-Saint-Luc,
Kirkland, Montréal-Est, Montréal-Ouest, Pointe-Claire,
Sainte-Anne-de-Bellevue, Senneville et L'Île-Dorval) ne publient pas de
géométrie exploitable pour l'instant ; elles restent à intégrer si une source
machine est publiée.

La couche des travaux n'est affichée qu'à partir du zoom 11 pour éviter de
surcharger la carte de loin.

Un clic sur une zone ou un tronçon en travaux se comporte comme un clic
ordinaire : il place le pointeur et propose l'itinéraire, le signalement et
l'annulation, tout en affichant l'impact, la période, la rue et la municipalité
source dans le panneau. Les travaux qui ne sont pas affichés sur la carte
(stationnement ou trottoir seulement) n'apparaissent pas dans ce panneau.

## Points nommés

Un clic sur la carte place le pointeur et affiche les données disponibles sur le
point nommé le plus proche : nom, catégorie (atelier vélo, eau potable, parking
vélo, station Bixi, parc, commerce, etc.) et détails OpenStreetMap utiles
(adresse, horaires, téléphone, site web, capacité, opérateur, accessibilité…).
Les données proviennent des tags OSM importés dans `name` par `import.lua` et
exposés par la vue `name_query`.

Le panneau affiche aussi, pour le point cliqué (même sans point OSM nommé), la
neige au sol issue de l'analyse ECCC CaLDAS-NSRPS : quantité, moment de
l'analyse et source.

## Impact sur les trajets à vélo

Chaque travail porte un `impact` : `traffic` (voie de circulation touchée),
`bike_path` (piste ou bande cyclable touchée), `blocked` (rue fermée),
`parking` (stationnement seulement), `sidewalk` (trottoir seulement), `other`
(autre impact sans effet vélo) ou `unknown` (la source ne permet pas de
savoir).

La carte et le calcul d'itinéraire ne retiennent que `traffic`, `bike_path`,
`blocked` et `unknown`. Les travaux qui ne touchent que le stationnement ou un
trottoir sont donc masqués, mais restent en base. Les sources sans information
d'impact gardent `unknown` et restent affichées : on ne cache jamais un travail
qu'on ne sait pas classer.

L'information est déduite des champs d'impact de Montréal, Laval, Longueuil,
Mont-Royal, Gatineau, Québec, Sherbrooke, Saguenay, Repentigny, Hampstead et
Ottawa. Les autres sources restent en `unknown`.

En production, le service Martin doit démarrer avec le fichier
`martin/config.yaml` (`--config /config.yaml`). Ce fichier active le cache des
tuiles (une heure) et fixe les bornes de la source `road_work`. Les URL des
tuiles de travaux contiennent une version (`?v=<date>-<max_id>-<count>`) qui
change à chaque import : le navigateur et le CDN renouvellent donc leurs tuiles
automatiquement. Martin 1.6 ne tient pas compte de cette version dans sa
propre clé de cache ; après un import manuel, ses tuiles restent au plus une
heure en mémoire (ou redémarrer Martin pour les voir immédiatement).

Attention au cumul des deux caches : si le navigateur demande la nouvelle URL
pendant que Martin a encore l'ancienne tuile en mémoire, il peut conserver
cette ancienne tuile sous la nouvelle URL pendant 24 h. Après un import manuel,
il faut donc redémarrer Martin **avant** de recharger la carte, ou vider le
cache du navigateur. C'est ce qui explique des résultats différents selon le
niveau de zoom : certaines tuiles ont été mises en cache avant l'import,
d'autres après.

En cas d'échec d'import d'une source, une Note est publiée sur le Fédivers
(au plus une fois par six heures pour la même liste de sources). Elle reste
consultable à `/ap/import-error/{id}`.

L'import peut être lancé manuellement :

```sh
cargo run -- --fetch-road-work [montreal|westmount|quebec|laval|levis|dorval|hampstead|montroyal|ddo|gatineau|sherbrooke|longueuil|trois-rivieres|saguenay|repentigny|drummondville|ottawa]
```

## Déneigement (Montréal et Québec)

La couche « Déneigement » affiche l'état des opérations de déneigement rue par
rue à Montréal et à Québec. Elle est importée au démarrage puis toutes les
heures, et peut être lancée manuellement :

```sh
cargo run -- --fetch-snow-removal [montreal|quebec]
```

Sans argument, les deux villes sont importées. Chaque import ne remplace que
ses propres lignes (`city = 'montreal'` ou `city = 'quebec'`) : un échec d'un
côté ne vide pas l'autre. En cas d'échec ou de réponse incomplète, l'import
précédent de la ville concernée est conservé.

### Montréal

L'import interroge `genxml2.php` sur l'île de Montréal et remplace les
tronçons de la table `snow_removal`. Les données proviennent du système
Planif-Neige de la Ville de Montréal et sont publiées par
[Info Neige](https://www.infoneige.ca/) sous licence CC BY 4.0. Info Neige
n'expose pas d'API officielle : l'endpoint utilisé est celui de sa carte et
peut changer sans préavis.

### Québec

L'import interroge le FeatureServer public utilisé par la carte
[Info-Déneigement](https://www.ville.quebec.qc.ca/citoyens/deneigement/info-deneigement.aspx)
de la Ville de Québec (CC BY 4.0). L'ancien service `carte.ville.quebec.qc.ca`
n'expose plus d'API REST ; les couches sont lues sur `services1.arcgis.com` et
le service peut changer sans préavis. Deux couches sont importées :

| Couche | Géométrie | Contenu |
| --- | --- | --- |
| Opération déneigement en cours | polygones | Opérations en cours (`NOM`, `STATUT`) ; vide lorsqu'aucune opération n'est en cours |
| Feux clignotants | points | État du feu et du stationnement ; seuls les feux allumés (rouge) et programmés (orange) sont affichés sur la carte. La rue OSM la plus proche est associée à chaque feu actif (`kind = 'light_street'`) et colorée comme les rues d'Info Neige (rose soutenu en cours, rose pâle pointillé planifié). |

Le service est en EPSG:32187 (MTM zone 7) : les requêtes demandent
l'EPSG:4326, puis PostGIS reprojette les géométries en EPSG:3857. Les
résultats sont paginés par lots de 2 000 objets.

Seuls les états « en cours » (rose soutenu) et « planifié » (rose pâle) sont
affichés par défaut, à partir du zoom 11. Les codes bruts de Montréal et les
statuts bruts de Québec sont conservés dans `snow_removal` et traduits par la
vue `snow_removal_status` : le mapping pourra être ajusté sans réimporter. Un
clic sur un tronçon, une zone ou un feu ouvre un panneau avec l'emplacement,
l'état et un lien vers la source.

## Neige au sol

La table `city_snow` est alimentée automatiquement pour toutes les villes.
L'import est lancé au démarrage en production puis toutes les heures à la
minute 20, et peut être lancé manuellement :

```sh
cargo run -- --fetch-snow-on-ground
```

L'import télécharge l'analyse de neige au sol **CaLDAS-NSRPS** du Service
météorologique du Canada (grille HRDPS 2,5 km, publiée toutes les 3 heures)
via le service WCS de GeoMet (`geo.weather.gc.ca`), sous forme d'un GeoTIFF
float32 couvrant l'emprise des villes. Chaque ville est échantillonnée à son
point représentatif (`ST_PointOnSurface` de la géométrie) : elle est
considérée enneigée à partir de **1 cm** de neige au sol.

La même grille est conservée dans la table `snow_analysis_grid` avec
l'horodatage de l'analyse (récupéré dans le nom du fichier GeoMet). Le panneau
d'un point cliqué sur la carte échantillonne cette grille à la position du
point et affiche la quantité, le moment de l'analyse et la source : la ville
et le point utilisent donc la même source ECCC/CaLDAS.

En cas d'échec réseau ou de réponse invalide, l'état précédent est conservé.
Si des villes changent d'état, le cache de routage est vidé.

Données : Environnement et Changement climatique Canada (licence du
gouvernement ouvert – Canada).


# Statistiques d'usage

Matomo n'est plus nécessaire : le suivi est intégré à l'application et le
tableau de bord est disponible publiquement à `/stats`.

Le navigateur envoie une activité à `/stats/track`. Le suivi reste volontairement
minimal, anonyme pour les visiteurs non connectés :

* identifiant de session aléatoire conservé dans `localStorage`, partagé entre
  les onglets du même navigateur ; une nouvelle session démarre après 30
  minutes d'inactivité ;
* identifiant visiteur aléatoire, distinct de la session, conservé par le
  serveur dans un cookie first-party `vi_visitor` (`HttpOnly`, un an) et
  envoyé par le `localStorage` comme secours, pour relier les sessions
  successives du même navigateur ;
* si un utilisateur est connecté (compte Fédivers relié au cookie `uuid`, ou
  compte Keycloak), la session est aussi rattachée à son identifiant de
  compte, ce qui permet de regrouper ses sessions entre navigateurs ;
* centre et zoom de la carte consultée, jamais la position GPS ;
* page visitée, langue, taille d'écran et type d'appareil déduit du
  `User-Agent` (stocké sous forme de libellé, pas en clair).

Aucune adresse IP n'est enregistrée ; pour un visiteur non connecté, aucune
donnée personnelle ne l'est non plus. Le suivi est first-party : il ne dépose
pas de cookie publicitaire et n'utilise pas l'en-tête `Do Not Track`.

Le tableau de bord `/stats` se rafraîchit toutes les 15 secondes. Il affiche la
carte des dernières zones consultées, les sessions en direct (activité dans les
cinq dernières minutes), les pages vues et les actions des 24 heures, la part
des plateformes (appareil, système d’exploitation et navigateur), un graphique
du trafic par jour,
semaine ou mois, ainsi que le détail de chaque
session (durée, appareil, navigateur, langue, zone et référent). Le détail d'une
session liste aussi les autres sessions du même compte connecté, ou à défaut
du même visiteur anonyme, et les affiche sur la carte (points orange), y compris
celles qui sortent de la période sélectionnée. Les données sont exposées en JSON à `/stats/sessions` et conservées
dans les tables `usage_session` et `usage_event`.

Les itinéraires demandés sont listés dans le tableau de bord. Au survol d'une
ligne, leur tracé est recalculé à la demande et affiché dans un aperçu
cartographique (`/stats/routes/{id}/geometry`). Ce calcul est mis en cache en
mémoire et ne compte pas comme une nouvelle demande d'itinéraire.

## Importer l'historique Matomo

Les visites déjà enregistrées par Matomo peuvent être importées :

```sh
./import_matomo.sh
```

Matomo ne fait plus partie de la stack Docker. Le script s'adresse à une base
MariaDB/MySQL externe via le client `mysql` (variables `MATOMO_DB_*`, préfixe
`MATOMO_TABLE_PREFIX`, défaut `matomo_`), ou à un export TSV déjà produit avec
`MATOMO_EXPORT_FILE=sessions.tsv`. On peut limiter la période avec
`MATOMO_SINCE=AAAA-MM-JJ`.

Différences avec le suivi intégré :

* la position des sessions importées vient du centre de carte présent dans
  l'URL Matomo (`lat`, `lng`, `zoom`) lorsqu'il existe ; sinon, elle est
  déduite par Matomo à partir de l'IP (ville approximative) et le zoom est
  inconnu. Si aucune des deux n'est disponible, la session est importée sans
  position et n'apparaît pas sur la carte ;
* les pages vues d'une session sont importées sous forme de total, pas
  d'événement individuel ;
* ni l'adresse IP ni l'identifiant visiteur de Matomo ne sont lus.

En production, l'export peut aussi être transmis directement au binaire déjà
compilé :

```sh
docker compose exec -T veloinfo /app/veloinfo --import-matomo - < sessions.tsv
```

Les sessions importées portent `source = 'matomo'` et sont signalées comme
telles dans le détail. L'import est idempotent : relancer le script ne crée pas
de doublon. Les conteneurs Matomo ont été retirés de `docker-compose.yaml` ; les
volumes `matomo` et `matomo-db` peuvent être conservés comme sauvegarde, puis
supprimés manuellement quand ils ne sont plus nécessaires.

# Aperçus de partage (Open Graph)

Quand une URL de la carte est collée dans Discord, Slack, Mastodon, Facebook
ou un message texte, l'aperçu utilise le protocole **Open Graph** (`og:title`,
`og:description`, `og:image`, `og:url`), complété par les **Twitter Cards**
(`twitter:card`) pour X.

La page d'accueil lit les paramètres de la vue (`lat`, `lng`, `zoom`, et les
extrémités `start_*` / `end_*` d'un itinéraire ou `point_*` d'un point) et
émet des balises dynamiques. `og:image` pointe vers `/preview.png`, une
capture **Chromium headless** de la carte MapLibre réelle : même style, mêmes
calques (pistes cyclables, travaux, neige), avec le logo et un repère aux
extrémités d'un itinéraire. L'image fait 1200 × 630 pixels, taille attendue
par la plupart des clients.

Les captures sont mises en cache dans `MAP_CACHE_DIR/views` pendant 24 h
pour éviter de relancer Chromium à chaque requête. Si Chromium n'est pas
disponible, une image de repli avec le logo est servie. Les URL absolues des
balises reposent sur `VELOINFO_URL`, qui doit donc être l'URL publique du
site.

# Fédivers (ActivityPub)

Vélo info expose un compte ActivityPub qui rend les commentaires disponibles
sur le Fédivers (Mastodon, GoToSocial, Pleroma, etc.).

* Compte principal : `@veloinfo@<domaine>` (en production : `@veloinfo@veloinfo.quebec`)
* Compte d'alertes : `@veloinfo-alertes@<domaine>` (nom configurable)
* WebFinger : `/.well-known/webfinger` (les deux comptes)
* Acteur principal : `/ap/actor`
* Acteur d'alertes : `/ap/alert-actor`
* Boîte de réception : `/ap/actor/inbox` et `/ap/inbox` (shared inbox)
* Boîte de réception des alertes : `/ap/alert-actor/inbox`
* Notes : `/ap/comment/{id}`
* Notes d'erreur d'import : `/ap/import-error/{id}`
* Vignette cartographique : `/report/{id}/map.png`
* Fil d'une contribution : `/ap/report/{id}`
* Outbox : `/ap/actor/outbox`
* Outbox des alertes : `/ap/alert-actor/outbox`
* Page d'explication : `/fediverse`
* Connexion personnelle : formulaire POST `/fediverse/connect`, retour sur `/fediverse/callback`
* État de connexion : `/fediverse/me`, déconnexion : `/fediverse/disconnect`

Chaque commentaire local est publié comme une `Note` ActivityPub. Les abonnés
reçoivent les nouveaux commentaires, et les réponses envoyées depuis le
Fédivers sont enregistrées dans `report_comment` puis affichées comme les
autres réponses. Les réponses locales à un message distant sont également
livrées à l'auteur de ce message.

Les requêtes GET sortantes vers les autres instances sont signées (HTTP
Signatures), ce qui est indispensable pour les instances en mode
`authorized fetch`, dont `mastodon.social`. Lors d'un nouvel abonnement, les
20 derniers commentaires sont aussi renvoyés à l'abonné pour amorcer son fil.

Chaque Note joint une vignette de la carte (`/report/{id}/map.png`) générée
à partir du réseau de rues et de la géométrie de la contribution, ainsi que
la photo du commentaire lorsqu'il y en a une. La vue couvre 400 mètres de
large, et s'élargit seulement si la contribution est plus grande. L'attribution
OpenStreetMap est incluse dans le texte du message.

La vignette est capturée par **Chromium headless** à partir d'une page
MapLibre dédiée (`/report/{id}/map-render`), ce qui donne le rendu détaillé
de la carte (rues, pistes cyclables, bâtiments, hydrographie, noms de lieux).
Un rendu Rust simplifié sert de repli si Chromium n'est pas disponible.
L'image générée est mise en cache dans `MAP_CACHE_DIR` pour éviter de
relancer Chromium à chaque requête. La vignette est préparée **avant** la
livraison de la Note : les instances distantes téléchargent la pièce jointe
dès réception et peuvent sinon expirer pendant la génération, ce qui donne
une image noire dans Mastodon. Une capture entièrement noire ou transparente
est rejetée et remplacée par le rendu Rust.

## Connexion avec son propre compte Fédivers

En plus du compte principal, chaque utilisateur peut relier son propre compte
Mastodon, GoToSocial, Pleroma ou Akkoma. Le menu de la carte propose
« Se connecter avec le Fédivers » : l'utilisateur saisit le domaine de son
instance, autorise Vélo info sur celle-ci, puis les nouveaux signalements sont
publiés automatiquement sur son compte (texte, lien, vignette de la carte et
photo éventuelle).

La connexion utilise l'API Mastodon-compatible en OAuth 2.0. Vélo info ne
reçoit jamais le mot de passe : il conserve seulement un jeton d'accès, stocké
dans `fediverse_accounts`. Ce jeton est sensible : l'accès à PostgreSQL doit
être restreint. Les signalements déjà publiés sont suivis dans
`fediverse_publications` ; en cas d'échec réseau, un worker retente la
publication jusqu'à cinq fois. Les commentaires et réponses continuent d'être
fédérés par le compte principal `@veloinfo@<domaine>` afin que les réponses
envoyées depuis le Fédivers restent visibles sur la carte.

## Configuration

Les variables suivantes sont optionnelles :

| Variable | Défaut | Description |
| --- | --- | --- |
| `VELOINFO_URL` | `http://localhost:3000` | URL publique du site. Elle doit être en HTTPS en production. |
| `FEDIVERSE_USERNAME` | `veloinfo` | Nom du compte (`acct:nom@domaine`). |
| `FEDIVERSE_NAME` | `Vélo info` | Nom affiché de l'acteur. |
| `FEDIVERSE_SUMMARY` | présentation par défaut | Biographie de l'acteur. |
| `FEDIVERSE_ALERT_USERNAME` | `veloinfo-alertes` | Nom du compte séparé pour les alertes et erreurs d'import. |
| `FEDIVERSE_ALERT_NAME` | `Alertes Vélo info` | Nom affiché du compte d'alertes. |
| `FEDIVERSE_ALERT_SUMMARY` | présentation par défaut | Biographie du compte d'alertes. |
| `FEDIVERSE_VERIFY_SIGNATURES` | `true` | Vérifie les signatures HTTP des activités entrantes. À ne désactiver qu'en développement local. |
| `FEDIVERSE_VISIBILITY` | `public` | Visibilité des statuts publiés sur les comptes personnels (`public`, `unlisted`, `private`). |
| `FEDIVERSE_RENDER_URL` | `http://127.0.0.1:3000` | URL interne utilisée par Chromium pour charger les pages de rendu de la carte (vignettes ActivityPub et aperçus de partage). |
| `CHROMIUM_BIN` | détection automatique | Chemin explicite vers le binaire Chromium/Chrome. |
| `MAP_CACHE_DIR` | `$TMPDIR/veloinfo-maps` | Répertoire de cache des vignettes générées (ActivityPub et aperçus de partage). |

La clé RSA du compte principal est générée au premier démarrage et conservée
dans `ap_keys`. Le compte d'alertes a sa propre clé (`ap_alert_keys`) et ses
propres abonnés (`ap_alert_followers`). Les acteurs distants sont dans
`ap_remote_actors` et les livraisons en attente dans `ap_delivery_queue`
(avec relances automatiques et signature par la clé du compte concerné).
Les applications OAuth enregistrées sur les instances sont dans
`fediverse_apps`, les comptes personnels reliés dans `fediverse_accounts` et
les publications de signalements dans `fediverse_publications`.

En production, le site doit être joignable publiquement en HTTPS et le
reverse proxy doit transmettre `/.well-known/webfinger` ainsi que `/ap/*` et
`/fediverse/*` à l'application sans réécrire le chemin ni l'en-tête `Host` :
les signatures HTTP des activités entrantes en dépendent.

Attention : `veloinfo.ca` redirige actuellement vers `veloinfo.quebec` pour
la page d'accueil, mais pas pour `/.well-known/webfinger`. Le compte doit
donc être recherché sous `@veloinfo@veloinfo.quebec`. Pour que l'adresse en
`.ca` fonctionne aussi dans la recherche du Fédivers, il faut rediriger
`https://veloinfo.ca/.well-known/webfinger` vers
`https://veloinfo.quebec/.well-known/webfinger` (et idéalement `/ap/*`) au
niveau du proxy ou de Cloudflare.

# License
This project is licensed under either of

Apache License, Version 2.0, (LICENSE-APACHE or http://www.apache.org/licenses/LICENSE-2.0)
MIT license (LICENSE-MIT or http://opensource.org/licenses/MIT)

at your option