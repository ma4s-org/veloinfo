use crate::db::edge::{
    Access, Bicycle, Cycleway, EdgePoint, Footway, Highway, Oneway, Route, Smoothness,
    SourceOrTarget, Surface, Tunnel,
};
use crate::db::utils::distance_meters;
use crate::utils::elevation;

pub trait H: Send {
    fn get_cost(&self, edge: &EdgePoint, allow_ferry: bool) -> f64;
    fn get_max_point(&self) -> i64;

    fn h(&self, start_point: &EdgePoint, goal: &EdgePoint) -> f64 {
        let (goal_lon, goal_lat) = if SourceOrTarget::Source == goal.direction {
            (goal.lon1, goal.lat1)
        } else {
            (goal.lon2, goal.lat2)
        };
        let (start_lon, start_lat) = if SourceOrTarget::Source == start_point.direction {
            (start_point.lon1, start_point.lat1)
        } else {
            (start_point.lon2, start_point.lat2)
        };
        let distance = distance_meters(start_lat, start_lon, goal_lat, goal_lon);

        distance * 1.041
    }
}

pub fn get_h_moyen() -> Box<dyn H> {
    Box::new(HMoyen {})
}

#[allow(dead_code)]
pub fn get_h_bigger_selection() -> Box<dyn H> {
    Box::new(HBiggerSelection {})
}

pub fn get_h_rapid() -> Box<dyn H> {
    Box::new(HRapid {})
}

pub struct HMoyen {}

impl H for HMoyen {
    fn get_max_point(&self) -> i64 {
        i64::MAX
    }

    fn get_cost(&self, edge: &EdgePoint, allow_ferry: bool) -> f64 {
        get_cost(FastOrSafe::Safe, edge, allow_ferry)
    }
}

#[allow(dead_code)]
pub struct HBiggerSelection {}

impl H for HBiggerSelection {
    fn get_cost(&self, edge: &EdgePoint, _allow_ferry: bool) -> f64 {
        let cost = if edge.highway == Some(Highway::Cycleway) {
            1.0
        } else if edge.cyclestreet {
            1.0
        } else if edge.cycleway == Some(Cycleway::Crossing) {
            1.0
        } else if has_cycleway_of_type(edge, &Cycleway::Track) {
            1.011
        } else if has_cycleway_of_type(edge, &Cycleway::Lane) {
            1.025
        } else if has_cycleway_of_type(edge, &Cycleway::SharedLane)
            || has_cycleway_of_type(edge, &Cycleway::ShareBusway)
        {
            1.12
        } else if edge.highway == Some(Highway::Unclassified) {
            1.08
        } else if edge.bicycle == Some(Bicycle::Designated) {
            1.043
        } else {
            10.0
        };

        cost
    }

    fn get_max_point(&self) -> i64 {
        10_000
    }
}

pub struct HRapid {}

impl H for HRapid {
    fn get_cost(&self, edge: &EdgePoint, allow_ferry: bool) -> f64 {
        get_cost(FastOrSafe::Fast, edge, allow_ferry)
    }

    fn get_max_point(&self) -> i64 {
        1000000000000000000
    }
}

enum FastOrSafe {
    Fast,
    Safe,
}

/// Vérifie si un type de cycleway est disponible dans la direction de voyage
/// Prend en compte: cycleway, cycleway_both, cycleway_left, cycleway_right
/// et les contraintes de sens (oneway)
fn has_cycleway_of_type(edge: &EdgePoint, cycleway_type: &Cycleway) -> bool {
    // cycleway s'applique toujours
    if edge.cycleway == Some(*cycleway_type) {
        return true;
    }

    // cycleway_both s'applique toujours
    if edge.cycleway_both == Some(*cycleway_type) {
        return true;
    }

    // cycleway_left: disponible si on voyage vers source OU si two-way
    if edge.cycleway_left == Some(*cycleway_type) {
        if SourceOrTarget::Source == edge.direction || edge.cycleway_left_oneway == Some(Oneway::No)
        {
            return true;
        }
    }

    // cycleway_right: disponible si on voyage vers target OU si two-way
    if edge.cycleway_right == Some(*cycleway_type) {
        if SourceOrTarget::Target == edge.direction
            || edge.cycleway_right_oneway == Some(Oneway::No)
        {
            return true;
        }
    }

    false
}

/// Vrai si l'edge porte un cycleway reconnu, quel que soit le côté.
///
/// Utile pour les rues piétonnes : même quand le `cycleway:right` ne s'applique
/// pas dans le sens de parcours, la rue reste cyclable dans l'autre sens au lieu
/// de retomber sur le coût par défaut très pénalisant des rues piétonnes.
fn has_any_cycleway(edge: &EdgePoint) -> bool {
    [edge.cycleway, edge.cycleway_left, edge.cycleway_right, edge.cycleway_both]
        .into_iter()
        .flatten()
        .any(|cycleway| cycleway != Cycleway::Snow)
}

fn get_cycleway_cost(edge: &EdgePoint) -> Option<f64> {
    // Déterminer le type de cycleway et son coefficient
    let coefficient = if edge.highway == Some(Highway::Cycleway) {
        1.0
    } else if edge.cyclestreet {
        // Une cyclestreet est presque aussi confortable qu'une piste cyclable :
        // le trafic motorisé y est limité et le vélo y est prioritaire.
        1.05
    } else if has_cycleway_of_type(edge, &Cycleway::Track) {
        1.0
    } else if has_cycleway_of_type(edge, &Cycleway::Lane) {
        1.2
    } else if has_cycleway_of_type(edge, &Cycleway::SharedLane) {
        1.3
    } else if has_cycleway_of_type(edge, &Cycleway::ShareBusway) {
        1.4
    } else {
        return None;
    };

    let mut base = 1.0;

    if edge.cycleway == Some(Cycleway::Crossing) {
        base += 0.6
    }

    // Conditions exclusives (une seule s'applique)
    if edge.surface == Some(Surface::FineGravel) || edge.surface == Some(Surface::Gravel) {
        base += 1.0;
    } else if edge.smoothness == Some(Smoothness::Bad) {
        base += 1.0;
    } else if edge.surface == Some(Surface::Sett) {
        base += 1.0;
    }

    Some(base * coefficient)
}

fn get_local_road_cost(edge: &EdgePoint) -> Option<f64> {
    // Vérifier si c'est un local road et obtenir le coefficient
    let coefficient = match edge.highway {
        Some(Highway::Residential) | Some(Highway::LivingStreet) => 1.0,
        Some(Highway::Unclassified) => 1.2,
        Some(Highway::Service) => 1.2,
        Some(Highway::Tertiary) => 1.3,
        Some(Highway::Secondary) | Some(Highway::SecondaryLink) => 1.5,
        Some(Highway::Primary) => 1.6,
        _ => return None,
    };

    let mut base = 2.2;

    // Conditions positives : exclusives (une seule s'applique)
    if edge.surface == Some(Surface::Sett)
        || edge.surface == Some(Surface::Cobblestone)
        || edge.surface == Some(Surface::UnhewnCobblestone)
    {
        base += 3.7;
    } else if edge.surface == Some(Surface::Chipseal) {
        base += 0.5;
    }

    // Conditions cumulables
    if edge.tunnel == Some(Tunnel::Yes) {
        base += 0.5;
    }
    if edge.lcn {
        base -= 0.2
    }
    if edge.bicycle == Some(Bicycle::Designated) {
        // Une voie explicitement désignée pour les vélos doit être nettement
        // plus attrayante qu'une route locale ordinaire (ex. Glen Path Hill).
        base -= 1.0;
    } else if edge.bicycle == Some(Bicycle::Yes) {
        base -= 0.2;
    }
    if edge.bicycle == Some(Bicycle::Dismount) {
        base += 1.0;
    }
    if edge.in_bicycle_route {
        base -= 0.2;
    }

    Some(base * coefficient)
}

fn get_cost(fast_or_safe: FastOrSafe, edge: &EdgePoint, allow_ferry: bool) -> f64 {
    // if the target is the source we are reverse of the edge
    if SourceOrTarget::Source == edge.direction
        && (edge.oneway == Some(Oneway::Yes)
            && edge.oneway_bicycle != Some(Oneway::No)
            && edge.cycleway_left_oneway != Some(Oneway::No)
            && edge.cycleway_right_oneway != Some(Oneway::No)
            || edge.cycleway_left == Some(Cycleway::Snow))
    {
        return 10000.0;
    }

    if edge.winter_service_no && edge.snow {
        return 10000.0;
    }

    if edge.bicycle == Some(Bicycle::No) {
        return 10000.0;
    }

    if edge.highway == Some(Highway::Proposed)
        || edge.abandoned
        || edge.highway == Some(Highway::Motorway)
        || edge.highway == Some(Highway::Construction)
    {
        return 10000.0;
    }

    if (edge.access == Some(Access::Private) || edge.informal)
        && edge.bicycle != Some(Bicycle::Yes)
        && edge.bicycle != Some(Bicycle::Designated)
    {
        return 10000.0;
    }

    // Pénaliser fortement les traversiers si allow_ferry=false
    if !allow_ferry && edge.route == Some(Route::Ferry) {
        return 10000.0;
    }

    // Un passage piéton non marqué (`footway=crossing` + `crossing=unmarked`)
    // ne doit pas être traversé, même en `bicycle=dismount`.
    if edge.footway_crossing_unmarked {
        return 10000.0;
    }

    let mut cost: f64 = if edge.highway == Some(Highway::Steps) {
        if edge.bicycle == Some(Bicycle::Yes) || edge.bicycle == Some(Bicycle::Designated) {
            15.0
        } else {
            return 10000.0;
        }
    } else if edge.highway == Some(Highway::Path) {
        if edge.bicycle == Some(Bicycle::Yes) || edge.bicycle == Some(Bicycle::Designated) {
            1.1
        } else if edge.bicycle == Some(Bicycle::Dismount)
            || edge.bicycle == Some(Bicycle::Discouraged)
        {
            2.5
        } else {
            10.0
        }
    } else if edge.bicycle == Some(Bicycle::Discouraged) {
        10.0
    } else if edge.routing_bicycle_use_sidepath {
        10.0
    } else if let Some(cycleway_cost) = get_cycleway_cost(edge) {
        cycleway_cost
    } else if edge.highway == Some(Highway::Footway) || edge.highway == Some(Highway::Pedestrian) {
        let pedestrian_with_cycleway =
            edge.highway == Some(Highway::Pedestrian) && has_any_cycleway(edge);
        if edge.bicycle == Some(Bicycle::Yes)
            || edge.bicycle == Some(Bicycle::Designated)
            || pedestrian_with_cycleway
        {
            if edge.footway == Some(Footway::Sidewalk) {
                2.5
            } else {
                1.4
            }
        } else if edge.bicycle == Some(Bicycle::Dismount) {
            if edge.tunnel == Some(Tunnel::Yes) || edge.footway == Some(Footway::Sidewalk) {
                20.0
            } else {
                if edge.bridge == Some(true) {
                    1.6
                } else {
                    6.
                }
            }
        } else if edge.footway == Some(Footway::Sidewalk) {
            15.0
        } else if edge.footway == Some(Footway::Crossing) {
            50.0
        } else {
            15.0
        }
    } else if let Some(local_cost) = get_local_road_cost(edge) {
        local_cost
    } else if edge.route == Some(Route::Ferry) {
        10.
    } else if edge.highway == Some(Highway::Trunk) {
        9.0
    } else if edge.highway.is_some() {
        10.0
    } else {
        20.0
    };

    if edge.access == Some(Access::Customers) {
        cost = cost + 5.0;
    }

    // Voie fermée à l'accès (ex. `access:conditional = no @ (Nov 02-Mar 31)`
    // réécrit en `access=no` lors de l'import) : on ne l'interdit pas totalement,
    // mais on la pénalise fortement pour que le routage cherche une alternative.
    if edge.access == Some(Access::No) && edge.bicycle != Some(Bicycle::Yes) {
        cost *= 100.0;
    }

    if edge.road_work {
        cost *= 10.0;
    }

    cost = match fast_or_safe {
        FastOrSafe::Fast => {
            cost = cost * elevation::get_edge_slope_cost(edge);
            1.0 + cost.log(20.0)
        }
        FastOrSafe::Safe => {
            let slope_cost = elevation::get_edge_slope_cost(edge);
            cost * slope_cost
        }
    };

    if edge.reported {
        cost * 10.0
    } else {
        cost
    }
}

#[cfg(test)]
mod tests {
    use crate::db::edge::{EdgePoint, SourceOrTarget};
    use crate::utils::cost::{get_cost, FastOrSafe};

    #[test]
    fn test_get_cost() {
        let edge = EdgePoint {
            direction: SourceOrTarget::Source,
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 20.0);
    }

    #[test]
    fn test_cyclestreet_is_almost_cycleway() {
        // Une cyclestreet n'est plus traitée comme une route locale : elle vaut
        // presque autant qu'une piste cyclable.
        let edge = EdgePoint {
            cyclestreet: true,
            highway: Some(crate::db::edge::Highway::Residential),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 1.05);
    }

    #[test]
    fn test_access_no_is_penalized() {
        let edge = EdgePoint {
            access: Some(crate::db::edge::Access::No),
            highway: Some(crate::db::edge::Highway::Cycleway),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 100.0);
    }

    #[test]
    fn test_access_private_is_forbidden() {
        let edge = EdgePoint {
            access: Some(crate::db::edge::Access::Private),
            highway: Some(crate::db::edge::Highway::Cycleway),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 10000.0);
    }

    #[test]
    fn test_access_private_with_bicycle_designated_is_allowed() {
        let edge = EdgePoint {
            access: Some(crate::db::edge::Access::Private),
            bicycle: Some(crate::db::edge::Bicycle::Designated),
            highway: Some(crate::db::edge::Highway::Service),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert!(cost < 10000.0);
    }

    #[test]
    fn test_designated_service_is_cheaper_than_regular_service() {
        let designated = EdgePoint {
            bicycle: Some(crate::db::edge::Bicycle::Designated),
            highway: Some(crate::db::edge::Highway::Service),
            ..EdgePoint::default()
        };
        let regular = EdgePoint {
            highway: Some(crate::db::edge::Highway::Service),
            ..EdgePoint::default()
        };
        assert!(
            get_cost(FastOrSafe::Safe, &designated, true)
                < get_cost(FastOrSafe::Safe, &regular, true)
        );
    }

    #[test]
    fn test_designated_path_is_cheaper_than_regular_path() {
        let designated = EdgePoint {
            bicycle: Some(crate::db::edge::Bicycle::Designated),
            highway: Some(crate::db::edge::Highway::Path),
            ..EdgePoint::default()
        };
        let regular = EdgePoint {
            highway: Some(crate::db::edge::Highway::Path),
            ..EdgePoint::default()
        };
        assert!(
            get_cost(FastOrSafe::Safe, &designated, true)
                < get_cost(FastOrSafe::Safe, &regular, true)
        );
    }

    #[test]
    fn test_unmarked_footway_crossing_forbidden_even_with_dismount() {
        let edge = EdgePoint {
            footway_crossing_unmarked: true,
            bicycle: Some(crate::db::edge::Bicycle::Dismount),
            highway: Some(crate::db::edge::Highway::Footway),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 10000.0);
    }

    #[test]
    fn test_marked_footway_crossing_with_dismount_stays_traversable() {
        // Seul un crossing non marqué est interdit ; un crossing marqué en
        // dismount conserve le coût normal du dismount.
        let edge = EdgePoint {
            footway: Some(crate::db::edge::Footway::Crossing),
            bicycle: Some(crate::db::edge::Bicycle::Dismount),
            highway: Some(crate::db::edge::Highway::Footway),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 6.0);
    }

    #[test]
    fn test_unmarked_footway_crossing_forbidden_without_dismount() {
        let edge = EdgePoint {
            footway_crossing_unmarked: true,
            highway: Some(crate::db::edge::Highway::Footway),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 10000.0);
    }

    #[test]
    fn test_marked_footway_crossing_keeps_penalty_without_dismount() {
        let edge = EdgePoint {
            footway: Some(crate::db::edge::Footway::Crossing),
            highway: Some(crate::db::edge::Highway::Footway),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 50.0);
    }

    #[test]
    fn test_pedestrian_with_shared_lane_cycleway_usable_both_ways() {
        let forward = EdgePoint {
            highway: Some(crate::db::edge::Highway::Pedestrian),
            cycleway_right: Some(crate::db::edge::Cycleway::SharedLane),
            direction: crate::db::edge::SourceOrTarget::Target,
            ..EdgePoint::default()
        };
        assert_eq!(get_cost(FastOrSafe::Safe, &forward, true), 1.3);

        let backward = EdgePoint {
            direction: crate::db::edge::SourceOrTarget::Source,
            ..forward
        };
        assert_eq!(get_cost(FastOrSafe::Safe, &backward, true), 1.4);
    }

    #[test]
    fn test_olmstead() {
        let edge = EdgePoint {
            bicycle: Some(crate::db::edge::Bicycle::Designated),
            highway: Some(crate::db::edge::Highway::Pedestrian),
            surface: Some(crate::db::edge::Surface::Gravel),
            ..EdgePoint::default()
        };
        let cost = get_cost(FastOrSafe::Safe, &edge, true);
        assert_eq!(cost, 1.1);
    }
}
