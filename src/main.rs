// Importation des différents modules et composants de l'application
use crate::auth::auth;
use crate::auth::logout;
use crate::component::bike_path::bike_path;
use crate::component::bike_path::bike_path_mvt;
use crate::component::info_panel::info_panel_up;
use crate::component::photo_scroll::photo_scroll;
use crate::component::point_panel::point_panel_lng_lat;
use crate::component::road_work_panel::road_work_details;
use crate::component::route_panel::recalculate_route;
use crate::component::route_verte::route_verte;
use crate::component::route_verte::route_verte_mvt;
use crate::component::route_verte::route_verte_stats;
use crate::component::search;
use crate::component::segment_panel::segment_between;
use crate::component::segment_panel::segment_panel_edit_post;
use crate::component::segment_panel::segment_panel_lng_lat;
use crate::component::segment_panel::segment_panel_post;
use crate::component::segment_panel::select_report_id;
use crate::component::segment_panel::get_user_name_endpoint;
use crate::component::segment_panel::toggle_report;
use crate::component::segment_panel::report_mvt;
use crate::component::segment_panel::report_photo;
use crate::component::segment_panel::report_photo_fan;
use crate::component::segment_panel::report;
use crate::component::segment_panel::report_reply_post;
use crate::db::city_snow::city_snow;
use crate::score_selector_controler::report_bounds_controler;
use crate::utils::ddo;
use crate::utils::dorval;
use crate::utils::drummondville;
use crate::utils::gatineau;
use crate::utils::hampstead;
use crate::utils::import_status;
use crate::utils::info_neige;
use crate::utils::laval;
use crate::utils::levis;
use crate::utils::longueuil;
use crate::utils::mont_royal;
use crate::utils::mtl;
use crate::utils::ottawa;
use crate::utils::quebec;
use crate::utils::quebec_snow;
use crate::utils::repentigny;
use crate::utils::saguenay;
use crate::utils::sherbrooke;
use crate::utils::snow_on_ground;
use crate::utils::trois_rivieres;
use crate::utils::westmount;
use crate::utils::proxy::martin_proxy;
use askama::Template;
use askama_web::WebTemplate;
use axum::extract::DefaultBodyLimit;
use axum::extract::Query;
use axum::extract::Request;
use axum::http::header;
use axum::http::HeaderMap;
use axum::http::HeaderValue;
use axum::middleware::{self, Next};
use axum::response::Response;

use axum::routing::post;
use axum::routing::{get, Router};
use component::route_panel::route;
use component::style::style;
use db::city_snow::city_snow_mvt;
use db::edge::Edge;
use db::snow_removal::{snow_removal, snow_removal_details, snow_removal_mvt};
use lazy_static::lazy_static;
use sqlx::PgPool;
use std::collections::HashMap;
use std::env;
use std::process::exit;
use tokio_cron_scheduler::{Job, JobScheduler};
use tower_http::services::ServeDir;
use tower_http::trace::TraceLayer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use utils::import::import;

// Définition des modules internes
mod activity_pub;
mod auth;
mod component;
mod db;
mod documentation;
mod fediverse;
mod preview;
mod score_selector_controler;
mod usage;
mod utils;

// Variables statiques chargées une seule fois au démarrage depuis l'environnement
lazy_static! {
    static ref IMAGE_DIR: String = env::var("IMAGE_DIR").expect("IMAGE_DIR must be set");
}

/// État partagé de l'application (accessible dans les handlers)
#[derive(Clone, Debug)]
struct VeloinfoState {
    conn: PgPool, // Pool de connexion à la base de données PostgreSQL
}

/// Sources suivies par le rapport d'erreurs d'import.
const ROAD_WORK_SOURCES: &[&str] = &[
    "montreal",
    "westmount",
    "quebec",
    "laval",
    "levis",
    "dorval",
    "hampstead",
    "mont-royal",
    "ddo",
    "gatineau",
    "sherbrooke",
    "longueuil",
    "trois-rivieres",
    "saguenay",
    "repentigny",
    "drummondville",
    "ottawa",
];

/// Rafraîchit toutes les sources de travaux routiers puis recharge le cache
/// des segments, qui mémorise l'état « travaux » de chaque rue.
async fn fetch_all_road_works(conn: &PgPool) {
    import_status::reset();

    mtl::fetch_montreal_data(conn).await;
    westmount::fetch_westmount_data(conn).await;
    quebec::fetch_quebec_data(conn).await;
    laval::fetch_laval_data(conn).await;
    levis::fetch_levis_data(conn).await;
    dorval::fetch_dorval_data(conn).await;
    hampstead::fetch_hampstead_data(conn).await;
    mont_royal::fetch_mont_royal_data(conn).await;
    ddo::fetch_ddo_data(conn).await;
    gatineau::fetch_gatineau_data(conn).await;
    sherbrooke::fetch_sherbrooke_data(conn).await;
    longueuil::fetch_longueuil_data(conn).await;
    trois_rivieres::fetch_trois_rivieres_data(conn).await;
    saguenay::fetch_saguenay_data(conn).await;
    repentigny::fetch_repentigny_data(conn).await;
    drummondville::fetch_drummondville_data(conn).await;
    ottawa::fetch_ottawa_data(conn).await;

    let failures = import_status::failures(ROAD_WORK_SOURCES);
    if !failures.is_empty() {
        println!("Road work import failures: {}", failures.join(", "));
        if let Err(error) = activity_pub::publish_import_failures(conn, &failures).await {
            eprintln!("ActivityPub: publication des erreurs d'import: {:#}", error);
        }
    }

    Edge::clear_cache_and_reload(conn).await;
}

/// Les ressources statiques n'ont pas de nom versionné : on force le
/// navigateur à revalider à chaque chargement pour qu'un déploiement soit pris
/// en compte sans attendre l'expiration du cache heuristique.
async fn revalidate_static_assets(request: Request, next: Next) -> Response {
    let is_static = ["/pub/", "/node_modules/", "/dist/"]
        .iter()
        .any(|prefix| request.uri().path().starts_with(prefix));
    let mut response = next.run(request).await;
    if is_static {
        response.headers_mut().insert(
            header::CACHE_CONTROL,
            HeaderValue::from_static("no-cache"),
        );
    }
    response
}

#[tokio::main]
async fn main() {
    // Détection du mode développement
    let dev = env::var("ENV")
        .unwrap_or_else(|_| "prod".into())
        .as_str()
        .contains("dev");

    // Initialisation du logging
    tracing_subscriber::registry()
        .with(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "example_http_proxy=trace,tower_http=debug".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    // Connexion à la base de données PostgreSQL
    let conn = PgPool::connect(&env::var("DATABASE_URL").expect("DATABASE_URL must be set"))
        .await
        .unwrap();
    let state = VeloinfoState { conn: conn.clone() };

    // Exécution des migrations SQL au démarrage
    sqlx::migrate!().run(&conn).await.unwrap();

    // Import ponctuel de l'historique Matomo. Le fichier TSV est produit par
    // import_matomo.sh ; `-` lit l'entrée standard.
    //   cargo run -- --import-matomo sessions.tsv
    if let Some(position) = env::args().position(|arg| arg == "--import-matomo") {
        let path = env::args()
            .nth(position + 1)
            .unwrap_or_else(|| "-".to_string());
        if let Err(error) = usage::import_matomo(&conn, &path).await {
            eprintln!("Import Matomo: {:#}", error);
        }
        return;
    }

    // Import ponctuel de l'état du déneigement :
    //   cargo run -- --fetch-snow-removal [montreal|quebec]
    // Sans argument, les deux sources sont importées.
    if let Some(position) = env::args().position(|arg| arg == "--fetch-snow-removal") {
        match env::args().nth(position + 1).as_deref() {
            Some("montreal") => info_neige::fetch_info_neige_data(&conn).await,
            Some("quebec") => quebec_snow::fetch_quebec_snow_data(&conn).await,
            _ => {
                info_neige::fetch_info_neige_data(&conn).await;
                quebec_snow::fetch_quebec_snow_data(&conn).await;
            }
        }
        return;
    }

    // Import ponctuel de la neige au sol (analyse ECCC CaLDAS) :
    //   cargo run -- --fetch-snow-on-ground
    if env::args().any(|arg| arg == "--fetch-snow-on-ground") {
        snow_on_ground::fetch_snow_on_ground_data(&conn).await;
        return;
    }

    // Génère les vignettes carte manquantes des photos migrées.
    let conn_photos = conn.clone();
    tokio::spawn(async move {
        db::report_photo::ensure_map_thumbnails(&conn_photos).await;
    });

    // Livraison des activités ActivityPub en arrière-plan
    tokio::spawn(activity_pub::run_delivery_worker(conn.clone()));

    // Relance des publications de signalements sur les comptes Fédivers
    // personnels (échecs réseau temporaires, instances indisponibles…).
    tokio::spawn(fediverse::run_publication_worker(conn.clone()));

    // Import ponctuel des travaux routiers, utile en développement où le
    // planificateur de production n'est pas actif :
    //   cargo run -- --fetch-road-work [quebec|westmount|montreal|laval|levis|dorval|hampstead|montroyal|ddo|gatineau|sherbrooke|longueuil|trois-rivieres|saguenay|repentigny|drummondville|ottawa]
    // Sans argument de source, toutes les sources sont importées.
    if let Some(position) = env::args().position(|arg| arg == "--fetch-road-work") {
        match env::args().nth(position + 1).as_deref() {
            Some("quebec") => quebec::fetch_quebec_data(&conn).await,
            Some("westmount") => westmount::fetch_westmount_data(&conn).await,
            Some("montreal") => mtl::fetch_montreal_data(&conn).await,
            Some("laval") => laval::fetch_laval_data(&conn).await,
            Some("levis") => levis::fetch_levis_data(&conn).await,
            Some("dorval") => dorval::fetch_dorval_data(&conn).await,
            Some("hampstead") => hampstead::fetch_hampstead_data(&conn).await,
            Some("montroyal") => mont_royal::fetch_mont_royal_data(&conn).await,
            Some("ddo") => ddo::fetch_ddo_data(&conn).await,
            Some("gatineau") => gatineau::fetch_gatineau_data(&conn).await,
            Some("sherbrooke") => sherbrooke::fetch_sherbrooke_data(&conn).await,
            Some("longueuil") => longueuil::fetch_longueuil_data(&conn).await,
            Some("trois-rivieres") => trois_rivieres::fetch_trois_rivieres_data(&conn).await,
            Some("saguenay") => saguenay::fetch_saguenay_data(&conn).await,
            Some("repentigny") => repentigny::fetch_repentigny_data(&conn).await,
            Some("drummondville") => drummondville::fetch_drummondville_data(&conn).await,
            Some("ottawa") => ottawa::fetch_ottawa_data(&conn).await,
            _ => {
                import_status::reset();
                mtl::fetch_montreal_data(&conn).await;
                westmount::fetch_westmount_data(&conn).await;
                quebec::fetch_quebec_data(&conn).await;
                laval::fetch_laval_data(&conn).await;
                levis::fetch_levis_data(&conn).await;
                dorval::fetch_dorval_data(&conn).await;
                hampstead::fetch_hampstead_data(&conn).await;
                mont_royal::fetch_mont_royal_data(&conn).await;
                ddo::fetch_ddo_data(&conn).await;
                gatineau::fetch_gatineau_data(&conn).await;
                sherbrooke::fetch_sherbrooke_data(&conn).await;
                longueuil::fetch_longueuil_data(&conn).await;
                trois_rivieres::fetch_trois_rivieres_data(&conn).await;
                saguenay::fetch_saguenay_data(&conn).await;
                repentigny::fetch_repentigny_data(&conn).await;
                drummondville::fetch_drummondville_data(&conn).await;
                ottawa::fetch_ottawa_data(&conn).await;

                let failures = import_status::failures(ROAD_WORK_SOURCES);
                if !failures.is_empty() {
                    println!("Sources en échec : {}", failures.join(", "));
                }
            }
        }
        return;
    }

    // Configuration du planificateur de tâches (cron)
    println!("Starting cron scheduler");

    // Copie conservée pour le rafraîchissement des travaux au démarrage.
    let conn_startup = conn.clone();

    // En production, on gère l'import automatique des données et le cache
    if !dev {
        let sched_restart = JobScheduler::new().await.unwrap();
        sched_restart
            .add(
                Job::new_tz(
                    "0 0 0 * * *",
                    chrono_tz::America::Montreal,
                    move |_uuid, _l| {
                        std::fs::File::create("lock/import").unwrap();
                        exit(0);
                    },
                )
                .unwrap(),
            )
            .await
            .unwrap();
        sched_restart.start().await.unwrap();

        // Des copies pour les planificateurs de la neige, avant que celui des
        // travaux ne déplace `conn`.
        let conn_snow = conn.clone();
        let conn_ground_snow = conn.clone();

        let sched_road_work = JobScheduler::new().await.unwrap();
        sched_road_work
            .add(
                Job::new_tz(
                    "0 0 1 * * *",
                    chrono_tz::America::Montreal,
                    move |_uuid, _lock| {
                        let conn_clone = conn.clone();
                        tokio::spawn(async move {
                            fetch_all_road_works(&conn_clone).await;
                        });
                    },
                )
                .unwrap(),
            )
            .await
            .unwrap();
        sched_road_work.start().await.unwrap();

        // État du déneigement, rafraîchi toutes les heures. Info Neige
        // recharge elle-même sa carte à l'heure et la Ville de Québec met à
        // jour ses feux clignotants aux 15 minutes ; une opération dure de
        // toute façon plusieurs heures.
        let sched_snow = JobScheduler::new().await.unwrap();
        sched_snow
            .add(
                Job::new_tz(
                    "0 15 * * * *",
                    chrono_tz::America::Montreal,
                    move |_uuid, _lock| {
                        let conn_clone = conn_snow.clone();
                        tokio::spawn(async move {
                            info_neige::fetch_info_neige_data(&conn_clone).await;
                            quebec_snow::fetch_quebec_snow_data(&conn_clone).await;
                        });
                    },
                )
                .unwrap(),
            )
            .await
            .unwrap();
        sched_snow.start().await.unwrap();

        // Neige au sol : analyse CaLDAS (villes et détails ponctuels),
        // rafraîchie toutes les heures à la minute 20.
        let sched_ground_snow = JobScheduler::new().await.unwrap();
        sched_ground_snow
            .add(
                Job::new_tz(
                    "0 20 * * * *",
                    chrono_tz::America::Montreal,
                    move |_uuid, _lock| {
                        let conn_clone = conn_ground_snow.clone();
                        tokio::spawn(async move {
                            snow_on_ground::fetch_snow_on_ground_data(&conn_clone).await;
                        });
                    },
                )
                .unwrap(),
            )
            .await
            .unwrap();
        sched_ground_snow.start().await.unwrap();
    }

    // Rafraîchit les travaux dès le démarrage, sans attendre le cron de 1 h.
    // En production, si un import OSM est demandé (fichier lock), on attend
    // qu'il soit terminé avant de recaler les travaux sur le réseau routier.
    //
    // En développement, on ne le fait pas : cargo-watch redémarre à chaque
    // modification, et chaque redémarrage relançait un import complet de toutes
    // les villes (plusieurs minutes de PostgreSQL) et vidait le cache de
    // routage. L'import ponctuel reste disponible :
    //   cargo run -- --fetch-road-work
    if !dev {
        tokio::spawn(async move {
            if std::path::Path::new("lock/import").exists() {
                std::fs::remove_file("lock/import").unwrap();
                import(&conn_startup).await;
            }
            fetch_all_road_works(&conn_startup).await;
            info_neige::fetch_info_neige_data(&conn_startup).await;
            quebec_snow::fetch_quebec_snow_data(&conn_startup).await;
            snow_on_ground::fetch_snow_on_ground_data(&conn_startup).await;
        });
    }

    // Définition du routeur Axum
    let app = Router::new()
        // Routes principales
        .route("/", get(index))
        // Aperçus de partage (Open Graph) et page de capture Chromium
        .route("/preview.png", get(preview::preview_image))
        .route("/preview/render", get(preview::preview_render_page))
        .route("/auth", get(auth))
        .route("/logout", get(logout))
        // Panels d'information et de segments
        .route(
            "/info_panel/up/{lng1}/{lat1}/{lng2}/{lat2}",
            get(info_panel_up),
        )
        .route("/segment_panel/id/{id}", get(select_report_id))
        .route("/user_name", get(get_user_name_endpoint))
        .route("/report/toggle/{id}", post(toggle_report))
        .route(
            "/segment_panel_lng_lat/{lng}/{lat}",
            get(segment_panel_lng_lat),
        )
        .route("/segment_panel", post(segment_panel_post))
        .route("/segment_panel/edit", post(segment_panel_edit_post))
        .route("/report/reply", post(report_reply_post))
        .route(
            "/segment_between/{start_lng}/{start_lat}/{end_lng}/{end_lat}",
            get(segment_between),
        )
        // Neige au sol (alimentée automatiquement depuis ECCC)
        .route("/city_snow", get(city_snow))
        .route("/city_snow/{z}/{x}/{y}", get(city_snow_mvt))
        // Déneigement (Montréal et Québec)
        .route("/snow_removal", get(snow_removal))
        .route("/snow_removal/{z}/{x}/{y}", get(snow_removal_mvt))
        .route("/snow_removal_details", get(snow_removal_details))
        // Pistes cyclables et tuiles vectorielles (MVT)
        .route("/bike_path", get(bike_path))
        .route("/bike_path/{z}/{x}/{y}", get(bike_path_mvt))
        // Routes vertes (réseau officiel Route Verte du Québec)
        .route("/route_verte", get(route_verte))
        .route("/route_verte/{z}/{x}/{y}", get(route_verte_mvt))
        .route(
            "/route_verte/stats/{min_lng}/{min_lat}/{max_lng}/{max_lat}",
            get(route_verte_stats),
        )
        // Recherche et calcul d'itinéraires
        .route("/point_panel_lng_lat/{lng}/{lat}", get(point_panel_lng_lat))
        .route("/road_work_details", get(road_work_details))
        .route("/search", post(search::post))
        .route(
            "/route/{start_lng}/{start_lat}/{end_lgt}/{end_lat}",
            get(route),
        )
        .route(
            "/recalculate_route/{route}/{start_lng}/{start_lat}/{end_lgt}/{end_lat}",
            get(recalculate_route),
        )
        // Divers (scores, photos, style mapbox)
        .route(
            "/report/geom/{report_id}",
            get(report_bounds_controler),
        )
        .route("/photo_scroll/{photo}/{way_ids}", get(photo_scroll))
        .route("/style.json", get(style))
        .route("/martin/{*path}", get(martin_proxy)) // Proxy pour le serveur de tuiles Martin
        // Tuiles vectorielles report
        .route("/report", get(report))
        .route("/report/photo/{id}", get(report_photo))
        .route("/report/photo/{id}/fan", get(report_photo_fan))
        .route("/report/{z}/{x}/{y}", get(report_mvt))
        .route("/pub/service-worker.js", get(service_worker_js))
        .route("/health-check", get(|| async { "ok" }))
        .route("/version", get(version))
        .route("/documentation", get(documentation::documentation))
        // Statistiques d'usage internes (remplace Matomo)
        .route("/stats", get(usage::usage_page))
        .route("/stats/track", post(usage::usage_track))
        .route("/stats/sessions", get(usage::usage_sessions))
        .route(
            "/stats/sessions/{id}/visitor",
            get(usage::usage_visitor_sessions),
        )
        .route("/stats/traffic", get(usage::usage_traffic))
        .route("/stats/route", post(usage::usage_route_track))
        .route("/stats/routes", get(usage::usage_routes))
        .route(
            "/stats/routes/{id}/geometry",
            get(usage::usage_route_geometry),
        )
        .route("/stats/contributions", get(usage::usage_contributions))
        // ActivityPub / Fédivers
        .route("/.well-known/webfinger", get(activity_pub::webfinger))
        .route("/ap/actor", get(activity_pub::actor))
        .route("/ap/actor/inbox", post(activity_pub::inbox))
        .route("/ap/actor/followers", get(activity_pub::followers))
        .route("/ap/actor/outbox", get(activity_pub::outbox))
        .route("/ap/alert-actor", get(activity_pub::alert_actor))
        .route("/ap/alert-actor/inbox", post(activity_pub::alert_inbox))
        .route("/ap/alert-actor/followers", get(activity_pub::alert_followers))
        .route("/ap/alert-actor/outbox", get(activity_pub::alert_outbox))
        .route("/ap/inbox", post(activity_pub::inbox))
        .route("/ap/comment/{id}", get(activity_pub::note))
        .route(
            "/ap/import-error/{id}",
            get(activity_pub::import_error_note),
        )
        .route("/ap/report/{id}", get(activity_pub::report_context))
        .route("/report/{id}", get(activity_pub::report_redirect))
        .route("/report/{id}/map.png", get(activity_pub::report_map))
        .route("/report/{id}/map-render", get(activity_pub::report_render_page))
        .route("/fediverse", get(activity_pub::fediverse_page))
        // Connexion des utilisateurs à leur propre compte Fédivers
        .route("/fediverse/connect", post(fediverse::connect))
        .route("/fediverse/callback", get(fediverse::callback))
        .route("/fediverse/me", get(fediverse::me))
        .route("/fediverse/disconnect", post(fediverse::disconnect))
        // Services de fichiers statiques
        .nest_service("/.well-known/", ServeDir::new("well-known"))
        .nest_service("/dist/", ServeDir::new("dist"))
        .nest_service("/pub/", ServeDir::new("pub"))
        .nest_service("/images/", ServeDir::new(IMAGE_DIR.as_str()))
        .nest_service("/node_modules/", ServeDir::new("node_modules"))
        // État et middleware
        .with_state(state)
        .layer(middleware::from_fn(revalidate_static_assets))
        .layer(TraceLayer::new_for_http())
        .layer(DefaultBodyLimit::max(1024 * 1024 * 50)); // Limite de 50Mo pour l'upload multi-photos

    // Lancement du serveur sur le port 3000
    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

/// Structure du template pour la page d'accueil (index.html)
#[derive(Template, WebTemplate)]
#[template(path = "index.html")]
pub struct IndexTemplate {
    title: String,
    description: String,
    url: String,
    image: String,
}

/// Handler pour la page d'accueil
#[axum::debug_handler]
pub async fn index(Query(params): Query<HashMap<String, String>>) -> (HeaderMap, IndexTemplate) {
    let meta = preview::PreviewMeta::from_query(&params);
    let template = IndexTemplate {
        title: meta.title,
        description: meta.description,
        url: meta.url,
        image: meta.image,
    };
    let mut headers = HeaderMap::new();
    headers.insert(
        "Content-Type",
        HeaderValue::from_static("text/html; charset=utf-8"),
    );
    (headers, template)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn la_page_accueil_contient_les_metadonnees_open_graph() {
        let template = IndexTemplate {
            title: "Vélo info".to_string(),
            description: "La carte cyclable".to_string(),
            url: "https://veloinfo.ca/?lat=45.5&lng=-73.6&zoom=14".to_string(),
            image: "https://veloinfo.ca/preview.png?lat=45.5&lng=-73.6&zoom=14".to_string(),
        };
        let html = template.render().unwrap();
        assert!(html.contains(r#"<meta property="og:title" content="Vélo info" />"#));
        // Askama échappe les `&` de l'URL en référence numérique.
        assert!(html.contains(
            r#"<meta property="og:image" content="https://veloinfo.ca/preview.png?lat=45.5&#38;lng=-73.6&#38;zoom=14" />"#
        ));
        assert!(html.contains(r#"<meta name="twitter:card" content="summary_large_image" />"#));
        assert!(html.contains(r#"<meta property="og:image:width" content="1200" />"#));
        assert!(html.contains(r##"<meta name="theme-color" content="#000000" />"##));
        assert!(html.contains(r#"<meta name="apple-mobile-web-app-capable" content="yes" />"#));
        assert!(html.contains(
            r#"<link rel="apple-touch-icon" sizes="180x180" href="/pub/apple-touch-icon.png" />"#
        ));
        assert!(html.contains(r#"window.addEventListener('beforeinstallprompt'"#));
    }

    #[test]
    fn la_page_accueil_charge_le_client_leptos() {
        let template = IndexTemplate {
            title: "Vélo info".to_string(),
            description: "La carte cyclable".to_string(),
            url: "https://veloinfo.ca/".to_string(),
            image: "https://veloinfo.ca/preview.png".to_string(),
        };
        let html = template.render().unwrap();
        assert!(html.contains("/dist/veloinfo-client.js"));
        assert!(html.contains(r#"<div id="app"></div>"#));
        assert!(!html.contains("/custom-elements/"));
        assert!(!html.contains("usage-tracker.js"));
        assert!(!html.contains("<vi-main>"));
    }

    #[test]
    fn le_service_worker_precache_le_client_wasm() {
        let sw = include_str!("../pub/service-worker.js");
        assert!(sw.contains("'/dist/veloinfo-client.js'"));
        assert!(sw.contains("'/dist/veloinfo-client_bg.wasm'"));
        assert!(!sw.contains("/custom-elements/"));
        assert!(sw.contains("url.pathname.startsWith('/dist/')"));
    }
}

/// Handler pour servir le service worker avec les bons en-têtes
async fn service_worker_js() -> impl axum::response::IntoResponse {
    let content = tokio::fs::read_to_string("pub/service-worker.js")
        .await
        .unwrap_or_default();
    (
        [
            ("Content-Type", "application/javascript; charset=utf-8"),
            ("Service-Worker-Allowed", "/"),
        ],
        content,
    )
}

async fn version() -> &'static str {
    "1.2"
}
