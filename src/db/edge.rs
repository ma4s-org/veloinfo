use std::{
    collections::{BTreeMap, HashMap},
    fmt::Debug,
    hash::Hash,
};

use crate::utils::cost::H;
use crate::{db::utils::Score, utils::cost::get_h_moyen};
use axum::extract::ws::WebSocket;
use futures::future::join_all;
use lazy_static::lazy_static;
use serde::{Deserialize, Serialize};
use sqlx::Postgres;
use std::sync::Arc as ARc;
use tokio::sync::Mutex;

lazy_static! {
    pub static ref HOST: String = std::env::var("HOST").unwrap();
    pub static ref USER: String = std::env::var("USER").unwrap();
    pub static ref PASSWORD: String = std::env::var("PASSWORD").unwrap();
}

#[derive(Debug, sqlx::FromRow, Serialize, Deserialize, Clone)]
pub struct Point {
    pub lng: f64,
    pub lat: f64,
    pub way_id: i64,
    pub node_id: i64,
    pub length: f64,
    pub ferry: bool,
    pub name: Option<String>,
}

impl std::fmt::Display for Point {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "[{},{}]", self.lng, self.lat)
    }
}

/// Point exact sur la route la plus proche d'une coordonnée.
///
/// `node_id` est l'extrémité du tronçon à utiliser comme nœud de départ (ou
/// d'arrivée) au calcul d'itinéraire, tandis que `lng`/`lat` donnent le point
/// projeté à afficher sur la route. `edge_id` et `along` permettent de
/// reconnaître deux points situés sur le même tronçon.
#[derive(Debug, Clone)]
pub struct RoadPoint {
    pub node_id: i64,
    pub lng: f64,
    pub lat: f64,
    pub edge_id: i64,
    /// Position du point sur le tronçon, de 0 (source) à 1 (target).
    pub along: f64,
    pub forward_allowed: bool,
    pub backward_allowed: bool,
}

/// Sens dans lequel le point projeté sera parcouru sur son tronçon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoutePointRole {
    /// Départ : on part du point projeté vers le nœud du graphe.
    Start,
    /// Arrivée : on arrive au point projeté depuis le nœud du graphe.
    End,
}

/// Ligne brute renvoyée par la requête de projection.
#[derive(Debug, sqlx::FromRow)]
struct RoadPointRow {
    source: i64,
    target: i64,
    edge_id: i64,
    along: f64,
    source_distance: f64,
    target_distance: f64,
    lng: f64,
    lat: f64,
    oneway: Option<String>,
    oneway_bicycle: Option<String>,
    cycleway_left_oneway: Option<String>,
    cycleway_right_oneway: Option<String>,
}

/// Filtre SQL des tronçons utilisables pour le calcul d'itinéraire.
///
/// Doit être appliqué à la vue matérialisée `edge` aliasée `e`.
const ROUTABLE_EDGE_FILTER: &str = r#"
        AND e.tags->>'highway' is not null
        AND (e.tags->>'highway' != 'footway' or
                (e.tags->>'highway' = 'footway' AND e.tags->>'bicycle' IN ('yes', 'designated', 'dismount')))
        AND (e.tags->>'highway' != 'track')
        AND (e.tags->>'highway' != 'path')
        AND (e.tags->>'highway' != 'steps')
        AND (e.tags->>'highway' != 'pedestrian' or
                (e.tags->>'highway' = 'pedestrian' AND (
                    e.tags->>'bicycle' IN ('yes', 'designated', 'dismount')
                    OR (e.tags->>'bicycle' IS DISTINCT FROM 'no' AND (
                        e.tags->>'cycleway' IN ('track', 'lane', 'shared_lane', 'share_busway', 'opposite_lane')
                        OR e.tags->>'cycleway:left' IN ('track', 'lane', 'shared_lane', 'share_busway', 'opposite_lane')
                        OR e.tags->>'cycleway:right' IN ('track', 'lane', 'shared_lane', 'share_busway', 'opposite_lane')
                        OR e.tags->>'cycleway:both' IN ('track', 'lane', 'shared_lane', 'share_busway', 'opposite_lane')
                    ))
                )))
        AND (e.tags->>'highway' != 'motorway')
        AND (e.tags->>'highway' != 'elevator')
        AND (e.tags->>'footway' IS NULL OR e.tags->>'footway' != 'sidewalk')
        AND (e.tags->>'indoor' IS NULL OR (e.tags->>'indoor' != 'yes' AND e.tags->>'indoor' != 'room'))
        AND (e.tags->>'access' IS NULL
            or e.tags->>'access' in ('customers')
            or (e.tags->>'access' = 'private' AND e.tags->>'bicycle' IN ('yes', 'designated')))
"#;

/// Extrait le nom depuis les tags OSM. Essaie `name`, puis `name:fr`, puis `ref`.
pub fn extract_name(tags: &HashMap<String, String>) -> Option<String> {
    tags.get("name")
        .or_else(|| tags.get("name:fr"))
        .or_else(|| tags.get("ref"))
        .cloned()
}

/// Interprète une valeur OSM `oneway` (`yes`/`no`).
fn parse_oneway(value: Option<&str>) -> Option<Oneway> {
    match value {
        Some("yes") => Some(Oneway::Yes),
        Some("no") => Some(Oneway::No),
        _ => None,
    }
}

/// Choisit l'extrémité d'un tronçon à utiliser comme nœud de calcul.
///
/// `forward_allowed` indique si le sens source -> target est autorisé et
/// `backward_allowed` le sens target -> source. Sur un sens unique, il faut
/// choisir l'extrémité d'où l'on peut parcourir le tronçon dans le bon sens ;
/// sinon on prend simplement l'extrémité la plus proche.
///
/// Renvoie `true` pour l'extrémité `source`.
fn choose_road_endpoint(
    role: RoutePointRole,
    forward_allowed: bool,
    backward_allowed: bool,
    source_distance: f64,
    target_distance: f64,
) -> bool {
    match (role, forward_allowed, backward_allowed) {
        // Tronçon à double sens : extrémité la plus proche.
        (_, true, true) | (_, false, false) => source_distance <= target_distance,
        // Sens unique source -> target.
        (RoutePointRole::End, true, false) => true,
        (RoutePointRole::Start, true, false) => false,
        // Sens unique target -> source.
        (RoutePointRole::End, false, true) => false,
        (RoutePointRole::Start, false, true) => true,
    }
}

impl RoadPoint {
    /// Point à insérer dans la géométrie de l'itinéraire affiché.
    pub fn to_point(&self) -> Point {
        Point {
            lng: self.lng,
            lat: self.lat,
            length: 0.0,
            way_id: 0,
            node_id: 0,
            ferry: false,
            name: None,
        }
    }
}

/// Itinéraire direct quand le départ et l'arrivée sont sur le même tronçon et
/// que le sens à parcourir est autorisé.
///
/// Dans ce cas, passer par les extrémités du tronçon ferait faire un détour
/// (voire un tour de bloc sur un sens unique) alors que le trajet optimal est
/// simplement le portion de tronçon entre les deux points projetés.
pub fn direct_route_points(start: &RoadPoint, end: &RoadPoint) -> Option<Vec<Point>> {
    if start.edge_id != end.edge_id {
        return None;
    }
    let forward = start.along <= end.along;
    let allowed = if forward {
        start.forward_allowed
    } else {
        start.backward_allowed
    };
    if !allowed {
        return None;
    }
    Some(vec![start.to_point(), end.to_point()])
}

#[derive(Debug, sqlx::FromRow, Clone)]
pub struct Edge {
    pub id: i64,
    pub source: i64,
    pub target: i64,
    pub lon1: f64,
    pub lat1: f64,
    pub lon2: f64,
    pub lat2: f64,
    pub reported: bool,
    pub way_id: i64,
    pub length: f64,
    pub tags: sqlx::types::Json<HashMap<String, String>>,
    pub road_work: bool,
    pub in_bicycle_route: bool,
    pub snow: bool,
    pub elevation_start: Option<i16>,
    pub elevation_end: Option<i16>,
}

impl Eq for Edge {}
impl Hash for Edge {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
    }
}

impl PartialEq for Edge {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[derive(Debug, Clone)]
pub struct EdgePoint {
    pub id: i64,
    pub lon1: f64,
    pub lat1: f64,
    pub lon2: f64,
    pub lat2: f64,
    pub length: f64,
    pub way_id: i64,
    pub source: i64,
    pub target: i64,
    pub in_bicycle_route: bool,
    pub route: Option<Route>,
    pub road_work: bool,
    pub snow: bool,
    pub winter_service_no: bool,
    pub abandoned: bool,
    pub reported: bool,
    pub direction: SourceOrTarget,
    pub cycleway: Option<Cycleway>,
    pub cycleway_left: Option<Cycleway>,
    pub cycleway_right: Option<Cycleway>,
    pub cycleway_both: Option<Cycleway>,
    pub lcn: bool,
    pub highway: Option<Highway>,
    pub bicycle: Option<Bicycle>,
    pub surface: Option<Surface>,
    pub smoothness: Option<Smoothness>,
    pub access: Option<Access>,
    pub cyclestreet: bool,
    pub footway: Option<Footway>,
    /// Vrai si le way porte `footway=crossing` et `crossing=unmarked`.
    pub footway_crossing_unmarked: bool,
    pub tunnel: Option<Tunnel>,
    pub bridge: Option<bool>,
    pub oneway: Option<Oneway>,
    pub oneway_bicycle: Option<Oneway>,
    pub cycleway_left_oneway: Option<Oneway>,
    pub cycleway_right_oneway: Option<Oneway>,
    pub informal: bool,
    pub routing_bicycle_use_sidepath: bool,
    pub elevation_start: Option<i16>,
    pub elevation_end: Option<i16>,
    pub name: Option<String>,
}

impl Default for EdgePoint {
    fn default() -> Self {
        EdgePoint {
            id: 0,
            lon1: 0.0,
            lat1: 0.0,
            lon2: 0.0,
            lat2: 0.0,
            length: 0.0,
            way_id: 0,
            source: 0,
            target: 0,
            in_bicycle_route: false,
            road_work: false,
            snow: false,
            winter_service_no: false,
            abandoned: false,
            reported: false,
            direction: SourceOrTarget::Target,
            cycleway: None,
            cycleway_left: None,
            cycleway_right: None,
            cycleway_both: None,
            lcn: false,
            highway: None,
            route: None,
            bicycle: None,
            surface: None,
            smoothness: None,
            access: None,
            cyclestreet: false,
            footway: None,
            footway_crossing_unmarked: false,
            tunnel: None,
            bridge: None,
            oneway: None,
            oneway_bicycle: None,
            cycleway_left_oneway: None,
            cycleway_right_oneway: None,
            informal: false,
            routing_bicycle_use_sidepath: false,
            elevation_start: None,
            elevation_end: None,
            name: None,
        }
    }
}

impl Eq for EdgePoint {}

impl Hash for EdgePoint {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.id.hash(state);
        self.direction.hash(state);
    }
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Oneway {
    Yes,
    No,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum Cycleway {
    Track,
    Lane,
    Crossing,
    SharedLane,
    ShareBusway,
    Snow,
}

#[derive(Debug, Clone, Copy, Eq, PartialEq, Hash)]
pub enum Route {
    Ferry,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Highway {
    Cycleway,
    Unclassified,
    Footway,
    Residential,
    Service,
    Tertiary,
    Secondary,
    SecondaryLink,
    Primary,
    Trunk,
    Path,
    Steps,
    Pedestrian,
    Motorway,
    Proposed,
    Construction,
    LivingStreet,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Bicycle {
    Yes,
    No,
    Designated,
    Dismount,
    Discouraged,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Surface {
    Sett,
    Cobblestone,
    UnhewnCobblestone,
    Gravel,
    FineGravel,
    Chipseal,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Smoothness {
    Bad,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Access {
    Private,
    No,
    Customers,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Footway {
    Crossing,
    Sidewalk,
}

#[derive(Debug, Clone, Eq, PartialEq, Hash)]
pub enum Tunnel {
    Yes,
}

#[derive(Debug, Clone, Eq, Hash)]
pub enum SourceOrTarget {
    Source,
    Target,
}

impl PartialEq for SourceOrTarget {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (SourceOrTarget::Source, SourceOrTarget::Source) => true,
            (SourceOrTarget::Target, SourceOrTarget::Target) => true,
            _ => false,
        }
    }
}

impl PartialEq for EdgePoint {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.direction == other.direction
    }
}

impl From<(ARc<Edge>, SourceOrTarget)> for EdgePoint {
    fn from((edge, direction): (ARc<Edge>, SourceOrTarget)) -> Self {
        let tags = &edge.tags.0;

        let get = |k: &str| -> Option<&String> { tags.get(k) };

        let parse_cycleway = |v: Option<&String>| -> Option<Cycleway> {
            match v {
                Some(s) => match s.as_str() {
                    "track" => Some(Cycleway::Track),
                    "lane" => Some(Cycleway::Lane),
                    "crossing" => Some(Cycleway::Crossing),
                    "shared_lane" => Some(Cycleway::SharedLane),
                    "share_busway" => Some(Cycleway::ShareBusway),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_highway = |v: Option<&String>| -> Option<Highway> {
            match v {
                Some(s) => match s.as_str() {
                    "cycleway" => Some(Highway::Cycleway),
                    "unclassified" => Some(Highway::Unclassified),
                    "footway" => Some(Highway::Footway),
                    "residential" => Some(Highway::Residential),
                    "service" => Some(Highway::Service),
                    "tertiary" => Some(Highway::Tertiary),
                    "secondary" => Some(Highway::Secondary),
                    "secondary_link" => Some(Highway::SecondaryLink),
                    "primary" => Some(Highway::Primary),
                    "trunk" => Some(Highway::Trunk),
                    "path" => Some(Highway::Path),
                    "steps" => Some(Highway::Steps),
                    "pedestrian" => Some(Highway::Pedestrian),
                    "motorway" => Some(Highway::Motorway),
                    "proposed" => Some(Highway::Proposed),
                    "construction" => Some(Highway::Construction),
                    "living_street" => Some(Highway::LivingStreet),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_route = |v: Option<&String>| -> Option<Route> {
            match v {
                Some(s) => match s.as_str() {
                    "ferry" => Some(Route::Ferry),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_bicycle = |v: Option<&String>| -> Option<Bicycle> {
            match v {
                Some(s) => match s.as_str() {
                    "yes" => Some(Bicycle::Yes),
                    "no" => Some(Bicycle::No),
                    "designated" => Some(Bicycle::Designated),
                    "dismount" => Some(Bicycle::Dismount),
                    "discouraged" => Some(Bicycle::Discouraged),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_surface = |v: Option<&String>| -> Option<Surface> {
            match v {
                Some(s) => match s.as_str() {
                    "sett" => Some(Surface::Sett),
                    "cobblestone" => Some(Surface::Cobblestone),
                    "unhewn_cobblestone" => Some(Surface::UnhewnCobblestone),
                    "gravel" => Some(Surface::Gravel),
                    "fine_gravel" => Some(Surface::FineGravel),
                    "chipseal" => Some(Surface::Chipseal),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_smoothness = |v: Option<&String>| -> Option<Smoothness> {
            match v {
                Some(s) => match s.as_str() {
                    "bad" => Some(Smoothness::Bad),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_access = |v: Option<&String>| -> Option<Access> {
            match v {
                Some(s) => match s.as_str() {
                    "private" => Some(Access::Private),
                    "no" => Some(Access::No),
                    "customers" => Some(Access::Customers),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_footway = |v: Option<&String>| -> Option<Footway> {
            match v {
                Some(s) => match s.as_str() {
                    // Un passage piéton non marqué (`crossing=unmarked`) ne doit
                    // pas être compté comme un vrai crossing.
                    "crossing" => {
                        if get("crossing").map(|c| c.as_str()) == Some("unmarked") {
                            None
                        } else {
                            Some(Footway::Crossing)
                        }
                    }
                    "sidewalk" => Some(Footway::Sidewalk),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_tunnel = |v: Option<&String>| -> Option<Tunnel> {
            match v {
                Some(s) => match s.as_str() {
                    "yes" => Some(Tunnel::Yes),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_bridge = |v: Option<&String>| -> Option<bool> {
            match v {
                Some(s) => match s.as_str() {
                    "yes" => Some(true),
                    _ => None,
                },
                None => None,
            }
        };

        let parse_lcn = |v: Option<&String>| -> bool {
            match v {
                Some(s) => match s.as_str() {
                    "yes" => true,
                    _ => false,
                },
                None => false,
            }
        };

        let normalize = |s: &str| -> String {
            s.replace(' ', "")
                .replace('(', "")
                .replace(')', "")
                .to_lowercase()
        };

        let cycleway_conditional_no_snow = match get("cycleway:conditional") {
            Some(s) => {
                let cleaned = normalize(s);
                cleaned.contains("no") && cleaned.contains("@snow")
            }
            None => false,
        };

        let cycleway_left_conditional_no_snow = match get("cycleway:left:conditional") {
            Some(s) => {
                let cleaned = normalize(s);
                cleaned.contains("no") && cleaned.contains("@snow")
            }
            None => false,
        };

        let cycleway_right_conditional_no_snow = match get("cycleway:right:conditional") {
            Some(s) => {
                let cleaned = normalize(s);
                cleaned.contains("no") && cleaned.contains("@snow")
            }
            None => false,
        };

        let ep = EdgePoint {
            id: edge.id,
            lon1: edge.lon1,
            lat1: edge.lat1,
            lon2: edge.lon2,
            lat2: edge.lat2,
            length: edge.length,
            way_id: edge.way_id,
            source: edge.source,
            target: edge.target,
            in_bicycle_route: edge.in_bicycle_route,
            road_work: edge.road_work,
            snow: edge.snow,
            reported: edge.reported,
            direction,
            cycleway: if edge.snow && cycleway_conditional_no_snow {
                Some(Cycleway::Snow)
            } else {
                parse_cycleway(get("cycleway"))
            },
            cycleway_left: if edge.snow && cycleway_left_conditional_no_snow {
                Some(Cycleway::Snow)
            } else {
                parse_cycleway(get("cycleway:left"))
            },
            cycleway_right: if edge.snow && cycleway_right_conditional_no_snow {
                Some(Cycleway::Snow)
            } else {
                parse_cycleway(get("cycleway:right"))
            },
            cycleway_both: parse_cycleway(get("cycleway:both")),
            highway: parse_highway(get("highway")),
            route: parse_route(get("route")),
            bicycle: parse_bicycle(get("bicycle")),
            surface: parse_surface(get("surface")).or_else(|| parse_surface(get("suface"))),
            smoothness: parse_smoothness(get("smoothness")),
            access: parse_access(get("access")),
            cyclestreet: get("cyclestreet") == Some(&"yes".to_string()),
            footway: parse_footway(get("footway")),
            footway_crossing_unmarked: get("footway").map(|f| f.as_str() == "crossing").unwrap_or(false)
                && get("crossing").map(|c| c.as_str() == "unmarked").unwrap_or(false),
            tunnel: parse_tunnel(get("tunnel")),
            bridge: parse_bridge(get("bridge")),
            lcn: parse_lcn(get("lcn")),
            oneway: parse_oneway(get("oneway").map(|value| value.as_str())),
            oneway_bicycle: parse_oneway(get("oneway:bicycle").map(|value| value.as_str())),
            cycleway_left_oneway: parse_oneway(
                get("cycleway:left:oneway").map(|value| value.as_str()),
            ),
            cycleway_right_oneway: parse_oneway(
                get("cycleway:right:oneway").map(|value| value.as_str()),
            ),
            informal: get("informal") == Some(&"yes".to_string()),
            routing_bicycle_use_sidepath: get("routing:bicycle")
                == Some(&"use_sidepath".to_string()),
            winter_service_no: get("winter_service") == Some(&"no".to_string()),
            abandoned: get("abandoned") == Some(&"yes".to_string()),
            elevation_start: edge.elevation_start,
            elevation_end: edge.elevation_end,
            name: extract_name(&edge.tags.0),
        };

        ep
    }
}

impl EdgePoint {
    pub fn reverse(&self) -> Self {
        let new_direction = match self.direction {
            SourceOrTarget::Source => SourceOrTarget::Target,
            SourceOrTarget::Target => SourceOrTarget::Source,
        };
        let mut e = self.clone();
        e.direction = new_direction;
        e
    }

    pub fn get_node_id(&self) -> i64 {
        match self.direction {
            SourceOrTarget::Source => self.source,
            SourceOrTarget::Target => self.target,
        }
    }

    pub async fn get_neighbors(&self, conn: &sqlx::Pool<Postgres>) -> ARc<Vec<ARc<EdgePoint>>> {
        let node_id = self.get_node_id();
        if let Some(neighbors) = NEIGHBORS_CACHE.lock().await.get(node_id).await {
            return neighbors;
        }

        let query = r#"SELECT
            e.id,
            e.source,
            e.target,
            ST_X(ST_Transform(ST_SetSRID(ST_MakePoint(e.x1, e.y1), 3857), 4326)) as lon1,
            ST_Y(ST_Transform(ST_SetSRID(ST_MakePoint(e.x1, e.y1), 3857), 4326)) as lat1,
            ST_X(ST_Transform(ST_SetSRID(ST_MakePoint(e.x2, e.y2), 3857), 4326)) as lon2,
            ST_Y(ST_Transform(ST_SetSRID(ST_MakePoint(e.x2, e.y2), 3857), 4326)) as lat2,
            e.tags,
            e.way_id,
            e.in_bicycle_route,
            e.tags->>'name' as name,
            st_length(ST_Transform(e.geom, 4326)::geography) as length,
            rw.geom is not null as road_work,
            r.geom is not null as reported,
            case when csnow.city_name is not null then true else false end as snow,
            e.elevation_start,
            e.elevation_end
        FROM edge e
            left join road_work rw on (
                (GeometryType(rw.geom) = 'POINT' AND ST_DWithin(e.geom, rw.geom, 20))
                OR (GeometryType(rw.geom) <> 'POINT' AND ST_Intersects(e.geom, rw.geom))
            )
            AND rw.impact IN ('traffic', 'bike_path', 'blocked', 'unknown')
            left join report r on ST_Intersects(e.geom, r.geom) and r.enabled = true
            left join city_snow csnow on csnow.city_name = e.city_name
        WHERE (e.source = $1 or e.target = $1)
        "#;

        match sqlx::query_as(&query).bind(node_id).fetch_all(conn).await {
            Ok(results) => {
                let result: Vec<ARc<EdgePoint>> = results
                    .into_iter()
                    .map(|edge: Edge| {
                        let direction = if edge.source == node_id {
                            SourceOrTarget::Target
                        } else {
                            SourceOrTarget::Source
                        };
                        ARc::new((ARc::new(edge), direction).into())
                    })
                    .collect();

                // Le cache fonctionne normalement pour tous les cas.
                // La pénalité pour les traversiers est appliquée dans get_cost(),
                // pas dans le filtrage SQL.
                let mut cache = NEIGHBORS_CACHE.lock().await;
                cache.insert(node_id, ARc::new(result.clone())).await;

                ARc::new(result)
            }
            Err(e) => {
                eprintln!("Error while getting neighbors: {}", e);
                return ARc::new(vec![]);
            }
        }
    }
}

use std::collections::VecDeque;

struct EdgePointCache {
    cache: HashMap<i64, ARc<Vec<ARc<EdgePoint>>>>,
    order: VecDeque<i64>,
}

impl EdgePointCache {
    pub fn new() -> Self {
        EdgePointCache {
            cache: HashMap::new(),
            order: VecDeque::new(),
        }
    }

    pub async fn get(&self, node_id: i64) -> Option<ARc<Vec<ARc<EdgePoint>>>> {
        self.cache.get(&node_id).cloned()
    }

    pub async fn insert(
        &mut self,
        node_id: i64,
        neighbors: ARc<Vec<ARc<EdgePoint>>>,
    ) -> ARc<Vec<ARc<EdgePoint>>> {
        if self.cache.len() > 5_000_000 {
            // Limiter la taille du cache pour éviter une consommation excessive de mémoire (FIFO)
            if let Some(oldest_id) = self.order.pop_front() {
                self.cache.remove(&oldest_id);
            }
        }
        if !self.cache.contains_key(&node_id) {
            self.order.push_back(node_id);
        }
        self.cache.insert(node_id, neighbors.clone());
        neighbors
    }

    pub async fn clear(&mut self) {
        self.cache.clear();
        self.order.clear();
    }

    pub async fn remove(&mut self, node_id: i64) {
        self.cache.remove(&node_id);
        // On ne retire pas de 'order' car c'est coûteux (O(n)),
        // le mécanisme de nettoyage s'en chargera ou il sera ignoré lors du remove.
    }
}

lazy_static! {
    static ref NEIGHBORS_CACHE: Mutex<EdgePointCache> = Mutex::new(EdgePointCache::new());
}

impl Edge {
    pub async fn a_star_bidirectional(
        start_node_id: i64,
        end_node_id: i64,
        h: Box<dyn H>,
        conn: &sqlx::Pool<Postgres>,
        mut socket: Option<&mut WebSocket>,
        allow_ferry: bool,
    ) -> Vec<Point> {
        let start_node = Edge::get(start_node_id, conn).await.unwrap();
        let end_node = Edge::get(end_node_id, conn).await.unwrap();

        // --- Structures pour la recherche AVANT (start -> end) ---
        let mut open_set_fwd = BTreeMap::new();
        let mut came_from_fwd: HashMap<ARc<EdgePoint>, ARc<EdgePoint>> = HashMap::new();
        let mut g_score_fwd: HashMap<ARc<EdgePoint>, f64> = HashMap::new();
        g_score_fwd.insert(start_node.clone(), 0.0);
        open_set_fwd.insert(Score(h.h(&start_node, &end_node)), start_node.clone());

        // --- Structures pour la recherche ARRIÈRE (end -> start) ---
        let mut open_set_bwd = BTreeMap::new();
        let mut came_from_bwd: HashMap<ARc<EdgePoint>, ARc<EdgePoint>> = HashMap::new();
        let mut g_score_bwd: HashMap<ARc<EdgePoint>, f64> = HashMap::new();
        g_score_bwd.insert(end_node.clone(), 0.0);
        open_set_bwd.insert(Score(h.h(&end_node, &start_node)), end_node.clone());

        // --- Variables pour la rencontre ---
        let mut meeting_point: Option<ARc<EdgePoint>> = None;
        let mut best_path_score = f64::INFINITY;

        let mut number_of_nodes = 0;

        while !open_set_fwd.is_empty() && !open_set_bwd.is_empty() {
            // Condition d'arrêt optimisée
            if let (Some((f_score_fwd, _)), Some((f_score_bwd, _))) = (
                open_set_fwd.first_key_value(),
                open_set_bwd.first_key_value(),
            ) {
                if f_score_fwd.0 + f_score_bwd.0 >= best_path_score {
                    break; // On a trouvé le chemin optimal
                }
            }

            number_of_nodes += 1;
            if number_of_nodes > h.get_max_point() {
                // Augmenté la limite pour être sûr
                break;
            }

            // --- Étape de la recherche AVANT ---
            if let Some((_, current_fwd)) = open_set_fwd.pop_first() {
                if let Some(ref mut s) = socket {
                    if number_of_nodes % 10 == 0 {
                        s.send(axum::extract::ws::Message::Text(
                            format!(
                                "[[{},{}],[{},{}]]",
                                current_fwd.lon1,
                                current_fwd.lat1,
                                current_fwd.lon2,
                                current_fwd.lat2
                            )
                            .into(),
                        ))
                        .await
                        .ok();
                    }
                }

                if g_score_bwd.contains_key(&current_fwd) {
                    let current_score = g_score_fwd[&current_fwd] + g_score_bwd[&current_fwd];
                    if current_score < best_path_score {
                        best_path_score = current_score;
                        meeting_point = Some(current_fwd.clone());
                    }
                }

                for neighbor in current_fwd.get_neighbors(conn).await.iter() {
                    let tentative_g_score = g_score_fwd[&current_fwd]
                        + neighbor.length * h.get_cost(&neighbor, allow_ferry);
                    if tentative_g_score < *g_score_fwd.get(neighbor).unwrap_or(&f64::INFINITY) {
                        came_from_fwd.insert(neighbor.clone(), current_fwd.clone());
                        g_score_fwd.insert(neighbor.clone(), tentative_g_score);
                        let f_score = tentative_g_score + h.h(&neighbor, &end_node);
                        open_set_fwd.insert(Score(f_score), neighbor.clone());
                    }
                }
            }

            // --- Étape de la recherche ARRIÈRE ---
            if let Some((_, current_bwd)) = open_set_bwd.pop_first() {
                if let Some(ref mut s) = socket {
                    if number_of_nodes % 10 == 0 {
                        s.send(axum::extract::ws::Message::Text(
                            format!(
                                "[[{},{}],[{},{}]]",
                                current_bwd.lon1,
                                current_bwd.lat1,
                                current_bwd.lon2,
                                current_bwd.lat2
                            )
                            .into(),
                        ))
                        .await
                        .ok();
                    }
                }

                if g_score_fwd.contains_key(&current_bwd) {
                    let current_score = g_score_fwd[&current_bwd] + g_score_bwd[&current_bwd];
                    if current_score < best_path_score {
                        best_path_score = current_score;
                        meeting_point = Some(current_bwd.clone());
                    }
                }

                for neighbor in current_bwd.get_neighbors(conn).await.iter() {
                    let tentative_g_score = g_score_bwd[&current_bwd]
                        + neighbor.length * h.get_cost(&neighbor.reverse(), allow_ferry);
                    if tentative_g_score < *g_score_bwd.get(neighbor).unwrap_or(&f64::INFINITY) {
                        came_from_bwd.insert(neighbor.clone(), current_bwd.clone());
                        g_score_bwd.insert(neighbor.clone(), tentative_g_score);
                        let f_score = tentative_g_score + h.h(&neighbor, &start_node);
                        open_set_bwd.insert(Score(f_score), neighbor.clone());
                    }
                }
            }
        }

        if let Some(meeting_node) = meeting_point {
            // --- Reconstruction du chemin AVANT (start -> meeting_node) ---
            let mut path_fwd = vec![];
            let mut current_fwd = meeting_node.clone();
            while let Some(prev) = came_from_fwd.get(&current_fwd) {
                path_fwd.push(current_fwd.clone());
                current_fwd = prev.clone();
            }
            path_fwd.push(start_node);
            path_fwd.reverse();

            // --- Reconstruction du chemin ARRIÈRE (meeting_node -> end) ---
            let mut path_bwd = vec![];
            let mut current_bwd = meeting_node.clone();
            // On suit les "prédécesseurs" de la recherche arrière, qui sont en fait les "successeurs" sur le chemin final.
            while let Some(next_node) = came_from_bwd.get(&current_bwd) {
                // La recherche arrière stocke le chemin de end -> meeting.
                // Pour obtenir le chemin meeting -> end, nous devons l'inverser.
                // came_from_bwd[current] = predecessor_in_backward_search
                // Pour le chemin final, le segment est (predecessor, current)
                path_bwd.push(current_bwd.clone());
                current_bwd = next_node.clone();
                if current_bwd == end_node {
                    path_bwd.push(current_bwd.clone());
                    break;
                }
            }
            // Le chemin a été collecté dans l'ordre meeting -> end, donc pas besoin de reverse.

            // =====================================================================
            // DÉTECTION ET CORRECTION DU BACKTRACKING
            // =====================================================================
            // Problème: Lors de la jonction des deux recherches bidirectionnelles
            // (forward + backward), path_bwd peut retourner vers un node déjà
            // visité par path_fwd, créant un détour.
            //
            // Pattern typique au meeting point:
            //   PATH FWD: [..., X, meeting_node]
            //   PATH BWD: [meeting_node, X, ...]  ← retourne vers X !
            //   Combiné:  [..., X, meeting_node, X, ...]  ← backtrack!
            //
            // Exemple réel (Lavigueur/Sutherland):
            //   FWD: [..., 165090629, 2305853021]  (Lavigueur)
            //   BWD: [2305853021, 165090629, ...]  (Sutherland - retourne à 165090629!)
            //   Résultat: le chemin fait un aller-retour sur Lavigueur avant de
            //   prendre Sutherland.
            //
            // Solution: Détecter le premier node qui apparaît 2 fois et couper le
            // segment entre les 2 occurrences. On garde la 2ème occurrence car c'est
            // celle qui mène vers la destination.
            //
            // Optimisation: Le backtracking arrive presque toujours près du meeting
            // point. On scanne seulement ±5 edges autour pour éviter de parcourir
            // des dizaines de milliers d'edges (Québec-Montréal).
            // =====================================================================

            let meeting_idx = path_fwd.len() - 1; // Index du meeting_node (AVANT le move!)

            // Combiner les deux chemins: path_fwd + path_bwd[1..] (skip meeting_node dupliqué)
            let mut path = path_fwd;
            path.extend(path_bwd.into_iter().skip(1));

            // Zone de scan: ±5 edges autour du meeting point
            let scan_start = meeting_idx.saturating_sub(5);
            let scan_end = (meeting_idx + 6).min(path.len());

            // Détecter le premier node dupliqué dans la zone de scan
            let mut first_occurrence: std::collections::HashMap<i64, usize> =
                std::collections::HashMap::new();
            let mut backtrack_found = None;
            for (i, edge) in path[scan_start..scan_end].iter().enumerate() {
                let i = i + scan_start; // Index dans le path complet
                let node_id = edge.get_node_id();
                if let Some(&first_idx) = first_occurrence.get(&node_id) {
                    // Backtrack détecté: node_id apparaît aux indices first_idx et i
                    backtrack_found = Some((first_idx, i));
                    break;
                }
                first_occurrence.insert(node_id, i);
            }

            let path = if let Some((start, end)) = backtrack_found {
                // Couper le backtrack: garder [0..start] et [end..]
                let mut new_path = path[0..start].to_vec();
                new_path.extend_from_slice(&path[end..]);
                new_path
            } else {
                path
            };

            let promises = path
                .iter()
                .map(|edge| async {
                    match edge.direction {
                        SourceOrTarget::Source => Point {
                            lng: edge.lon1,
                            lat: edge.lat1,
                            way_id: edge.way_id,
                            node_id: edge.source,
                            length: edge.length,
                            ferry: match edge.route {
                                Some(Route::Ferry) => true,
                                _ => false,
                            },
                            name: edge.name.clone(),
                        },
                        SourceOrTarget::Target => Point {
                            lng: edge.lon2,
                            lat: edge.lat2,
                            way_id: edge.way_id,
                            node_id: edge.target,
                            length: edge.length,
                            ferry: match edge.route {
                                Some(Route::Ferry) => true,
                                _ => false,
                            },
                            name: edge.name.clone(),
                        },
                    }
                })
                .collect::<Vec<_>>();
            return join_all(promises).await;
        }

        vec![]
    }

    /// Trouve le point exact sur la route la plus proche.
    ///
    /// Choisir le nœud du graphe le plus proche peut donner un point situé à
    /// l'autre extrémité d'un tronçon ou dans une ruelle voisine alors qu'une
    /// rue passe juste à côté. Ici on projette le point sur la géométrie des
    /// tronçons et on renvoie :
    /// - le point projeté (`lng`/`lat`), à utiliser comme départ ou arrivée de
    ///   l'itinéraire affiché ;
    /// - l'extrémité du tronçon (`node_id`) à utiliser comme nœud de départ ou
    ///   d'arrivée du calcul. Sur un sens unique, c'est l'extrémité qui permet
    ///   de parcourir le tronçon dans le bon sens, pas forcément la plus proche.
    pub async fn find_closest_road_point(
        lng: &f64,
        lat: &f64,
        role: RoutePointRole,
        conn: &sqlx::Pool<Postgres>,
    ) -> Result<RoadPoint, sqlx::Error> {
        let query = format!(
            r#"
            SELECT
                e.source,
                e.target,
                e.id as edge_id,
                ST_LineLocatePoint(
                    e.geom,
                    ST_ClosestPoint(
                        e.geom,
                        ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857)
                    )
                ) as along,
                ST_Distance(
                    ST_SetSRID(ST_MakePoint(e.x1, e.y1), 3857),
                    ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857)
                ) as source_distance,
                ST_Distance(
                    ST_SetSRID(ST_MakePoint(e.x2, e.y2), 3857),
                    ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857)
                ) as target_distance,
                ST_X(ST_Transform(ST_ClosestPoint(
                    e.geom,
                    ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857)
                ), 4326)) as lng,
                ST_Y(ST_Transform(ST_ClosestPoint(
                    e.geom,
                    ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857)
                ), 4326)) as lat,
                e.tags->>'oneway' as oneway,
                e.tags->>'oneway:bicycle' as oneway_bicycle,
                e.tags->>'cycleway:left:oneway' as cycleway_left_oneway,
                e.tags->>'cycleway:right:oneway' as cycleway_right_oneway
            FROM edge e
            WHERE ST_DWithin(
                e.geom,
                ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857),
                2000
            )
                {filter}
            ORDER BY e.geom <-> ST_Transform(ST_SetSRID(ST_MakePoint($1, $2), 4326), 3857)
            LIMIT 1"#,
            filter = ROUTABLE_EDGE_FILTER,
        );
        let row: RoadPointRow = sqlx::query_as(&query)
            .bind(lng)
            .bind(lat)
            .fetch_one(conn)
            .await?;

        // Même règle que get_cost() : le sens target -> source est interdit
        // quand oneway=yes, sauf si un tag vélo autorise explicitement le
        // contre-sens.
        let oneway = parse_oneway(row.oneway.as_deref());
        let oneway_bicycle = parse_oneway(row.oneway_bicycle.as_deref());
        let cycleway_left_oneway = parse_oneway(row.cycleway_left_oneway.as_deref());
        let cycleway_right_oneway = parse_oneway(row.cycleway_right_oneway.as_deref());
        let backward_allowed = !(oneway == Some(Oneway::Yes)
            && oneway_bicycle != Some(Oneway::No)
            && cycleway_left_oneway != Some(Oneway::No)
            && cycleway_right_oneway != Some(Oneway::No));
        let forward_allowed = true;

        // Le point projeté est parcouru :
        // - au départ, du point projeté vers le nœud (target = sens normal,
        //   source = sens inverse) ;
        // - à l'arrivée, du nœud vers le point projeté (source = sens normal,
        //   target = sens inverse).
        let use_source = choose_road_endpoint(
            role,
            forward_allowed,
            backward_allowed,
            row.source_distance,
            row.target_distance,
        );

        Ok(RoadPoint {
            node_id: if use_source { row.source } else { row.target },
            lng: row.lng,
            lat: row.lat,
            edge_id: row.edge_id,
            along: row.along,
            forward_allowed,
            backward_allowed,
        })
    }

    pub async fn get(
        node_id: i64,
        conn: &sqlx::Pool<Postgres>,
    ) -> Result<ARc<EdgePoint>, sqlx::Error> {
        let edge: Result<Edge, _> = sqlx::query_as(
            r#"SELECT
                e.id,
                e.source,
                e.target,
                ST_X(ST_Transform(ST_SetSRID(ST_MakePoint(e.x1, e.y1), 3857), 4326)) as lon1,
                ST_Y(ST_Transform(ST_SetSRID(ST_MakePoint(e.x1, e.y1), 3857), 4326)) as lat1,
                ST_X(ST_Transform(ST_SetSRID(ST_MakePoint(e.x2, e.y2), 3857), 4326)) as lon2,
                ST_Y(ST_Transform(ST_SetSRID(ST_MakePoint(e.x2, e.y2), 3857), 4326)) as lat2,
                e.tags,
                e.way_id,
                e.tags->>'name' as name, 
                st_length(e.geom) as length,
                rw.geom is not null as road_work,
                in_bicycle_route,
                r.geom is not null as reported,
                case when csnow.city_name is not null then true else false end as snow,
                e.elevation_start,
                e.elevation_end
            FROM edge e
                left join road_work rw on (
                (GeometryType(rw.geom) = 'POINT' AND ST_DWithin(e.geom, rw.geom, 20))
                OR (GeometryType(rw.geom) <> 'POINT' AND ST_Intersects(e.geom, rw.geom))
            )
                AND rw.impact IN ('traffic', 'bike_path', 'blocked', 'unknown')
                left join report r on ST_Intersects(e.geom, r.geom) and r.enabled = true
                left join city_snow csnow on csnow.city_name = e.city_name
            WHERE e.source = $1 or e.target = $1"#,
        )
        .bind(node_id)
        .fetch_one(conn)
        .await;

        match edge {
            Ok(edge) => {
                let point = if edge.source == node_id {
                    SourceOrTarget::Source
                } else {
                    SourceOrTarget::Target
                };
                Ok(ARc::new((ARc::new(edge), point).into()))
            }
            Err(e) => Err(e),
        }
    }

    pub async fn get_edge_by_city(
        city_name: &str,
        conn: &sqlx::Pool<Postgres>,
    ) -> Result<Vec<Edge>, sqlx::Error> {
        let edges: Vec<Edge> = sqlx::query_as(
            r#"SELECT
                e.id,
                e.source,
                e.target,
                ST_X(ST_Transform(ST_SetSRID(ST_MakePoint(e.x1, e.y1), 3857), 4326)) as lon1,
                ST_Y(ST_Transform(ST_SetSRID(ST_MakePoint(e.x1, e.y1), 3857), 4326)) as lat1,
                ST_X(ST_Transform(ST_SetSRID(ST_MakePoint(e.x2, e.y2), 3857), 4326)) as lon2,
                ST_Y(ST_Transform(ST_SetSRID(ST_MakePoint(e.x2, e.y2), 3857), 4326)) as lat2,
                e.tags,
                e.way_id,
                e.tags->>'name' as name, 
                st_length(e.geom) as length,
                rw.geom is not null as road_work,
                in_bicycle_route,
                r.geom is not null as reported,
                case when csnow.city_name is not null then true else false end as snow,
                e.elevation_start,
                e.elevation_end
            FROM edge e
            left join road_work rw on (
                (GeometryType(rw.geom) = 'POINT' AND ST_DWithin(e.geom, rw.geom, 20))
                OR (GeometryType(rw.geom) <> 'POINT' AND ST_Intersects(e.geom, rw.geom))
            )
            AND rw.impact IN ('traffic', 'bike_path', 'blocked', 'unknown')
            left join report r on ST_Intersects(e.geom, r.geom) and r.enabled = true
            left join city_snow csnow on csnow.city_name = e.city_name
            WHERE e.city_name = $1"#,
        )
        .bind(city_name)
        .fetch_all(conn)
        .await?;

        Ok(edges)
    }

    #[allow(dead_code)]
    pub async fn change_scores(node_ids: Vec<i64>, conn: &sqlx::Pool<Postgres>) {
        let conn = conn.clone();
        tokio::spawn(async move {
            // 1. Delete les scores affectés par ces nodes
            sqlx::query(
                r#"
                DELETE FROM last_cycleway_score
                WHERE way_id = ANY(
                    SELECT c.way_id
                    FROM cycleway_way c
                    WHERE c.nodes && $1  -- array overlap: nodes contient au moins un des node_ids
                )
                "#,
            )
            .bind(&node_ids)
            .execute(&conn)
            .await
            .unwrap();

            // 2. Réinsère les scores à jour
            // Pour les segments personnalisés, on utilise ST_Intersects au lieu de way_ids
            sqlx::query(
                r#"
                INSERT INTO last_cycleway_score
                SELECT * FROM (
                    SELECT c.*, cs.score, cs.created_at,
                           ROW_NUMBER() OVER (PARTITION BY c.way_id ORDER BY cs.created_at DESC) as rn
                    FROM public.report cs 
                    JOIN cycleway_way c ON ST_Intersects(c.geom, cs.geom)
                    WHERE c.nodes && $1  -- array overlap
                ) t WHERE t.rn = 1
                "#,
            )
            .bind(&node_ids)
            .execute(&conn)
            .await
            .unwrap();

            // 3. Clear cache des nodes affectés
            Edge::clear_nodes_cache(node_ids).await;
        });
    }

    pub async fn clear_nodes_cache(node_ids: Vec<i64>) {
        for node_id in node_ids {
            NEIGHBORS_CACHE.lock().await.remove(node_id).await;
        }
    }

    pub async fn clear_all_cache() {
        NEIGHBORS_CACHE.lock().await.clear().await;
    }

    pub async fn clear_cache_and_reload(conn: &sqlx::Pool<Postgres>) {
        Edge::clear_all_cache().await;
        let conn = conn.clone();
        tokio::spawn(async move {
            println!("Starting cache prefill...");

            let routes = vec![
                (11329849232, 177522966, "Montréal to Quebec"),
                (2352518821, 1870784004, "Mont-Tremblant to Sherbrooke"),
                (11329849232, 60890409, "Montréal to Gatineau"),
            ];

            for (source, target, description) in routes {
                println!("Calculating route: {}", description);
                Edge::a_star_bidirectional(source, target, get_h_moyen(), &conn, None, true).await;
            }

            println!("Cache prefill complete");
        });
    }
}

#[cfg(test)]
mod tests {

    use crate::utils::cost::get_h_moyen;

    use super::*;
    use std::env;

    #[tokio::test]
    async fn test_fast_route() {
        let conn = sqlx::Pool::connect(&env::var("DATABASE_URL").unwrap())
            .await
            .unwrap();
        let points =
            Edge::a_star_bidirectional(321801851, 1764306722, get_h_moyen(), &conn, None, true)
                .await;
        assert_eq!(321801851, points.first().unwrap().node_id);
        assert_eq!(1764306722, points.last().unwrap().node_id);
    }

    #[test]
    fn choose_endpoint_respects_oneway() {
        // Sens unique source -> target : l'arrivée doit entrer par la source
        // et le départ doit sortir par la target, même si l'autre extrémité est
        // plus proche.
        assert!(choose_road_endpoint(
            RoutePointRole::End,
            true,
            false,
            100.0,
            10.0
        ));
        assert!(!choose_road_endpoint(
            RoutePointRole::Start,
            true,
            false,
            10.0,
            100.0
        ));

        // Sens unique target -> source.
        assert!(!choose_road_endpoint(
            RoutePointRole::End,
            false,
            true,
            10.0,
            100.0
        ));
        assert!(choose_road_endpoint(
            RoutePointRole::Start,
            false,
            true,
            100.0,
            10.0
        ));

        // Double sens : extrémité la plus proche dans les deux cas.
        assert!(choose_road_endpoint(
            RoutePointRole::End,
            true,
            true,
            10.0,
            100.0
        ));
        assert!(!choose_road_endpoint(
            RoutePointRole::End,
            true,
            true,
            100.0,
            10.0
        ));
        assert!(choose_road_endpoint(
            RoutePointRole::Start,
            true,
            true,
            10.0,
            100.0
        ));
        assert!(!choose_road_endpoint(
            RoutePointRole::Start,
            true,
            true,
            100.0,
            10.0
        ));
    }

    fn road_point(edge_id: i64, along: f64, forward: bool, backward: bool) -> RoadPoint {
        RoadPoint {
            node_id: 0,
            lng: 0.0,
            lat: 0.0,
            edge_id,
            along,
            forward_allowed: forward,
            backward_allowed: backward,
        }
    }

    #[test]
    fn direct_route_only_on_same_edge_and_allowed_direction() {
        // Même tronçon à double sens : trajet direct dans les deux sens.
        let a = road_point(1, 0.2, true, true);
        let b = road_point(1, 0.8, true, true);
        assert!(direct_route_points(&a, &b).is_some());
        assert!(direct_route_points(&b, &a).is_some());

        // Sens unique source -> target : direct seulement de a vers b.
        let a = road_point(2, 0.2, true, false);
        let b = road_point(2, 0.8, true, false);
        assert!(direct_route_points(&a, &b).is_some());
        assert!(direct_route_points(&b, &a).is_none());

        // Tronçons différents : pas de trajet direct.
        let c = road_point(3, 0.2, true, true);
        assert!(direct_route_points(&a, &c).is_none());
    }
}
