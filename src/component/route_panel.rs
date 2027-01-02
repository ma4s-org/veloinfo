use crate::utils::cost::{get_h_moyen, get_h_rapid};
use askama::Template;
use axum::{
    debug_handler,
    extract::{ws::WebSocketUpgrade, Path, Query, State},
    http::{header, HeaderMap},
    response::Response,
};
use axum_extra::extract::cookie::CookieJar;
use serde::Deserialize;
use tokio::join;
use uuid::Uuid;

use crate::{
    db::edge::{direct_route_points, Edge, RoutePointRole},
    usage,
    VeloinfoState,
};

#[derive(Template)]
#[template(path = "route_panel.html", escape = "none")]
pub struct RoutePanel {
    pub coordinates: String,
    pub error: String,
    pub ferry: bool,
    pub names: String,
}


/// Réponse JSON finale du calcul d'itinéraire pour le client Leptos.
pub fn route_panel_json(
    safe: &[(f64, f64)],
    fast: &[(f64, f64)],
    names_safe: &[Option<String>],
    names_fast: &[Option<String>],
    ferry: bool,
) -> String {
    serde_json::json!({
        "coordinates": [
            safe.iter().map(|(lng, lat)| [*lng, *lat]).collect::<Vec<_>>(),
            fast.iter().map(|(lng, lat)| [*lng, *lat]).collect::<Vec<_>>(),
        ],
        "names": [names_safe, names_fast],
        "ferry": ferry,
        "error": "",
    })
    .to_string()
}

/// Réponse JSON d'erreur du calcul d'itinéraire.
pub fn route_error_json(error: &str) -> String {
    serde_json::json!({
        "coordinates": [],
        "names": [[], []],
        "ferry": false,
        "error": error,
    })
    .to_string()
}

impl RoutePanel {
    pub fn error(error: String) -> RoutePanel {
        RoutePanel {
            coordinates: "[]".to_string(),
            error,
            ferry: false,
            names: "[]".to_string(),
        }
    }
}

#[derive(Deserialize, Debug)]
pub struct RouteParams {
    allow_ferry: Option<bool>,
    /// `json` : réponse JSON finale pour le client Leptos. Le fragment HTML
    /// `<vi-route-panel>` reste le format par défaut.
    format: Option<String>,
    /// Identifiant déjà créé par le suivi navigateur (`/stats/route`).
    usage_route_id: Option<String>,
    /// Session du suivi navigateur, pour rattacher l'itinéraire si la demande
    /// initiale n'a pas pu être envoyée.
    session_id: Option<String>,
}

#[debug_handler]
pub async fn route(
    ws: WebSocketUpgrade,
    State(state): State<VeloinfoState>,
    jar: CookieJar,
    headers: HeaderMap,
    Path((start_lng, start_lat, end_lng, end_lat)): Path<(f64, f64, f64, f64)>,
    route_params: Query<RouteParams>,
) -> Response {
    // Les aperçus d'itinéraires calculés depuis `/stats` ne comptent pas comme
    // des demandes d'itinéraire utilisateur.
    let track_route = !usage::request_comes_from_stats(&headers);
    let usage_user_id = usage::connected_user_id(&jar, &state.conn).await;
    ws.on_upgrade(async move |mut socket| {
        let allow_ferry = route_params.allow_ferry.unwrap_or(true);
        let want_json = route_params.format.as_deref() == Some("json");
        let state = state.clone();

        // Le calcul d'itinéraire est l'endroit le plus fiable pour compter une
        // demande : il fonctionne même si le JavaScript de suivi est resté en
        // cache dans le navigateur.
        let user_agent = headers
            .get(header::USER_AGENT)
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default();
        let usage_route_id = route_params
            .usage_route_id
            .as_deref()
            .and_then(|value| Uuid::parse_str(value.trim()).ok());
        let usage_session_id = route_params
            .session_id
            .as_deref()
            .and_then(|value| Uuid::parse_str(value.trim()).ok());
        // Un calcul lancé depuis une carte de `/stats` ou par l'administrateur
        // ne compte pas comme une demande d'itinéraire utilisateur.
        if track_route {
            if let Err(error) = usage::record_route_request(
                &state.conn,
                usage_route_id,
                usage_session_id,
                usage_user_id,
                start_lat,
                start_lng,
                end_lat,
                end_lng,
                route_params.allow_ferry,
                user_agent,
            )
            .await
            {
                eprintln!(
                    "Usage: enregistrement de l'itinéraire calculé: {:#}",
                    error
                );
            }
        }

        let start = match Edge::find_closest_road_point(
            &start_lng,
            &start_lat,
            RoutePointRole::Start,
            &state.conn,
        )
        .await
        {
            Ok(start) => start,
            Err(e) => {
                let message = format!(
                    "Error while fetching start node for {}, {}: {}",
                    start_lat, start_lng, e
                );
                if want_json {
                    socket
                        .send(route_error_json(&message).into())
                        .await
                        .unwrap();
                } else {
                    let error_panel = RoutePanel::error(message);
                    socket
                        .send(error_panel.render().unwrap().into())
                        .await
                        .unwrap();
                }
                return;
            }
        };
        let end = match Edge::find_closest_road_point(
            &end_lng,
            &end_lat,
            RoutePointRole::End,
            &state.conn,
        )
        .await
        {
            Ok(end) => end,
            Err(e) => {
                let message = format!(
                    "Error while fetching end node for {}, {}: {}",
                    end_lat, end_lng, e
                );
                if want_json {
                    socket
                        .send(route_error_json(&message).into())
                        .await
                        .unwrap();
                } else {
                    let error_panel = RoutePanel::error(message);
                    socket
                        .send(error_panel.render().unwrap().into())
                        .await
                        .unwrap();
                }
                return;
            }
        };
        // Départ et arrivée projetés sur la route la plus proche : on ne relie
        // pas le point cliqué au nœud le plus proche, qui peut se trouver dans
        // une ruelle voisine ou à l'autre bout d'un tronçon. Si les deux points
        // sont sur le même tronçon, le trajet direct est suffisant (et évite de
        // passer par les extrémités, voire de faire le tour du bloc sur un sens
        // unique).
        let (points, points_rapide) = match direct_route_points(&start, &end) {
            Some(direct) => (direct.clone(), direct),
            None => {
                let (mut safe, mut fast) = join!(
                    Edge::a_star_bidirectional(
                        start.node_id,
                        end.node_id,
                        get_h_moyen(),
                        &state.conn,
                        Some(&mut socket),
                        allow_ferry,
                    ),
                    Edge::a_star_bidirectional(
                        start.node_id,
                        end.node_id,
                        get_h_rapid(),
                        &state.conn,
                        None,
                        allow_ferry,
                    )
                );

                if safe.len() == 0 {
                    let message = format!("No route found from {start:?} to {end:?}");
                    if want_json {
                        socket
                            .send(route_error_json(&message).into())
                            .await
                            .unwrap();
                    } else {
                        let error_panel = RoutePanel::error(message);
                        socket
                            .send(error_panel.render().unwrap().into())
                            .await
                            .unwrap();
                    }
                    return;
                }

                safe.insert(0, start.to_point());
                safe.push(end.to_point());
                fast.insert(0, start.to_point());
                fast.push(end.to_point());
                (safe, fast)
            }
        };

        let edges_coordinate_safe: Vec<(f64, f64)> =
            points.iter().map(|point| (point.lng, point.lat)).collect();
        let edges_coordinate_fast: Vec<(f64, f64)> = points_rapide
            .iter()
            .map(|point| (point.lng, point.lat))
            .collect();
        let names_safe: Vec<Option<String>> =
            points.iter().map(|point| point.name.clone()).collect();
        let names_fast: Vec<Option<String>> =
            points_rapide.iter().map(|point| point.name.clone()).collect();
        let ferry = points.iter().any(|point| point.ferry);
        if want_json {
            let safe_points: Vec<(f64, f64)> = points.iter().map(|p| (p.lng, p.lat)).collect();
            let fast_points: Vec<(f64, f64)> =
                points_rapide.iter().map(|p| (p.lng, p.lat)).collect();
            let payload = route_panel_json(
                &safe_points,
                &fast_points,
                &names_safe,
                &names_fast,
                ferry,
            );
            socket.send(payload.into()).await.unwrap();
        } else {
            let names_json = serde_json::to_string(&[names_safe, names_fast])
                .unwrap_or_else(|e| format!("Error serializing names: {}", e));
            // HTML-encode the JSON so quotes don't break the HTML attribute.
            let names_html = names_json
                .replace('&', "&amp;")
                .replace('"', "&quot;")
                .replace('\'', "&#39;")
                .replace('<', "&lt;")
                .replace('>', "&gt;");
            let panel = RoutePanel {
                coordinates: serde_json::to_string(&[edges_coordinate_safe, edges_coordinate_fast])
                    .unwrap_or_else(|e| format!("Error serializing edges: {}", e)),
                names: names_html,
                error: "".to_string(),
                ferry,
            }
            .render()
            .unwrap();
            socket.send(panel.into()).await.unwrap();
        }
    })
}

#[debug_handler]
pub async fn recalculate_route(
    ws: WebSocketUpgrade,
    State(state): State<VeloinfoState>,
    Path((route, start_lng, start_lat, end_lng, end_lat)): Path<(
        String,
        f64,
        f64,
        f64,
        f64,
    )>,
    route_params: Query<RouteParams>,
) -> Response {
    ws.on_upgrade(async move |mut socket| {
        let allow_ferry = route_params.allow_ferry.unwrap_or(true);
        let state = state.clone();
        let start = match Edge::find_closest_road_point(
            &start_lng,
            &start_lat,
            RoutePointRole::Start,
            &state.conn,
        )
        .await
        {
            Ok(start) => start,
            Err(e) => {
                let error_panel = format!(
                    "Error while fetching start node for {}, {}: {}",
                    start_lng, start_lat, e
                );
                socket.send(error_panel.into()).await.unwrap();
                return;
            }
        };
        let end = match Edge::find_closest_road_point(
            &end_lng,
            &end_lat,
            RoutePointRole::End,
            &state.conn,
        )
        .await
        {
            Ok(end) => end,
            Err(e) => {
                let error_panel = format!(
                    "Error while fetching end node for {}, {}: {}",
                    end_lng, end_lat, e
                );
                socket.send(error_panel.into()).await.unwrap();
                return;
            }
        };
        // Départ et arrivée projetés sur la route la plus proche (voir
        // find_closest_road_point). Même tronçon : trajet direct.
        let points = match direct_route_points(&start, &end) {
            Some(direct) => direct,
            None => {
                let mut points = match route.as_str() {
                    "safe" => Edge::a_star_bidirectional(
                        start.node_id,
                        end.node_id,
                        get_h_moyen(),
                        &state.conn,
                        None,
                        allow_ferry,
                    ),
                    "fast" => Edge::a_star_bidirectional(
                        start.node_id,
                        end.node_id,
                        get_h_rapid(),
                        &state.conn,
                        None,
                        allow_ferry,
                    ),
                    _ => {
                        let error_panel = format!("Invalid route type: {}", route);
                        socket.send(error_panel.into()).await.unwrap();
                        return;
                    }
                }
                .await;

                if points.len() == 0 {
                    let error_panel =
                        RoutePanel::error(format!("No route found from {start:?} to {end:?}"));
                    socket
                        .send(error_panel.render().unwrap().into())
                        .await
                        .unwrap();
                    return;
                }

                points.insert(0, start.to_point());
                points.push(end.to_point());
                points
            }
        };
        let edges_coordinate: Vec<(f64, f64)> =
            points.iter().map(|point| (point.lng, point.lat)).collect();
        let names: Vec<Option<String>> =
            points.iter().map(|point| point.name.clone()).collect();
        let json = match serde_json::to_string(&serde_json::json!({
            "coordinates": edges_coordinate,
            "names": names,
        })) {
            Ok(json) => json,
            Err(e) => {
                socket
                    .send(format!("Error serializing edges: {}", e).into())
                    .await
                    .unwrap();
                return;
            }
        };
        socket
            .send(json.into())
            .await
            .unwrap();
    })
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn payload_json_contient_les_deux_itineraires_et_les_noms() {
        let json = route_panel_json(
            &[(-73.6, 45.5), (-73.55, 45.52)],
            &[(-73.6, 45.5), (-73.5, 45.53)],
            &[Some("Rue A".into()), None],
            &[None, Some("Rue B".into())],
            true,
        );
        let value: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(value["coordinates"].as_array().unwrap().len(), 2);
        assert_eq!(value["coordinates"][0].as_array().unwrap().len(), 2);
        assert_eq!(value["names"][0][0], "Rue A");
        assert_eq!(value["names"][1][1], "Rue B");
        assert_eq!(value["ferry"], true);
        assert_eq!(value["error"], "");
    }

    #[test]
    fn payload_json_erreur_est_compatible_client() {
        let value: serde_json::Value = serde_json::from_str(&route_error_json("boom")).unwrap();
        assert_eq!(value["error"], "boom");
        assert_eq!(value["coordinates"].as_array().unwrap().len(), 0);
        assert_eq!(value["names"].as_array().unwrap().len(), 2);
    }
}
