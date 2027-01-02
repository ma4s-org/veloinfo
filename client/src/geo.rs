//! Géométrie et logique de suivi d'itinéraire (pur Rust, testable nativement).

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LngLat {
    pub lng: f64,
    pub lat: f64,
}

impl LngLat {
    pub fn new(lng: f64, lat: f64) -> Self {
        Self { lng, lat }
    }
}

pub type Coord = [f64; 2]; // [lng, lat]

/// Distance great-circle (Haversine) en kilomètres.
pub fn calculate_distance(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const R: f64 = 6371.0;
    let p1 = lat1 * PI / 180.0;
    let p2 = lat2 * PI / 180.0;
    let dp = (lat2 - lat1) * PI / 180.0;
    let dl = (lon2 - lon1) * PI / 180.0;
    let a = (dp / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dl / 2.0).sin().powi(2);
    let c = 2.0 * a.sqrt().atan2((1.0 - a).sqrt());
    R * c
}

/// Cap initial de (lon1, lat1) vers (lon2, lat2), en degrés [0, 360).
pub fn calculate_bearing(lon1: f64, lat1: f64, lon2: f64, lat2: f64) -> f64 {
    let lon1 = lon1 * PI / 180.0;
    let lat1 = lat1 * PI / 180.0;
    let lon2 = lon2 * PI / 180.0;
    let lat2 = lat2 * PI / 180.0;
    let y = (lon2 - lon1).sin() * lat2.cos();
    let x = lat1.cos() * lat2.sin() - lat1.sin() * lat2.cos() * (lon2 - lon1).cos();
    let bearing = y.atan2(x) * 180.0 / PI;
    (bearing + 360.0) % 360.0
}

/// Longueur totale d'une polyligne en km à partir de `index`.
pub fn calculate_total_distance(coordinates: &[Coord], index: usize) -> f64 {
    if coordinates.len() < 2 || index >= coordinates.len() {
        return 0.0;
    }
    (index..coordinates.len() - 1)
        .map(|i| {
            calculate_distance(
                coordinates[i][1],
                coordinates[i][0],
                coordinates[i + 1][1],
                coordinates[i + 1][0],
            )
        })
        .sum()
}

/// Paramètre t de la projection orthogonale de (px,py) sur [A,B],
/// dans un repère local approximé en km.
pub fn project_on_segment(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let lat_rad = py * PI / 180.0;
    let cos_lat = lat_rad.cos();
    let km_per_deg_lng = 111.32 * cos_lat;
    let km_per_deg_lat = 110.574;
    let pxk = px * km_per_deg_lng;
    let pyk = py * km_per_deg_lat;
    let axk = ax * km_per_deg_lng;
    let ayk = ay * km_per_deg_lat;
    let bxk = bx * km_per_deg_lng;
    let byk = by * km_per_deg_lat;
    let abx = bxk - axk;
    let aby = byk - ayk;
    let ab_len_sq = abx * abx + aby * aby;
    if ab_len_sq == 0.0 {
        return 1.0;
    }
    let apx = pxk - axk;
    let apy = pyk - ayk;
    (apx * abx + apy * aby) / ab_len_sq
}

/// Distance (km) du point au segment [A,B], projection clampée [0,1].
pub fn distance_to_segment(px: f64, py: f64, ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let lat_rad = py * PI / 180.0;
    let cos_lat = lat_rad.cos();
    let km_per_deg_lng = 111.32 * cos_lat;
    let km_per_deg_lat = 110.574;
    let pxk = px * km_per_deg_lng;
    let pyk = py * km_per_deg_lat;
    let axk = ax * km_per_deg_lng;
    let ayk = ay * km_per_deg_lat;
    let bxk = bx * km_per_deg_lng;
    let byk = by * km_per_deg_lat;
    let abx = bxk - axk;
    let aby = byk - ayk;
    let ab_len_sq = abx * abx + aby * aby;
    if ab_len_sq == 0.0 {
        let dx = pxk - axk;
        let dy = pyk - ayk;
        return (dx * dx + dy * dy).sqrt();
    }
    let apx = pxk - axk;
    let apy = pyk - ayk;
    let t = ((apx * abx + apy * aby) / ab_len_sq).clamp(0.0, 1.0);
    let projx = axk + t * abx;
    let projy = ayk + t * aby;
    let dx = pxk - projx;
    let dy = pyk - projy;
    (dx * dx + dy * dy).sqrt()
}

#[derive(Clone, Copy, Debug)]
pub struct RouteDistance {
    pub distance: f64,
    pub best_index: Option<usize>,
}

/// Distance à l'itinéraire en scrutant une fenêtre de segments autour de
/// `last_passed_vertex_index`.
pub fn distance_to_route(
    lng: f64,
    lat: f64,
    coords: &[Coord],
    last_passed_vertex_index: usize,
    back: usize,
    forward: usize,
) -> RouteDistance {
    if coords.is_empty() {
        return RouteDistance {
            distance: f64::INFINITY,
            best_index: None,
        };
    }
    if coords.len() == 1 {
        return RouteDistance {
            distance: calculate_distance(lat, lng, coords[0][1], coords[0][0]),
            best_index: None,
        };
    }
    let start_seg = last_passed_vertex_index.saturating_sub(back);
    let end_seg = (coords.len() - 2).min(last_passed_vertex_index + forward);
    let mut min_distance = f64::INFINITY;
    let mut best_index = None;
    for i in start_seg..=end_seg {
        let d = distance_to_segment(
            lng,
            lat,
            coords[i][0],
            coords[i][1],
            coords[i + 1][0],
            coords[i + 1][1],
        );
        if d < min_distance {
            min_distance = d;
            best_index = Some(i);
        }
    }
    if min_distance == f64::INFINITY {
        return RouteDistance {
            distance: calculate_distance(lat, lng, coords[0][1], coords[0][0]),
            best_index: None,
        };
    }
    RouteDistance {
        distance: min_distance,
        best_index,
    }
}

/// Projection clampée sur le segment le plus proche autour de l'index courant.
pub fn project_on_route(
    lng: f64,
    lat: f64,
    coords: &[Coord],
    last_passed_vertex_index: usize,
) -> LngLat {
    if coords.is_empty() {
        return LngLat::new(lng, lat);
    }
    if coords.len() == 1 {
        return LngLat::new(coords[0][0], coords[0][1]);
    }
    let mut best_seg = last_passed_vertex_index.min(coords.len() - 2);
    let mut min_dist = f64::INFINITY;
    let start_seg = last_passed_vertex_index.saturating_sub(1);
    let end_seg = (coords.len() - 2).min(last_passed_vertex_index + 1);
    for i in start_seg..=end_seg {
        let d = distance_to_segment(
            lng,
            lat,
            coords[i][0],
            coords[i][1],
            coords[i + 1][0],
            coords[i + 1][1],
        );
        if d < min_dist {
            min_dist = d;
            best_seg = i;
        }
    }
    let a = coords[best_seg];
    let b = coords[best_seg + 1];
    let cos_lat = (lat * PI / 180.0).cos();
    let km_per_deg_lng = 111.32 * cos_lat;
    let km_per_deg_lat = 110.574;
    let pxk = lng * km_per_deg_lng;
    let pyk = lat * km_per_deg_lat;
    let axk = a[0] * km_per_deg_lng;
    let ayk = a[1] * km_per_deg_lat;
    let bxk = b[0] * km_per_deg_lng;
    let byk = b[1] * km_per_deg_lat;
    let abx = bxk - axk;
    let aby = byk - ayk;
    let ab_len_sq = abx * abx + aby * aby;
    if ab_len_sq == 0.0 {
        return LngLat::new(a[0], a[1]);
    }
    let apx = pxk - axk;
    let apy = pyk - ayk;
    let t = ((apx * abx + apy * aby) / ab_len_sq).clamp(0.0, 1.0);
    let proj_lng_k = axk + t * abx;
    let proj_lat_k = ayk + t * aby;
    LngLat::new(proj_lng_k / km_per_deg_lng, proj_lat_k / km_per_deg_lat)
}

/// État pur du suivi d'itinéraire (portage de FollowPanel).
#[derive(Clone, Debug, Default)]
pub struct FollowTracker {
    pub last_passed_vertex: Option<usize>,
    pub spoken_turn_indices: Vec<usize>,
    pub last_spoken_turn_index: Option<usize>,
}

impl FollowTracker {
    pub fn find_last_passed_vertex(
        &mut self,
        longitude: f64,
        latitude: f64,
        coordinates: &[Coord],
    ) -> usize {
        if coordinates.is_empty() {
            return 0;
        }
        let mut current_index = self.last_passed_vertex.unwrap_or(0);
        while current_index < coordinates.len() - 1 {
            let t = project_on_segment(
                longitude,
                latitude,
                coordinates[current_index][0],
                coordinates[current_index][1],
                coordinates[current_index + 1][0],
                coordinates[current_index + 1][1],
            );
            let dist_to_next_km = calculate_distance(
                latitude,
                longitude,
                coordinates[current_index + 1][1],
                coordinates[current_index + 1][0],
            );
            if t >= 1.0 || dist_to_next_km < 0.015 {
                current_index += 1;
            } else {
                break;
            }
        }
        self.last_passed_vertex = Some(current_index);
        current_index
    }

    /// Calcule l'index cible du cap (point à ≥50 m devant, sinon fin de route).
    /// Retourne (bearing, target_index, use_segment_bearing).
    pub fn bearing_target(
        latitude: f64,
        longitude: f64,
        coordinates: &[Coord],
        start_index: usize,
    ) -> Option<(f64, usize, bool)> {
        if coordinates.is_empty() {
            return None;
        }
        let mut search_start = start_index + 1;
        if search_start < coordinates.len().saturating_sub(1) {
            let next_bearing = calculate_bearing(
                longitude,
                latitude,
                coordinates[search_start][0],
                coordinates[search_start][1],
            );
            let following_bearing = calculate_bearing(
                coordinates[search_start][0],
                coordinates[search_start][1],
                coordinates[search_start + 1][0],
                coordinates[search_start + 1][1],
            );
            let mut diff = following_bearing - next_bearing;
            if diff > 180.0 {
                diff -= 360.0;
            }
            if diff < -180.0 {
                diff += 360.0;
            }
            if diff.abs() > 135.0 {
                search_start += 1;
            }
        }
        let target = coordinates
            .iter()
            .enumerate()
            .skip(search_start)
            .find(|(_, coord)| {
                calculate_distance(latitude, longitude, coord[1], coord[0]) >= 0.05
            })
            .map(|(i, _)| i);
        let (target_index, use_segment_bearing) = match target {
            Some(i) => (i, false),
            None => (coordinates.len() - 1, true),
        };
        let bearing = if use_segment_bearing {
            let p1 = coordinates[target_index.saturating_sub(1)];
            let p2 = coordinates[target_index];
            calculate_bearing(p1[0], p1[1], p2[0], p2[1])
        } else {
            let target_coord = coordinates[target_index];
            calculate_bearing(longitude, latitude, target_coord[0], target_coord[1])
        };
        Some((bearing, target_index, use_segment_bearing))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TurnDirection {
    Left,
    Right,
    Straight,
    UturnLeft,
    UturnRight,
}

impl TurnDirection {
    pub fn arrow(self) -> &'static str {
        match self {
            TurnDirection::Left => "←",
            TurnDirection::Right => "→",
            TurnDirection::Straight => "↑",
            TurnDirection::UturnLeft => "⤺",
            TurnDirection::UturnRight => "⤻",
        }
    }

    pub fn phrase(self) -> &'static str {
        match self {
            TurnDirection::Left => "Tournez à gauche",
            TurnDirection::Right => "Tournez à droite",
            TurnDirection::Straight => "Continuez tout droit",
            TurnDirection::UturnLeft => "Demi-tour à gauche",
            TurnDirection::UturnRight => "Demi-tour à droite",
        }
    }
}

pub fn get_turn_direction(coords: &[Coord], turn_index: usize) -> TurnDirection {
    if turn_index < 1 || turn_index >= coords.len() {
        return TurnDirection::Straight;
    }
    let look_back = 2.min(turn_index);
    let bearing_before = calculate_bearing(
        coords[turn_index - look_back][0],
        coords[turn_index - look_back][1],
        coords[turn_index - 1][0],
        coords[turn_index - 1][1],
    );
    let look_forward = 2.min(coords.len() - turn_index);
    let bearing_after = calculate_bearing(
        coords[turn_index - 1][0],
        coords[turn_index - 1][1],
        coords[turn_index + look_forward - 1][0],
        coords[turn_index + look_forward - 1][1],
    );
    let mut diff = bearing_after - bearing_before;
    if diff > 180.0 {
        diff -= 360.0;
    }
    if diff < -180.0 {
        diff += 360.0;
    }
    if diff.abs() < 30.0 {
        TurnDirection::Straight
    } else if diff < -135.0 {
        TurnDirection::UturnLeft
    } else if diff < -30.0 {
        TurnDirection::Left
    } else if diff < 135.0 {
        TurnDirection::Right
    } else {
        TurnDirection::UturnRight
    }
}

/// Crée un polygone GeoJSON (avec extrémités arrondies) autour du segment.
pub fn create_buffer_polygon(
    lng1: f64,
    lat1: f64,
    lng2: f64,
    lat2: f64,
    buffer_meters: f64,
    is_circle: bool,
) -> serde_json::Value {
    let avg_lat = (lat1 + lat2) / 2.0;
    let lat_deg = buffer_meters / 111320.0;
    let lng_deg = buffer_meters / (111320.0 * (avg_lat * PI / 180.0).cos());
    if is_circle {
        let points = 32;
        let mut coords = Vec::with_capacity(points + 1);
        for i in 0..points {
            let angle = 2.0 * PI * i as f64 / points as f64;
            coords.push(serde_json::json!([
                lng1 + lng_deg * angle.cos(),
                lat1 + lat_deg * angle.sin()
            ]));
        }
        coords.push(coords[0].clone());
        return serde_json::json!({ "type": "Polygon", "coordinates": [coords] });
    }
    let dx = lng2 - lng1;
    let dy = lat2 - lat1;
    let length = (dx * dx + dy * dy).sqrt();
    if length == 0.0 {
        return create_buffer_polygon(lng1, lat1, lng2, lat2, buffer_meters, true);
    }
    let dir_x = dx / length;
    let dir_y = dy / length;
    let perp_x = -dy / length;
    let perp_y = dx / length;
    let arc_points = 8;
    let mut coords: Vec<serde_json::Value> = Vec::new();
    coords.push(serde_json::json!([lng1 + perp_x * lng_deg, lat1 + perp_y * lat_deg]));
    coords.push(serde_json::json!([lng2 + perp_x * lng_deg, lat2 + perp_y * lat_deg]));
    for i in 1..arc_points {
        let angle = PI * i as f64 / arc_points as f64;
        coords.push(serde_json::json!([
            lng2 + lng_deg * angle.cos() * perp_x + lng_deg * angle.sin() * dir_x,
            lat2 + lat_deg * angle.cos() * perp_y + lat_deg * angle.sin() * dir_y
        ]));
    }
    coords.push(serde_json::json!([lng2 - perp_x * lng_deg, lat2 - perp_y * lat_deg]));
    coords.push(serde_json::json!([lng1 - perp_x * lng_deg, lat1 - perp_y * lat_deg]));
    for i in 1..arc_points {
        let angle = PI * i as f64 / arc_points as f64;
        coords.push(serde_json::json!([
            lng1 - lng_deg * angle.cos() * perp_x - lng_deg * angle.sin() * dir_x,
            lat1 - lat_deg * angle.cos() * perp_y - lat_deg * angle.sin() * dir_y
        ]));
    }
    coords.push(coords[0].clone());
    serde_json::json!({ "type": "Polygon", "coordinates": [coords] })
}

/// Bounds [[min_lng, min_lat], [max_lng, max_lat]] d'une liste de coordonnées.
pub fn bounds_for_coords(coords: &[Coord]) -> Option<[[f64; 2]; 2]> {
    let mut min_lng = f64::INFINITY;
    let mut min_lat = f64::INFINITY;
    let mut max_lng = f64::NEG_INFINITY;
    let mut max_lat = f64::NEG_INFINITY;
    for c in coords {
        if c[0] < min_lng {
            min_lng = c[0];
        }
        if c[1] < min_lat {
            min_lat = c[1];
        }
        if c[0] > max_lng {
            max_lng = c[0];
        }
        if c[1] > max_lat {
            max_lat = c[1];
        }
    }
    if min_lng.is_finite() {
        Some([[min_lng, min_lat], [max_lng, max_lat]])
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64, eps: f64) {
        assert!((a - b).abs() <= eps, "{a} != {b} (±{eps})");
    }

    #[test]
    fn distance_haversine_100m_nord() {
        let d = calculate_distance(0.0, 0.0, 0.001, 0.0);
        approx(d, 0.111195, 0.001);
    }

    #[test]
    fn distance_totale_et_cache_par_index() {
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [0.001, 0.001]];
        let total = calculate_total_distance(&coords, 0);
        assert!(total > 0.22 && total < 0.23);
        let from_1 = calculate_total_distance(&coords, 1);
        assert!(from_1 > 0.11 && from_1 < 0.12);
        assert_eq!(calculate_total_distance(&[], 0), 0.0);
        assert_eq!(calculate_total_distance(&coords, 99), 0.0);
    }

    #[test]
    fn cap_nord_est_sud_ouest() {
        approx(calculate_bearing(0.0, 0.0, 0.0, 1.0), 0.0, 0.01);
        approx(calculate_bearing(0.0, 0.0, 1.0, 0.0), 90.0, 0.01);
        approx(calculate_bearing(0.0, 1.0, 0.0, 0.0), 180.0, 0.01);
        approx(calculate_bearing(1.0, 0.0, 0.0, 0.0), 270.0, 0.01);
    }

    #[test]
    fn distance_au_segment_projection_clamp() {
        // segment horizontal de ~111m
        let d_mid = distance_to_segment(0.0005, 0.0001, 0.0, 0.0, 0.001, 0.0);
        approx(d_mid * 1000.0, 11.1, 1.0);
        // au-delà de l'extrémité : distance au point A et non à la droite
        let d_end = distance_to_segment(0.002, 0.0, 0.0, 0.0, 0.001, 0.0);
        assert!(d_end > 0.1);
        // segment dégénéré
        let d_same = distance_to_segment(0.001, 0.0, 0.0, 0.0, 0.0, 0.0);
        assert!(d_same > 0.1);
    }

    #[test]
    fn suivi_sur_itineraire_virage_90() {
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [0.001, 0.001]];
        let mut tracker = FollowTracker::default();
        let steps = [
            (0.0, 0.0005),
            (0.0, 0.0009),
            (0.0, 0.001),
            (0.0001, 0.001),
            (0.0005, 0.001),
            (0.001, 0.001),
        ];
        for (lng, lat) in steps {
            let idx = tracker.find_last_passed_vertex(lng, lat, &coords);
            let r = distance_to_route(lng, lat, &coords, idx, 2, 2);
            assert!(r.distance <= 0.05, "hors route à ({lng},{lat}): {}", r.distance);
        }
    }

    #[test]
    fn vertex_en_retard_detecte_et_auto_avance() {
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [0.001, 0.001]];
        let r = distance_to_route(0.0002, 0.001, &coords, 0, 2, 2);
        assert!(r.distance <= 0.05);
        assert_eq!(r.best_index, Some(1));
    }

    #[test]
    fn vraiment_hors_route_detecte() {
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [0.001, 0.001]];
        let r = distance_to_route(0.0005, 0.00172, &coords, 1, 2, 2);
        assert!(r.distance > 0.05);
    }

    #[test]
    fn fenetre_elargie_evite_faux_recalcul_epingle() {
        let epingle = vec![
            [0.0, 0.0],
            [0.0, 0.0002],
            [0.0, 0.0004],
            [0.0, 0.0006],
            [0.0, 0.0008],
            [0.0, 0.001],
            [0.0003, 0.001],
            [0.0006, 0.001],
        ];
        let pos_lng = 0.00045;
        let pos_lat = 0.00127;
        let narrow = distance_to_route(pos_lng, pos_lat, &epingle, 0, 2, 2);
        assert!(narrow.distance > 0.05, "la fenêtre étroite doit déclencher");
        let wide = distance_to_route(pos_lng, pos_lat, &epingle, 0, 3, 10);
        assert!(wide.distance <= 0.05);
        assert_eq!(wide.best_index, Some(6));
        let off = distance_to_route(0.0012, 0.001, &epingle, 0, 3, 10);
        assert!(off.distance > 0.05);
    }

    #[test]
    fn suivi_ne_recule_jamais_et_ne_stagne_pas_au_virage() {
        let coords = vec![
            [2.0, 49.0],
            [2.0, 49.001],
            [2.0, 49.002],
            [2.0, 49.003],
            [2.001, 49.003],
            [2.002, 49.003],
            [2.003, 49.003],
        ];
        let mut tracker = FollowTracker::default();
        let steps = [
            (2.0, 49.0005),
            (2.0, 49.0015),
            (2.0, 49.0025),
            (2.0, 49.0030),
            (2.0005, 49.003),
            (2.0015, 49.003),
            (2.0025, 49.003),
        ];
        let mut previous = 0;
        for (lng, lat) in steps {
            let idx = tracker.find_last_passed_vertex(lng, lat, &coords);
            assert!(idx >= previous, "l'index a reculé: {previous} -> {idx}");
            previous = idx;
        }
        assert_eq!(previous, 5);
    }

    #[test]
    fn cap_pointe_vers_l_avant_et_reste_a_l_est_en_fin() {
        let coords = vec![
            [2.0, 49.0],
            [2.0, 49.001],
            [2.0, 49.002],
            [2.0, 49.003],
            [2.001, 49.003],
            [2.002, 49.003],
            [2.003, 49.003],
        ];
        // fin dépassée : conserve le cap du dernier segment (~est)
        let (bearing, target, segment) =
            FollowTracker::bearing_target(49.0035, 2.0035, &coords, 6).unwrap();
        assert!(segment);
        assert_eq!(target, 6);
        assert!(bearing > 45.0 && bearing < 135.0);
        // avant le virage : pointe vers le nord
        let (bearing, target, _) =
            FollowTracker::bearing_target(49.0015, 2.0, &coords, 1).unwrap();
        assert!(target > 1);
        assert!(bearing < 45.0 || bearing > 315.0);
        // après le virage : pointe vers l'est
        let (bearing, target, _) =
            FollowTracker::bearing_target(49.003, 2.0002, &coords, 3).unwrap();
        assert!(target > 3);
        assert!(bearing > 45.0 && bearing < 135.0);
    }

    #[test]
    fn projection_sur_itineraire_au_virage() {
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [0.001, 0.001]];
        let p = project_on_route(0.0004, 0.00102, &coords, 1);
        approx(p.lat, 0.001, 0.00005);
        assert!(p.lng > 0.0003 && p.lng < 0.0005);
    }

    #[test]
    fn directions_de_virage() {
        // nord puis est = droite
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [0.001, 0.001]];
        assert_eq!(get_turn_direction(&coords, 1), TurnDirection::Right);
        assert_eq!(TurnDirection::Right.arrow(), "→");
        // nord puis ouest = gauche
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [-0.001, 0.001]];
        assert_eq!(get_turn_direction(&coords, 1), TurnDirection::Left);
        // tout droit
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [0.0, 0.002]];
        assert_eq!(get_turn_direction(&coords, 1), TurnDirection::Straight);
    }

    #[test]
    fn buffer_polygone_cercle_et_segment_fermes() {
        let circle = create_buffer_polygon(0.0, 0.0, 0.0, 0.0, 10.0, true);
        let ring = circle["coordinates"][0].as_array().unwrap();
        assert_eq!(ring.len(), 33);
        assert_eq!(ring.first(), ring.last());
        let poly = create_buffer_polygon(-73.57, 45.52, -73.56, 45.52, 10.0, false);
        let ring = poly["coordinates"][0].as_array().unwrap();
        assert_eq!(ring.first(), ring.last());
        assert!(ring.len() > 10);
        for p in ring {
            let coord = p.as_array().unwrap();
            assert!((coord[0].as_f64().unwrap() + 73.565).abs() < 0.01);
            assert!((coord[1].as_f64().unwrap() - 45.52).abs() < 0.001);
        }
    }

    #[test]
    fn bounds_d_une_polyligne() {
        let b = bounds_for_coords(&[[1.0, 2.0], [3.0, 4.0], [-1.0, 0.0]]).unwrap();
        assert_eq!(b, [[-1.0, 0.0], [3.0, 4.0]]);
        assert!(bounds_for_coords(&[]).is_none());
    }
    #[test]
    fn progression_dense_virage_90_sans_stagnation() {
        let coords = vec![
            [2.0, 49.0],
            [2.0, 49.00009],
            [2.0, 49.00018],
            [2.0, 49.00027],
            [2.0, 49.00036],
            [2.00012, 49.00036],
            [2.00024, 49.00036],
            [2.00036, 49.00036],
            [2.00048, 49.00036],
            [2.00060, 49.00036],
            [2.00072, 49.00036],
        ];
        let meters_to_lng = 1.0 / (111320.0 * (49.0_f64 * PI / 180.0).cos());
        let mut tracker = FollowTracker::default();
        let steps = vec![
            (2.0, 49.0),
            (2.0, 49.00009),
            (2.0, 49.00018),
            (2.0, 49.00027),
            (2.0, 49.00036),
            (2.0 + 5.0 * meters_to_lng, 49.00036),
            (2.0 + 10.0 * meters_to_lng, 49.00036),
            (2.0 + 15.0 * meters_to_lng, 49.00036),
            (2.0 + 25.0 * meters_to_lng, 49.00036),
            (2.0 + 35.0 * meters_to_lng, 49.00036),
            (2.0 + 50.0 * meters_to_lng, 49.00036),
        ];
        let mut prev = 0;
        for (lng, lat) in steps {
            let idx = tracker.find_last_passed_vertex(lng, lat, &coords);
            assert!(idx >= prev);
            prev = idx;
            let (bearing, target, _) = FollowTracker::bearing_target(lat, lng, &coords, idx).unwrap();
            assert!(target >= idx);
            if idx >= 4 {
                assert!(bearing >= 45.0 && bearing <= 135.0, "cap {bearing} après le virage");
            }
        }
        assert_eq!(prev, coords.len() - 1);
    }

    #[test]
    fn itineraire_le_caron_ruelle_galt_ne_regarde_pas_en_arriere() {
        let coords = vec![
            [-73.5800, 45.5200],
            [-73.5790, 45.5200],
            [-73.5790, 45.5195],
            [-73.5780, 45.5195],
            [-73.5770, 45.5195],
            [-73.5760, 45.5195],
        ];
        let mut tracker = FollowTracker::default();
        let steps = [
            (-73.5795, 45.5200, "Le Caron"),
            (-73.5790, 45.5200, "début ruelle"),
            (-73.5790, 45.5198, "ruelle"),
            (-73.5790, 45.5195, "Galt"),
            (-73.5785, 45.5195, "Galt 25m"),
            (-73.5780, 45.5195, "Galt 50m"),
            (-73.5775, 45.5195, "Galt 75m"),
        ];
        for (lng, lat, label) in steps {
            let idx = tracker.find_last_passed_vertex(lng, lat, &coords);
            let (bearing, target, _) = FollowTracker::bearing_target(lat, lng, &coords, idx).unwrap();
            assert!(target >= idx, "{label}: cible {target} < index {idx}");
            if label.starts_with("Galt") && label != "Galt" {
                assert!(bearing >= 45.0 && bearing <= 135.0, "{label}: cap {bearing}");
            }
        }
    }

    #[test]
    fn fin_d_itineraire_depassee_conserve_le_dernier_segment() {
        let coords = vec![
            [2.0, 49.0],
            [2.0, 49.001],
            [2.0, 49.002],
            [2.0, 49.003],
            [2.001, 49.003],
            [2.002, 49.003],
            [2.003, 49.003],
        ];
        let mut tracker = FollowTracker::default();
        for (lng, lat) in [(2.0025, 49.003), (2.003, 49.003), (2.0035, 49.003), (2.004, 49.003)] {
            let idx = tracker.find_last_passed_vertex(lng, lat, &coords);
            let (bearing, target, segment) = FollowTracker::bearing_target(lat, lng, &coords, idx).unwrap();
            assert_eq!(target, 6);
            assert!(segment || target > idx);
            assert!(bearing > 45.0 && bearing < 135.0);
        }
    }

    #[test]
    fn demi_tours_et_directions_exactes() {
        // nord puis sud = demi-tour
        let coords = vec![[0.0, 0.0], [0.0, 0.001], [0.0, 0.002], [0.0, 0.0], [0.0, -0.001]];
        let dir = get_turn_direction(&coords, 2);
        assert!(matches!(dir, TurnDirection::UturnLeft | TurnDirection::UturnRight));
        assert_eq!(TurnDirection::UturnLeft.phrase(), "Demi-tour à gauche");
        assert_eq!(TurnDirection::UturnRight.arrow(), "⤻");
        // segment précédent très court : le lissage sur 2 points reste stable
        let coords = vec![[0.0, 0.0], [0.0, 0.0001], [0.0, 0.002], [0.001, 0.002]];
        assert_eq!(get_turn_direction(&coords, 3), TurnDirection::Right);
    }

}
