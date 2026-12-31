# Documentation de Vélo info

Vélo info est une carte cyclable collaborative. Cette page regroupe les
informations utiles sur le calcul des itinéraires, la modification des données
OpenStreetMap, les sources de données, les travaux routiers, le déneigement et
le calendrier des mises à jour.

## Signalements citoyens

Les signalements servent à faire remonter un problème **temporaire** observé
sur le terrain : entrave non répertoriée, travaux, fermeture, revêtement
dégradé, danger, etc. Ils sont enregistrés dans la base de Vélo info et ne
modifient pas OpenStreetMap.

Pour créer un signalement :

1. cliquez sur la carte à l'endroit concerné pour ouvrir le panneau du point ;
2. cliquez sur **« signaler »** ;
3. cliquez sur la carte pour étendre le segment le long de la rue, puis
   ajoutez au besoin un nom, un commentaire et une photo (appareil photo ou
   fichier) ;
4. cliquez sur **« enregistrer »**.

Un compte n'est pas nécessaire : l'auteur est identifié par un cookie anonyme,
et le nom affiché est facultatif. Le signalement apparaît immédiatement sur la
carte et dans la liste des contributions. Chaque signalement peut recevoir des
commentaires et des réponses ; les réponses envoyées depuis le Fédivers sont
aussi enregistrées sur la carte.

Un signalement peut être **masqué** depuis son panneau de détail (bouton
« masquer ») puis réaffiché plus tard. Masqué, il reste consultable dans la
liste des contributions mais disparaît de la carte et n'est plus utilisé par le
calcul d'itinéraire. Un signalement actif sur un tronçon multiplie son coût par
10, immédiatement après l'enregistrement ou le masquage.

<img src="/pub/docs/signalement-bouton.jpg" alt="Panneau d'un point de la carte avec les boutons Itinéraire et Signaler" style="width:100%;max-width:500px;">

<img src="/pub/docs/signalement-formulaire.jpg" alt="Formulaire de signalement : segment sélectionné, nom, commentaire, photo et bouton Enregistrer" style="width:100%;max-width:720px;">

À ne pas confondre avec les **travaux routiers** officiels, importés
automatiquement des sources municipales, ni avec les corrections permanentes
d'OpenStreetMap. Pour une entrave temporaire absente des sources municipales,
utilisez le mode « signaler ».

## Itinéraires à vélo

Le calcul d'itinéraire utilise le réseau routier et cyclable importé
d'OpenStreetMap. Le départ et l'arrivée sont projetés sur le tronçon cyclable
ou routier le plus proche. Si les deux points sont sur le même tronçon, le
trajet direct est proposé.

Deux itinéraires sont calculés en parallèle :

- **l'itinéraire sûr**, proposé par défaut, privilégie les pistes cyclables,
  les bandes cyclables, les rues calmes et les pentes douces ;
- **l'itinéraire rapide**, plus proche du chemin le plus court, est moins
  sensible au confort des aménagements mais respecte les mêmes interdictions.

<img src="/pub/docs/itineraire.jpg" alt="Calculateur d'itinéraire dans Vélo info : itinéraire sécurisé et itinéraire rapide" style="width:100%;max-width:820px;">

Les principaux critères pris en compte sont :

- les aménagements cyclables : `highway=cycleway`, `cyclestreet=yes`,
  `cycleway=track`, `cycleway=lane`, `cycleway=shared_lane` et
  `cycleway=share_busway` sont favorisés par rapport à une rue ordinaire ;
- `bicycle=designated` rend une rue ou une voie de service nettement plus
  attractive ; `bicycle=dismount` est autorisé mais pénalisé ;
- les relations `route=bicycle` (dont la Route verte) apportent un léger bonus ;
- la pente est calculée à partir des altitudes SRTM : les montées sont
  pénalisées et les descentes sont plus rapides ;
- les revêtements rugueux (`surface=sett`, `cobblestone`,
  `unhewn_cobblestone`, `gravel`, `fine_gravel`) et `smoothness=bad` sont
  pénalisés ;
- les sens uniques sont respectés, sauf indication contraire vélo comme
  `oneway:bicycle=no` ou `cycleway:left:oneway=no` /
  `cycleway:right:oneway=no` ;
- les traversiers (`route=ferry`) sont autorisés par défaut ; le bouton
  « éviter traversier » permet de les exclure.

Certains tronçons sont interdits ou fortement déconseillés au calcul :

- `bicycle=no`, `highway=motorway`, `highway=proposed`,
  `highway=construction`, `abandoned=yes`, `access=private` (sauf si
  `bicycle=yes` ou `bicycle=designated`), `bicycle=discouraged` et
  `routing:bicycle=use_sidepath` ;
- `access=no` est très fortement pénalisé (par exemple une fermeture
  saisonnière `access:conditional=no @ (Nov 16-Mar 31)` évaluée à l'import) ;
- un passage piéton non marqué (`footway=crossing` + `crossing=unmarked`) n'est
  pas traversé, même en `bicycle=dismount` ;
- les travaux routiers actifs visibles sur la carte multiplient le coût du
  tronçon par 10 ;
- un signalement citoyen actif sur un tronçon multiplie aussi son coût par 10 ;
  un signalement désactivé n'a plus d'effet ;
- une rue piétonne (`highway=pedestrian`) n'est utilisée que si elle comporte
  une indication cyclable (`bicycle=yes`, `designated`, `dismount` ou un tag
  `cycleway*` reconnu).

### Neige et itinéraires

La présence de neige au sol est déterminée automatiquement pour chaque ville
(analyse CaLDAS-NSRPS d'Environnement et Changement climatique Canada). Quand
une ville est marquée enneigée :

- un tronçon avec `winter_service=no` n'est plus traversable ;
- une piste ou bande cyclable fermée l'hiver par
  `cycleway:conditional=no @ (snow)` (ou `cycleway:left:conditional` /
  `cycleway:right:conditional`) est retirée du calcul, comme sur la carte.

Cette information est propre à la carte Vélo info et ne modifie pas
OpenStreetMap.

## Modifier les données sur OpenStreetMap

Toutes les données de fond (rues, pistes cyclables, sens uniques, revêtements,
noms, points d'intérêt) proviennent d'OpenStreetMap. Pour corriger la carte ou
un itinéraire, il faut donc modifier OpenStreetMap.

Depuis la carte Vélo info, le menu propose **« Éditer sur OpenStreetMap »** :
il ouvre l'éditeur sur la zone et le niveau de zoom affichés. Il est aussi
possible de se rendre directement sur [openstreetmap.org](https://www.openstreetmap.org/)
et de créer un compte pour utiliser l'éditeur iD.

<img src="/pub/docs/menu-osm.jpg" alt="Menu de la carte Vélo info avec les entrées Documentation et Éditer sur OpenStreetMap" style="width:100%;max-width:340px;">

Quelques tags importants pour le vélo :

| Tag OSM | Effet dans Vélo info |
| --- | --- |
| `highway=cycleway` | Piste cyclable, très favorisée. |
| `highway=path` + `bicycle=designated` | Sentier cyclable, favorisé. |
| `highway=footway` + `bicycle=yes` ou `designated` | Trottoir ou passage autorisé aux vélos. |
| `highway=pedestrian` + `bicycle=yes` ou `cycleway=*` | Rue piétonne praticable à vélo. |
| `cycleway=track` / `lane` / `shared_lane` | Piste, bande ou voie partagée, avec des coûts différents. |
| `cycleway:left`, `cycleway:right`, `cycleway:both` | Aménagement d'un seul côté ou des deux côtés. |
| `cyclestreet=yes` | Rue cyclable, presque aussi confortable qu'une piste. |
| `bicycle=yes` / `designated` | Autorise ou privilégie le vélo. |
| `bicycle=no` | Interdit le tronçon au calcul d'itinéraire. |
| `bicycle=dismount` | Autorise le passage à pied avec le vélo, avec une pénalité. |
| `oneway=yes` + `oneway:bicycle=no` | Sens unique autorisé en contre-sens pour les vélos. |
| `surface=gravel` / `fine_gravel` / `sett` / `cobblestone` | Revêtement dégradé, pénalisé. |
| `smoothness=bad` | Chaussée en mauvais état, pénalisée. |
| `access=private` | Interdit sauf si `bicycle=yes` ou `designated`. |
| `access:conditional=no @ (Nov 16-Mar 31)` | Fermeture saisonnière prise en compte à la date de l'import. |
| `winter_service=no` | Fermé l'hiver lorsque la ville est marquée enneigée. |
| `cycleway:conditional=no @ (snow)` | Piste ou bande fermée en cas de neige. |
| `route=ferry` | Traversier autorisé dans les itinéraires. |
| Relation `route=bicycle` | Réseau cyclable, bonus léger. |
| Relation `route=bicycle` + `cycle_network=CA:QC:RV` | Réseau officiel de la Route verte. |

Pour les travaux ou entraves **temporaires**, il ne faut pas modifier
OpenStreetMap : utilisez plutôt le mode **signaler** de Vélo info, ou les
sources municipales des travaux. Les corrections OpenStreetMap, elles,
n'apparaissent qu'après la prochaine mise à jour quotidienne des données OSM
(voir la section « Mises à jour »).

## Sources de données

### OpenStreetMap et référentiels

| Source | Utilisation |
| --- | --- |
| Extraits Geofabrik : Québec, Ontario, Nouveau-Brunswick, Maine, Vermont et New York (coupé à la boîte `-79.0,43.0,-71.0,45.5`) | Réseau routier et cyclable, pistes, noms de rues, points nommés, limites de villes, adresses, océans et relief. |
| Données SRTM (`import_srtm.sh`) | Altitudes utilisées pour calculer la pente des tronçons. |
| `all_way` et `transportation` | Base du graphe routier, de l'affichage des pistes et du recalage des travaux et du déneigement. |
| Relations `route=bicycle` | Réseau cyclable et Route verte officielle du Québec. |

### Travaux routiers

Les travaux proviennent des sources municipales suivantes :

| Source | Données |
| --- | --- |
| Ville de Montréal | WFS `entraves-polygonales`, découpé sur le réseau OSM. |
| Ville de Westmount | `InfoTravauxPublic*`, état « en cours ». |
| Ville de Québec | Flux WZDX `event_status = active`. |
| Ville de Laval | Service ArcGIS `ing/Obstruction_14_jours` (données CC BY 4.0). |
| Ville de Lévis | Service ArcGIS `TravauxInfra` (pavage et infrastructure linéaire en cours). |
| Cité de Dorval | ArcGIS `Entraves2410_Vue`, entraves ponctuelles actives. |
| Ville de Hampstead | ArcGIS `Reseau_Infotravaux_2023_Hampstead_L`, tronçons avec `Travaux <> 0`. |
| Ville de Mont-Royal | API Opatech `public/get_projects`, tronçons en cours. |
| Ville de Dollard-des-Ormeaux | Points de la carte interactive `actMapData` (`en-cours`, hors parcs). |
| Ville de Gatineau | API Opatech `public/get_projects`, tronçons en cours. |
| Ville de Sherbrooke | ArcGIS `Travaux/FeatureServer/0`. |
| Ville de Longueuil | ArcGIS `Gestion_des_entraves_Diffusion/FeatureServer/1`, zones découpées sur le réseau OSM. |
| Ville de Trois-Rivières | GeoJSON « Avis de grands travaux », zones découpées sur le réseau OSM. |
| Ville de Saguenay | GeoJSON « Chantiers - 511 ». |
| Ville de Repentigny | API Open511 `/api/events/`, événements actifs. |
| Ville de Drummondville | ArcGIS `Travaux_2023/FeatureServer/1`, `EtatTravaux = 1`. |
| Ville d'Ottawa | API JSON de la carte de circulation `traffic.ottawa.ca/map/service/events`, événements `CONSTRUCTION` actifs (données de la Ville d'Ottawa, licence de données ouvertes v2.0). |

Les autres municipalités de l'île de Montréal (Baie-D'Urfé, Beaconsfield,
Côte-Saint-Luc, Kirkland, Montréal-Est, Montréal-Ouest, Pointe-Claire,
Sainte-Anne-de-Bellevue, Senneville et L'Île-Dorval) ne publient pas de
géométrie exploitable pour l'instant.

### Déneigement

| Ville | Source | Données |
| --- | --- | --- |
| Montréal | [Info Neige](https://www.infoneige.ca/) (`genxml2.php`), données de la Ville de Montréal (CC BY 4.0) | Tronçons de rue et état du chargement de la neige. Info Neige n'expose pas d'API officielle : l'endpoint utilisé est celui de sa carte et peut changer sans préavis. |
| Québec | Service ArcGIS public de la Ville de Québec (CC BY 4.0) | Polygones « Opération déneigement en cours » (`NOM`, `STATUT`) et points « Feux clignotants » (état du feu et du stationnement). |

### Neige au sol

| Source | Données |
| --- | --- |
| Environnement et Changement climatique Canada, CaLDAS-NSRPS 2,5 km via [GeoMet](https://geo.weather.gc.ca/geomet) (licence du gouvernement ouvert – Canada) | Analyse de profondeur de neige au sol `CaLDAS-NSRPS_2.5km_SnowDepth` (m), grille HRDPS 2,5 km mise à jour toutes les 3 heures, échantillonnée au point représentatif de chaque ville. La même grille est conservée pour le point cliqué sur la carte : le panneau affiche la quantité, le moment de l'analyse et la source. |

## Travaux routiers

Les travaux en cours sont importés au démarrage de l'application, puis chaque
nuit à **1 h (heure de Montréal)**, et recalés sur le réseau routier
OpenStreetMap. Seuls les travaux actifs sont conservés : les entraves
planifiées ou à venir sont ignorées.

Chaque travail porte un **impact** :

- `traffic` : voie de circulation touchée ;
- `bike_path` : piste ou bande cyclable touchée ;
- `blocked` : rue fermée ;
- `parking` : stationnement seulement ;
- `sidewalk` : trottoir seulement ;
- `other` : autre impact sans effet vélo ;
- `unknown` : la source ne permet pas de savoir.

La carte et le calcul d'itinéraire ne retiennent que `traffic`, `bike_path`,
`blocked` et `unknown`. Les travaux qui ne touchent que le stationnement ou un
trottoir restent en base mais sont masqués. Les sources sans information
d'impact gardent `unknown` : on ne cache jamais un travail qu'on ne sait pas
classer.

La couche des travaux n'est affichée qu'à partir du zoom 11. Un clic sur une
zone ou un tronçon ouvre le panneau avec l'impact, la période, la rue et la
municipalité source. Les travaux de stationnement ou de trottoir seulement
n'apparaissent pas dans ce panneau.

En cas d'échec d'import, une note est publiée sur le Fédivers (au plus une
fois par six heures pour la même liste de sources) et reste consultable à
`/ap/import-error/{id}`.

## Déneigement et neige

La couche « Déneigement » affiche l'état des opérations rue par rue à Montréal
et à Québec. Elle est importée au démarrage puis **toutes les heures, à la
minute 15**. Chaque import ne remplace que ses propres lignes
(`city = 'montreal'` ou `city = 'quebec'`) : un échec d'un côté ne vide pas
l'autre. En cas d'échec ou de réponse incomplète, l'import précédent de la
ville concernée est conservé.

- **Montréal** : les tronçons de rue viennent d'Info Neige. Les codes bruts sont
  traduits par la vue `snow_removal_status` (terminé, planifié, en cours, non
  planifié, sans information).
- **Québec** : deux couches sont importées, les opérations en cours (polygones)
  et les feux clignotants (points). Seuls les feux allumés (rouge) et
  programmés (orange) sont affichés. La rue OpenStreetMap la plus proche de
  chaque feu actif est également associée et affichée comme les rues d'Info
  Neige (rose soutenu pour un feu allumé, rose pâle pointillé pour un feu
  programmé).

Seuls les états « en cours » (rose soutenu) et « planifié » (rose pâle) sont
affichés par défaut, à partir du zoom 11. Un clic sur un tronçon, une zone ou
un feu ouvre un panneau avec l'emplacement, l'état et un lien vers la source.

À ne pas confondre avec l'indicateur **« Neige au sol »** de Vélo info, qui
décrit la présence de neige au sol pour une ville entière et sert à adapter le
calcul d'itinéraire l'hiver (voir « Neige et itinéraires »). Il est alimenté
automatiquement toutes les heures à partir de l'analyse de neige au sol
CaLDAS-NSRPS (grille 2,5 km) d'Environnement et Changement climatique Canada,
publiée par GeoMet : une ville est marquée enneigée à partir de 1 cm de neige
au point représentatif de son territoire.

<img src="/pub/docs/neige-carte.jpg" alt="Exemple de carte Vélo info avec Montréal marquée enneigée" style="width:100%;max-width:820px;">

## Fédivers (ActivityPub)

Vélo info est présent sur le Fédivers (Mastodon, GoToSocial, Pleroma, Akkoma,
etc.). Les commentaires publiés sur la carte sont aussi des messages
ActivityPub et les réponses envoyées depuis le Fédivers apparaissent sur la
carte.

- Compte principal : `@veloinfo@veloinfo.quebec`
- Compte d'alertes (travaux et erreurs d'import) : `@veloinfo-alertes@veloinfo.quebec`
- [Page d'explication et d'abonnement](/fediverse)
- [Infos et nouvelles sur le Fédivers](https://fedivers.veloinfo.quebec/users/nouveautes)
- Profil ActivityPub : [`/ap/actor`](/ap/actor)

Pour suivre Vélo info, recherchez `@veloinfo@veloinfo.quebec` dans votre
instance Fédivers puis cliquez sur « Suivre ». Pour répondre à un commentaire,
répondez directement à son message : la réponse sera enregistrée sur la carte.

Vous pouvez aussi relier votre propre compte Mastodon, GoToSocial, Pleroma ou
Akkoma depuis le menu de la carte (« Se connecter avec le Fédivers »), ou via
la [page de connexion](/fediverse). Vos nouveaux signalements seront alors
publiés automatiquement sur votre compte, avec la vignette de la carte et la
photo éventuelle. Vélo info ne reçoit jamais votre mot de passe : vous
autorisez l'application directement sur votre instance.

## Mises à jour

| Donnée | Fréquence | Détail |
| --- | --- | --- |
| OpenStreetMap | Chaque nuit à **minuit (heure de Montréal)** | L'application redémarre et réimporte les extraits Geofabrik : reconstruction des tables `all_way`, `transportation`, `edge`, etc. Les corrections OSM sont visibles après cet import. |
| Travaux routiers | Au démarrage, puis chaque nuit à **1 h (heure de Montréal)** | Les 17 sources sont rafraîchies et le cache des segments est rechargé. |
| Déneigement | Au démarrage, puis **toutes les heures à la minute 15** | Montréal et Québec sont rafraîchis séparément. |
| Neige au sol | Au démarrage, puis **toutes les heures à la minute 20** | Analyse ECCC CaLDAS-NSRPS (grille 2,5 km) via GeoMet WCS, utilisée pour les villes et les détails ponctuels ; les villes qui changent d'état voient le cache de routage vidé. |
| Signalements et commentaires | Immédiat | Un signalement actif modifie le coût des tronçons concernés dès que le cache est vidé ; un signalement désactivé n'a plus d'effet. |


