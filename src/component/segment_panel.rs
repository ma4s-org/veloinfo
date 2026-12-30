use super::{
    info_panel::{InfopanelContribution, InfopanelContributionReply},
    score_selector::ScoreSelector,
};
use crate::auth::get_user_id_from_jar;
use crate::db::report::Report;
use crate::db::report_comment::ReportComment;
use crate::db::report_photo::{self, PhotoView};
use crate::db::cycleway::{Cycleway, Node};
use crate::db::edge::Edge;
use crate::db::user::User;
use crate::VeloinfoState;
use axum::body::Body;
use axum::extract::multipart::Multipart;
use axum::extract::{Path, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::Json;
use axum_extra::extract::CookieJar;
use chrono::Locale;
use chrono_tz::America::Montreal;
use geojson::JsonValue;
use serde_json::json;
use sqlx::types::chrono::Local;
use sqlx::Row;
use std::collections::HashMap;
use std::env;
use timeago;
use timeago::languages::french::French;
use uuid::Uuid;

/// Convertit un GeoJSON (String) en WKT pour PostGIS
fn geojson_to_wkt(geojson: &str) -> Result<String, String> {
    let value: serde_json::Value = serde_json::from_str(geojson)
        .map_err(|e| format!("Erreur parsing GeoJSON: {}", e))?;
    
    let geom_type = value["type"].as_str().ok_or("Type de géométrie manquant")?;
    let coords = &value["coordinates"];
    
    match geom_type {
        "Polygon" => {
            // Polygon: [[[lng,lat],...],...] - on prend le premier anneau (outer ring)
            let rings = coords.as_array().ok_or("Coordinates invalides")?;
            if rings.is_empty() {
                return Err("Polygon vide".to_string());
            }
            let outer_ring = rings[0].as_array().ok_or("Outer ring invalide")?;
            let points: Result<Vec<String>, String> = outer_ring.iter().map(|coord| {
                let arr = coord.as_array().ok_or("Coord invalide")?;
                let lng = arr[0].as_f64().ok_or("Lng invalide")?;
                let lat = arr[1].as_f64().ok_or("Lat invalide")?;
                Ok::<String, String>(format!("{} {}", lng, lat))
            }).collect();
            let points = points?;
            Ok(format!("POLYGON(({}))", points.join(", ")))
        }
        _ => Err(format!("Type de géométrie non supporté: {}", geom_type))
    }
}

pub async fn segment_panel_post(
    State(state): State<VeloinfoState>,
    jar: CookieJar,
    mut multipart: Multipart,
) -> (CookieJar, Json<JsonValue>) {
    // Compte Keycloak s'il est connecté, sinon UUID anonyme conservé dans le
    // cookie `uuid` (indispensable pour retrouver un compte Fédivers relié).
    let (user_id, jar) = crate::auth::current_or_new_user(jar, &state.conn).await;

    let mut score = -1.;
    let mut comment = "".to_string();
    let mut geom_json = "".to_string();
    let mut photos: Vec<Vec<u8>> = Vec::new();
    let mut user_name = "".to_string();
    while let Some(field) = multipart.next_field().await.unwrap() {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "score" => {
                score = field
                    .text()
                    .await
                    .unwrap_or("0".to_string())
                    .parse::<f64>()
                    .unwrap()
            }
            "comment" => comment = field.text().await.unwrap_or("".to_string()),
            "geom_json" => geom_json = field.text().await.unwrap_or("".to_string()),
            "photo" | "photos" => {
                if photos.len() < crate::utils::image::MAX_PHOTOS_PER_TARGET {
                    match field.bytes().await {
                        Ok(b) if !b.is_empty() => photos.push(b.to_vec()),
                        Ok(_) => {}
                        Err(e) => println!("Error getting bytes {:?}", e),
                    }
                }
            }
            "user_name" => user_name = field.text().await.unwrap_or("".to_string()),
            _ => (),
        }
    }
    User::update(&user_id, &user_name, &state.conn).await;

    // Convertir GeoJSON en WKT pour PostGIS
    let geom_wkt = match geojson_to_wkt(&geom_json) {
        Ok(wkt) => wkt,
        Err(e) => {
            eprintln!("Erreur conversion GeoJSON -> WKT: {}", e);
            return (
                jar,
                Json(json!({
                    "way_ids": "".to_string(),
                    "score_circle": { "score": score },
                    "segment_name": "".to_string(),
                    "score_selector": ScoreSelector::get_score_selector(score),
                    "comment": "".to_string(),
                    "edit": false,
                    "history": Vec::<InfopanelContribution>::new(),
                    "photo_ids": Vec::<i32>::new(),
                    "geom_json": "".to_string(),
                    "fit_bounds": false,
                    "user_name": user_name,
                    "martin_url": format!("{}/martin", env::var("VELOINFO_URL").unwrap()),
                })),
            );
        }
    };

    let id = match Report::insert(
        &score,
        &geom_wkt,
        &None,
        &None,
        Some(user_id),
        &state.conn,
    )
    .await
    {
        Ok(id) => id,
        Err(e) => {
            eprintln!("Error while inserting score: {}", e);
            return (
                jar,
                Json(json!({
                    "way_ids": "".to_string(),
                    "score_circle": { "score": score },
                    "segment_name": "".to_string(),
                    "score_selector": ScoreSelector::get_score_selector(score),
                    "comment": "".to_string(),
                    "edit": false,
                    "history": Vec::<InfopanelContribution>::new(),
                    "photo_ids": Vec::<i32>::new(),
                    "geom_json": "".to_string(),
                    "fit_bounds": false,
                    "user_name": user_name,
                    "martin_url": format!("{}/martin", env::var("VELOINFO_URL").unwrap()),
                })),
            );
        }
    };

    // Insert comment separately if provided
    let mut federated_comment_id = None;
    if !comment.is_empty() {
        match Report::insert_comment(id, &comment, None, Some(&user_id), &state.conn).await {
            Ok(comment_id) => federated_comment_id = Some(comment_id),
            Err(e) => eprintln!("Error while inserting comment: {}", e),
        }
    }
    // Enregistre les photos (multiples) une fois le signalement créé.
    let saved_photos =
        report_photo::save_uploaded_photos(id, None, photos, &state.conn).await;
    let photo_views = report_photo::views(&saved_photos);

    // Publie le commentaire sur le Fédivers, une fois la photo enregistrée.
    // La préparation de la vignette cartographique peut prendre quelques
    // secondes : on publie en arrière-plan pour ne pas retarder la réponse.
    if let Some(comment_id) = federated_comment_id {
        let conn = state.conn.clone();
        tokio::spawn(async move {
            if let Err(e) = crate::activity_pub::publish_comment(&conn, comment_id).await {
                eprintln!("Error while publishing comment to ActivityPub: {:#}", e);
            }
        });
    }

    // Publie aussi le signalement complet sur le compte Fédivers personnel de
    // l'utilisateur, s'il en a relié un. La génération de la vignette
    // cartographique est relativement lente : on la fait en arrière-plan pour
    // ne pas retarder la réponse au navigateur.
    let conn = state.conn.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::fediverse::publish_report(&conn, id, user_id).await {
            eprintln!(
                "Fediverse: publication du signalement {} sur le compte personnel: {:#}",
                id, e
            );
        }
    });

    // Vider le cache des EdgePoint pour les nodes intersectant ce report
    let nodes = Report::get_intersecting_nodes(id, &state.conn).await.unwrap_or_default();
    Edge::clear_nodes_cache(nodes).await;

    // Retourner le segment avec la géométrie sauvegardée
    let geom_json_for_response = geom_json.clone();
    (jar, Json(json!({
        "way_ids": "".to_string(),
        "score_circle": { "score": score },
        "segment_name": "Segment sélectionné".to_string(),
        "score_selector": ScoreSelector::get_score_selector(score),
        "comment": comment,
        "edit": true,
        "history": Vec::<InfopanelContribution>::new(),
        "photo_ids": Vec::<i32>::new(),
        "photos": photo_views,
        "geom_json": geom_json_for_response,
        "fit_bounds": false,
        "user_name": user_name,
        "martin_url": format!("{}/martin", env::var("VELOINFO_URL").unwrap()),
    })))
}

pub async fn segment_panel_edit_post(
    State(_state): State<VeloinfoState>,
    jar: CookieJar,
    mut multipart: Multipart,
) -> (CookieJar, Json<JsonValue>) {
    let mut geom_json = "".to_string();
    let mut user_name = "".to_string();
    let mut _edit = "".to_string();
    
    while let Some(field) = multipart.next_field().await.unwrap() {
        let name = field.name().unwrap().to_string();
        let value = field.text().await.unwrap_or("".to_string());
        match name.as_str() {
            "geom_json" => geom_json = value,
            "user_name" => user_name = value,
            "edit" => _edit = value,
            _ => {}
        }
    }
    
    
    // Récupérer les données existantes pour ce segment (historique, photos, etc.)
    // Pour l'instant, on retourne une réponse avec edit=true et la géométrie
    // fit_bounds: false pour ne pas bouger la carte en mode édition
    let json = Json(json!({
        "way_ids": "".to_string(),
        "score_circle": { "score": -1. },
        "segment_name": "Segment sélectionné".to_string(),
        "score_selector": ScoreSelector::get_score_selector(-1.),
        "comment": "".to_string(),
        "edit": true,
        "history": Vec::<InfopanelContribution>::new(),
        "photo_ids": Vec::<i32>::new(),
        "geom_json": &geom_json,
        "fit_bounds": false,
        "user_name": user_name,
        "martin_url": format!("{}/martin", env::var("VELOINFO_URL").unwrap()),
    }));
    
    (jar, json)
}

/// Récupère le nom utilisateur depuis le cookie userinfo (Keycloak) ou le cookie uuid (anonyme).
/// Utilisé par les handlers qui n'ont pas de score.user_id (nouveau segment, pas de report en DB).
async fn get_user_name(jar: &CookieJar, conn: &sqlx::Pool<sqlx::Postgres>) -> String {
    let uuid = get_user_id_from_jar(jar)
        .or_else(|| {
            jar.get("uuid").and_then(|c| Uuid::parse_str(c.value()).ok())
        });
    match uuid {
        Some(uuid) => match User::get(&uuid, conn).await {
            Some(user) => user.name,
            None => "".to_string(),
        },
        None => "".to_string(),
    }
}

async fn segment_panel_report_id(
    conn: &sqlx::Pool<sqlx::Postgres>,
    id: i32,
    edit: bool,
) -> Json<JsonValue> {
    let score = match Report::get_by_id(id, &conn).await {
        Ok(score) => score,
        Err(e) => {
            eprintln!("Error while fetching score: {}", e);
            Report {
                id: 0,
                name: Some(vec![]),
                score: -1.,
                created_at: chrono::DateTime::from_timestamp(0, 0).unwrap().into(),
                photo_path_thumbnail: None,
                geom: vec![],
                user_id: None,
                enabled: true,
            }
        }
    };

    // Fetch comment separately
    let comment = match Report::get_comment_by_report_id(id, &conn).await {
        Ok(Some((_, c))) => c,
        _ => "".to_string(),
    };

    let segment_name = score.name.as_ref().map(|n| n.iter().filter_map(|s| s.clone()).collect::<Vec<_>>().join(" ")).unwrap_or_default();
    let geom_json = match serde_json::to_string(&score.geom) {
        Ok(geom) => geom,
        Err(e) => {
            eprintln!("Error while serializing geom: {}", e);
            "".to_string()
        }
    };

    // TODO: Implémenter get_history par geom
    let history = Vec::<InfopanelContribution>::new();
    // TODO: Implémenter get_photo_by_geom
    let photo_ids = Vec::<i32>::new();

    let all_photos = report_photo::get_all_for_report(id, conn)
        .await
        .unwrap_or_default();
    let mut photo_views: Vec<PhotoView> = Vec::new();
    let mut comment_photos: HashMap<i32, Vec<PhotoView>> = HashMap::new();
    for photo in all_photos {
        match photo.comment_id {
            None => photo_views.push(photo.view()),
            Some(comment_id) => comment_photos
                .entry(comment_id)
                .or_default()
                .push(photo.view()),
        }
    }
    let all_comments = ReportComment::get_by_report_id(id, conn)
        .await
        .unwrap_or_default();
    let replies = InfopanelContributionReply::from_comments(&all_comments, &comment_photos);
    let photo_path_thumbnail = photo_views
        .first()
        .map(|photo| photo.thumb_url.clone())
        .or_else(|| {
            score
                .photo_path_thumbnail
                .as_deref()
                .and_then(crate::utils::image::photo_url)
        });
    
    let user_name = match score.user_id {
        Some(uid) => match User::get(&uid, conn).await {
            Some(user) => user.name,
            None => "".to_string(),
        },
        None => "".to_string(),
    };

    let created_at = score
        .created_at
        .with_timezone(&Montreal)
        .format_localized("%H:%M - %d %B", Locale::fr_CA)
        .to_string();
    let timeago = timeago::Formatter::with_language(French)
        .convert_chrono(score.created_at, Local::now());

    Json(json!({
        "report_id": id,
        "way_ids": "".to_string(),
        "score_circle": {
            "score": score.score,
        },
        "segment_name": segment_name.clone(),
        "name": segment_name,
        "created_at": created_at,
        "timeago": timeago,
        "score_selector": ScoreSelector::get_score_selector(score.score),
        "comment": comment,
        "edit": edit,
        "history": history,
        "photo_ids": photo_ids,
        "photos": photo_views,
        "photo_path_thumbnail": photo_path_thumbnail,
        "replies": replies,
        "enabled": score.enabled,
        "geom_json": geom_json,
        "fit_bounds": true,
        "user_name": user_name,
        "martin_url": format!("{}/martin", env::var("VELOINFO_URL").unwrap()),
    }))
}

pub async fn segment_panel_lng_lat(
    State(state): State<VeloinfoState>,
    jar: CookieJar,
    Path((lng, lat)): Path<(f64, f64)>,
) -> impl IntoResponse {
    let conn = state.clone().conn;
    let node: Node = match Cycleway::find(&lng, &lat, &conn).await {
        Ok(response) => response,
        Err(e) => {
            eprintln!("Error while fetching node: {}", e);
            Node {
                way_id: 0,
                geom: vec![],
                node_id: 0,
                lng: 0.,
                lat: 0.,
            }
        }
    };

    let way: Cycleway = match Cycleway::get(&node.way_id, &state.conn).await {
        Ok(way) => way,
        Err(e) => {
            eprintln!("Error while fetching way segment_panel_lng_lat: {}", e);
            Cycleway {
                way_id: 0,
                name: None,
                geom: vec![],
                source: 0,
                target: 0,
            }
        }
    };

    let segment_name = match way.name.as_ref() {
        Some(name) => name.clone(),
        None => "Inconnu".to_string(),
    };
    let history = InfopanelContribution::get_history_by_way_id(node.way_id, &state.conn).await;
    let photo_ids = Vec::<i32>::new();
    (
        StatusCode::OK,
        [(header::CONTENT_TYPE, "application/json")],
        serde_json::to_string(&serde_json::json!({
            "way_ids": node.way_id.to_string(),
            "score_circle": {
                "score": -1.0,
            },
            "segment_name": segment_name,
            "score_selector": ScoreSelector::get_score_selector(-1.0),
            "comment": "".to_string(),
            "edit": false,
            "history": history,
            "photo_ids": photo_ids,
            "geom_json": serde_json::to_string(&vec![node.geom]).unwrap_or("".to_string()),
            "fit_bounds": false,
            "user_name": get_user_name(&jar, &state.conn).await,
            "martin_url": format!("{}/martin", env::var("VELOINFO_URL").unwrap()),
        })).unwrap_or_default(),
    )
}

pub async fn segment_between(
    State(state): State<VeloinfoState>,
    jar: CookieJar,
    Path((start_lng, start_lat, end_lng, end_lat)): Path<(f64, f64, f64, f64)>,
) -> Json<JsonValue> {
    // Pour les segments personnalisés, on utilise directement les points de début et fin
    // sans passer par le routage A* sur les ways OSM
    
    // Créer une LineString entre les deux points
    let coords = vec![
        [start_lng, start_lat],
        [end_lng, end_lat]
    ];
    
    // Créer une LineString GeoJSON
    let line_string_json = serde_json::json!({
        "type": "LineString",
        "coordinates": coords
    });

    // Bufferiser la LineString à 10m en utilisant PostGIS
    // On passe la LineString à PostGIS, il fait le buffer et retourne un Polygon
    let buffer_query = r#"
        WITH line AS (
            SELECT ST_GeomFromGeoJSON($1) AS geom
        ),
        transformed AS (
            SELECT ST_Transform(geom, 3857) AS geom FROM line
        ),
        buffered AS (
            SELECT ST_Buffer(geom, 10) AS geom FROM transformed
        ),
        final AS (
            SELECT ST_Transform(geom, 4326) AS geom FROM buffered
        )
        SELECT ST_AsGeoJSON(geom) FROM final;
    "#;

    let geom_json: String = match sqlx::query_scalar(buffer_query)
        .bind(serde_json::to_string(&line_string_json).unwrap_or_default())
        .fetch_optional(&state.conn)
        .await
    {
        Ok(Some(geom)) => {
            geom
        },
        Ok(None) => {
            // Fallback: retourner la LineString brute
            serde_json::to_string(&line_string_json).unwrap_or_default()
        },
        Err(e) => {
            eprintln!("Buffer SQL error: {}", e);
            // Fallback: retourner la LineString brute
            serde_json::to_string(&line_string_json).unwrap_or_default()
        }
    };

    // Récupérer l'historique et les photos en utilisant la geom
    // Pour l'instant, on retourne des tableaux vides pour les segments personnalisés
    // L'historique par geom sera implémenté avec une comparaison spatiale
    let history = Vec::<InfopanelContribution>::new();
    let photo_ids = Vec::<i32>::new();

    let json = json!({
        "way_ids": "".to_string(),
        "score_circle": {
            "score": -1.,
        },
        "segment_name": "Segment sélectionné".to_string(),
        "score_selector": ScoreSelector::get_score_selector(-1.),
        "comment": "".to_string(),
        "edit": false,
        "history": history,
        "photo_ids": photo_ids,
        "geom_json": geom_json,
        "fit_bounds": false,
        "user_name": get_user_name(&jar, &state.conn).await,
        "martin_url": format!("{}/martin", env::var("VELOINFO_URL").unwrap()),
    });
    Json(json)
}

pub async fn select_report_id(
    State(state): State<VeloinfoState>,
    Path(id): Path<i32>,
) -> Json<JsonValue> {
    segment_panel_report_id(&state.conn, id, false).await
}

/// Endpoint léger pour récupérer le nom utilisateur depuis le cookie uuid.
/// Utilisé par le frontend quand un panel est créé client-side (mode "signaler").
pub async fn get_user_name_endpoint(
    State(state): State<VeloinfoState>,
    jar: CookieJar,
) -> Json<JsonValue> {
    Json(json!({ "user_name": get_user_name(&jar, &state.conn).await }))
}

/// Activer ou désactiver un report (toggle enabled)
pub async fn toggle_report(
    State(state): State<VeloinfoState>,
    Path(id): Path<i32>,
) -> Json<JsonValue> {
    match Report::get_by_id(id, &state.conn).await {
        Ok(report) => {
            let new_enabled = !report.enabled;
            match Report::set_enabled(id, new_enabled, &state.conn).await {
                Ok(()) => {
                    // Vider le cache des EdgePoint pour les nodes intersectant ce report
                    let nodes = Report::get_intersecting_nodes(id, &state.conn).await.unwrap_or_default();
                    Edge::clear_nodes_cache(nodes).await;
                    Json(json!({ "success": true, "enabled": new_enabled }))
                }
                Err(e) => {
                    eprintln!("Error toggling report enabled: {}", e);
                    Json(json!({ "success": false, "error": "Erreur de base de données" }))
                }
            }
        }
        Err(e) => {
            eprintln!("Error fetching report for toggle: {}", e);
            Json(json!({ "success": false, "error": "Report introuvable" }))
        }
    }
}

/// Sert la vignette carrée de la première photo d'un signalement, utilisée
/// par le calque carte (résolveur d'images manquantes de MapLibre).
pub async fn report_photo(
    State(state): State<VeloinfoState>,
    Path(id): Path<i32>,
) -> Response {
    let photos = match report_photo::get_all_for_report(id, &state.conn).await {
        Ok(photos) => photos,
        Err(error) => {
            eprintln!("Photos: lecture du signalement {} impossible: {:#}", id, error);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Erreur de base de données").into_response();
        }
    };
    let Some(photo) = photos.first() else {
        return (StatusCode::NOT_FOUND, "Photo introuvable").into_response();
    };
    let count = photos.len() as u32;
    let bytes = match tokio::fs::read(crate::utils::image::image_path(&photo.map_filename)).await {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!(
                "Photos: vignette carte {} introuvable: {:#}",
                photo.map_filename, error
            );
            return (StatusCode::NOT_FOUND, "Photo introuvable").into_response();
        }
    };
    let bytes = if count > 1 {
        match tokio::task::spawn_blocking(move || {
            crate::utils::image::compose_stacked_map_icon(&bytes, count)
        })
        .await
        {
            Ok(Ok(stacked)) => stacked,
            Ok(Err(error)) => {
                eprintln!("Photos: composition de la pile pour {} impossible: {:#}", id, error);
                return (StatusCode::INTERNAL_SERVER_ERROR, "Erreur d'image").into_response();
            }
            Err(error) => {
                eprintln!("Photos: composition interrompue pour {}: {:#}", id, error);
                return (StatusCode::INTERNAL_SERVER_ERROR, "Erreur d'image").into_response();
            }
        }
    } else {
        bytes
    };
    Response::builder()
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from(bytes))
        .unwrap()
        .into_response()
}

/// Sert la vignette carte d'un signalement avec ses photos déployées en
/// éventail (utilisée à fort zoom quand il y a plusieurs photos).
pub async fn report_photo_fan(
    State(state): State<VeloinfoState>,
    Path(id): Path<i32>,
) -> Response {
    let photos = match report_photo::get_all_for_report(id, &state.conn).await {
        Ok(photos) => photos,
        Err(error) => {
            eprintln!("Photos: lecture du signalement {} impossible: {:#}", id, error);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Erreur de base de données").into_response();
        }
    };
    if photos.is_empty() {
        return (StatusCode::NOT_FOUND, "Photo introuvable").into_response();
    }

    let mut cards = Vec::with_capacity(photos.len());
    for photo in &photos {
        match tokio::fs::read(crate::utils::image::image_path(&photo.map_filename)).await {
            Ok(bytes) => cards.push(bytes),
            Err(error) => {
                eprintln!(
                    "Photos: vignette carte {} introuvable: {:#}",
                    photo.map_filename, error
                );
            }
        }
    }
    if cards.is_empty() {
        return (StatusCode::NOT_FOUND, "Photo introuvable").into_response();
    }

    let bytes = if cards.len() > 1 {
        match tokio::task::spawn_blocking(move || {
            crate::utils::image::compose_fan_map_icon(&cards)
        })
        .await
        {
            Ok(Ok(fan)) => fan,
            Ok(Err(error)) => {
                eprintln!("Photos: composition de l'éventail pour {} impossible: {:#}", id, error);
                return (StatusCode::INTERNAL_SERVER_ERROR, "Erreur d'image").into_response();
            }
            Err(error) => {
                eprintln!("Photos: composition interrompue pour {}: {:#}", id, error);
                return (StatusCode::INTERNAL_SERVER_ERROR, "Erreur d'image").into_response();
            }
        }
    } else {
        cards.remove(0)
    };
    Response::builder()
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from(bytes))
        .unwrap()
        .into_response()
}

/// Endpoint MVT pour afficher les segments report sur la carte
#[axum::debug_handler]
pub async fn report_mvt(
    State(state): State<VeloinfoState>,
    Path((z, x, y)): Path<(u32, u32, u32)>,
) -> impl IntoResponse {
    let conn = &state.conn;

    // Requête MVT - toutes les géométries sont en 4326, on transforme pour l'affichage
    let query = r#"
    WITH
    bounds AS (
        SELECT 
            ((2 * $2::double precision / pow(2, $1)) - 1) * 20037508.34 as xmin,
            ((1 - (2 * ($3 + 1)::double precision / pow(2, $1)))) * 20037508.34 as ymin,
            ((2 * ($2 + 1)::double precision / pow(2, $1)) - 1) * 20037508.34 as xmax,
            ((1 - (2 * $3::double precision / pow(2, $1)))) * 20037508.34 as ymax
    ),
    envelope AS (
        SELECT ST_MakeEnvelope(xmin, ymin, xmax, ymax, 3857) as geom FROM bounds
    ),
    mvtgeom AS (
        SELECT
            ST_AsMVTGeom(
                r.geom,
                e.geom
            ) AS geom,
            r.id AS report_id,
            r.score,
            r.created_at,
            r.user_id,
            rc.comment
        FROM
            report r, envelope e
        LEFT JOIN LATERAL (
            SELECT comment
            FROM report_comment
            WHERE report_id = r.id
            ORDER BY created_at DESC
            LIMIT 1
        ) rc ON true
        WHERE
            ST_Transform(r.geom, 3857) && e.geom
            and r.enabled = true
    ),
    photo_mvtgeom AS (
        SELECT
            ST_AsMVTGeom(
                ST_PointOnSurface(r.geom),
                e.geom,
                4096,
                64,
                true
            ) AS geom,
            r.id AS report_id,
            ph.map_filename AS photo_thumb,
            pc.photo_count
        FROM
            report r, envelope e
        JOIN LATERAL (
            SELECT map_filename
            FROM report_photo
            WHERE report_id = r.id
            ORDER BY comment_id NULLS FIRST, position, id
            LIMIT 1
        ) ph ON true
        JOIN LATERAL (
            SELECT count(*)::int AS photo_count
            FROM report_photo
            WHERE report_id = r.id
        ) pc ON true
        WHERE
            ST_PointOnSurface(r.geom) && e.geom
            and r.enabled = true
    )
    SELECT
        COALESCE((SELECT ST_AsMVT(mvtgeom.*, 'report', 4096, 'geom') FROM mvtgeom), ''::bytea)
        || COALESCE((SELECT ST_AsMVT(photo_mvtgeom.*, 'report_photo', 4096, 'geom') FROM photo_mvtgeom), ''::bytea);
    "#;

    let result = match sqlx::query(query)
        .bind(z as i64)
        .bind(x as i64)
        .bind(y as i64)
        .fetch_one(conn)
        .await
    {
        Ok(row) => {
            let mvt_data: Vec<u8> = row.get(0);
            mvt_data
        },
        Err(e) => {
            eprintln!("Error fetching report MVT for z={}, x={}, y={}: {}", z, x, y, e);
            return (StatusCode::INTERNAL_SERVER_ERROR, "Error fetching MVT").into_response();
        }
    };

    Response::builder()
        .header(header::CONTENT_TYPE, "application/x-protobuf")
        .header(header::CACHE_CONTROL, "no-cache, no-store, must-revalidate")
        .header(header::EXPIRES, "0")
        .body(Body::from(result))
        .unwrap()
        .into_response()
}

/// Endpoint TileJSON pour report
pub async fn report() -> Json<JsonValue> {
    let tilejson = json!({
        "tilejson": "3.0.0",
        "name": "report",
        "tiles": [
            format!("{}/report/{{z}}/{{x}}/{{y}}", env::var("VELOINFO_URL").unwrap())
        ],
        "vector_layers": [
            {
                "id": "report",
                "fields": {
                    "report_id": "Number",
                    "score": "Number",
                    "comment": "String",
                    "created_at": "String",
                    "user_id": "Number"
                },
                "minzoom": 10,
                "maxzoom": 22
            },
            {
                "id": "report_photo",
                "fields": {
                    "report_id": "Number",
                    "photo_thumb": "String",
                    "photo_count": "Number"
                },
                "minzoom": 10,
                "maxzoom": 22
            }
        ]
    });
    Json(tilejson)
}

/// Endpoint pour répondre à un commentaire existant
pub async fn report_reply_post(
    State(state): State<VeloinfoState>,
    jar: CookieJar,
    mut multipart: Multipart,
) -> (CookieJar, Json<JsonValue>) {
    
    // Compte Keycloak s'il est connecté, sinon UUID anonyme conservé dans le
    // cookie `uuid`.
    let (user_id, jar) = crate::auth::current_or_new_user(jar, &state.conn).await;

    let mut report_id = 0;
    let mut parent_comment_id: Option<i32> = None;
    let mut user_name = "".to_string();
    let mut comment = "".to_string();
    let mut photos: Vec<Vec<u8>> = Vec::new();
    
    while let Some(field) = multipart.next_field().await.unwrap() {
        let name = field.name().unwrap_or("").to_string();
        match name.as_str() {
            "report_id" => {
                report_id = field.text().await.unwrap_or("0".to_string()).parse::<i32>().unwrap_or(0)
            }
            "parent_comment_id" => {
                let val = field.text().await.unwrap_or("".to_string());
                parent_comment_id = if val.is_empty() { None } else { val.parse::<i32>().ok() };
            }
            "user_name" => user_name = field.text().await.unwrap_or("".to_string()),
            "comment" => comment = field.text().await.unwrap_or("".to_string()),
            "photo" | "photos" => {
                if photos.len() < crate::utils::image::MAX_PHOTOS_PER_TARGET {
                    match field.bytes().await {
                        Ok(b) if !b.is_empty() => photos.push(b.to_vec()),
                        Ok(_) => {}
                        Err(e) => println!("Error getting bytes {:?}", e),
                    }
                }
            }
            _ => (),
        }
    }
    
    User::update(&user_id, &user_name, &state.conn).await;

    // Insérer le commentaire de réponse
    let new_comment_id = match Report::insert_comment(report_id, &comment, parent_comment_id, Some(&user_id), &state.conn).await {
        Ok(id) => id,
        Err(e) => {
            eprintln!("Error inserting reply comment: {}", e);
            return (
                jar,
                Json(json!({
                    "success": false,
                    "error": "Erreur d'insertion du commentaire"
                })),
            );
        }
    };

    // Enregistre les photos (multiples) de la réponse.
    let saved_photos = report_photo::save_uploaded_photos(
        report_id,
        Some(new_comment_id),
        photos,
        &state.conn,
    )
    .await;
    let photo_views = report_photo::views(&saved_photos);

    // Publie la réponse sur le Fédivers, une fois la photo enregistrée.
    // La préparation de la vignette cartographique peut prendre quelques
    // secondes : on publie en arrière-plan pour ne pas retarder la réponse.
    let conn = state.conn.clone();
    tokio::spawn(async move {
        if let Err(e) = crate::activity_pub::publish_comment(&conn, new_comment_id).await {
            eprintln!("Error while publishing reply to ActivityPub: {:#}", e);
        }
    });

    (
        jar,
        Json(json!({
            "success": true,
            "comment_id": new_comment_id,
            "report_id": report_id,
            "photos": photo_views
        })),
    )
}
