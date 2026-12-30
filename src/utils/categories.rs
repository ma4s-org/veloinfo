/// Catégories OSM connues, affichées dans le panneau de point et utilisées
/// pour la recherche par catégorie (ex. « Café » -> amenity=cafe).
///
/// Chaque entrée : (clé du tag OSM, valeur du tag OSM, libellé affiché).
pub const KNOWN_CATEGORIES: &[(&str, &str, &str)] = &[
    ("shop", "bicycle", "Atelier vélo"),
    ("shop", "supermarket", "Supermarché"),
    ("shop", "convenience", "Dépanneur"),
    ("shop", "bakery", "Boulangerie"),
    ("shop", "pastry", "Pâtisserie"),
    ("shop", "books", "Librairie"),
    ("shop", "clothes", "Magasin de vêtements"),
    ("shop", "hardware", "Quincaillerie"),
    ("shop", "outdoor", "Magasin de plein air"),
    ("shop", "sports", "Magasin de sport"),
    ("shop", "electronics", "Magasin d'électronique"),
    ("shop", "doityourself", "Magasin de bricolage"),
    ("amenity", "drinking_water", "Eau potable"),
    ("amenity", "bicycle_parking", "Parking vélo"),
    ("amenity", "bicycle_rental", "Location de vélos"),
    ("amenity", "bicycle_repair_station", "Station de réparation autonome"),
    ("amenity", "cafe", "Café"),
    ("amenity", "restaurant", "Restaurant"),
    ("amenity", "fast_food", "Restauration rapide"),
    ("amenity", "bar", "Bar"),
    ("amenity", "pub", "Bar"),
    ("amenity", "ice_cream", "Glacier"),
    ("amenity", "toilets", "Toilettes publiques"),
    ("amenity", "bench", "Banc"),
    ("amenity", "shelter", "Abri"),
    ("amenity", "fountain", "Fontaine"),
    ("amenity", "parking", "Stationnement"),
    ("amenity", "pharmacy", "Pharmacie"),
    ("amenity", "hospital", "Hôpital"),
    ("amenity", "clinic", "Clinique"),
    ("amenity", "doctors", "Clinique"),
    ("amenity", "dentist", "Dentiste"),
    ("amenity", "library", "Bibliothèque"),
    ("amenity", "school", "École"),
    ("amenity", "university", "Établissement d'enseignement"),
    ("amenity", "college", "Établissement d'enseignement"),
    ("amenity", "kindergarten", "Garderie"),
    ("amenity", "townhall", "Mairie"),
    ("amenity", "police", "Poste de police"),
    ("amenity", "fire_station", "Caserne de pompiers"),
    ("amenity", "post_office", "Bureau de poste"),
    ("amenity", "community_centre", "Maison de quartier"),
    ("amenity", "place_of_worship", "Lieu de culte"),
    ("amenity", "cinema", "Cinéma"),
    ("amenity", "theatre", "Théâtre"),
    ("amenity", "marketplace", "Marché"),
    ("amenity", "recycling", "Point de recyclage"),
    ("amenity", "fuel", "Station-service"),
    ("amenity", "charging_station", "Borne de recharge"),
    ("amenity", "bus_station", "Gare routière"),
    ("amenity", "ferry_terminal", "Terminal de traversier"),
    ("tourism", "attraction", "Attraction touristique"),
    ("tourism", "museum", "Musée"),
    ("tourism", "viewpoint", "Point de vue"),
    ("tourism", "hotel", "Hôtel"),
    ("tourism", "hostel", "Auberge"),
    ("tourism", "guest_house", "Chambre d'hôtes"),
    ("tourism", "camp_site", "Camping"),
    ("tourism", "picnic_site", "Aire de pique-nique"),
    ("tourism", "information", "Point d'information"),
    ("tourism", "artwork", "Œuvre d'art"),
    ("leisure", "park", "Parc"),
    ("leisure", "garden", "Jardin"),
    ("leisure", "playground", "Terrain de jeu"),
    ("leisure", "pitch", "Terrain de sport"),
    ("leisure", "sports_centre", "Centre sportif"),
    ("leisure", "swimming_pool", "Piscine"),
    ("leisure", "track", "Piste"),
    ("leisure", "dog_park", "Parc pour chiens"),
    ("leisure", "nature_reserve", "Réserve naturelle"),
    ("leisure", "common", "Espace vert"),
    ("leisure", "picnic_table", "Table de pique-nique"),
    ("leisure", "fitness_station", "Station de fitness"),
    ("leisure", "skatepark", "Planche à roulettes"),
    ("natural", "water", "Plan d'eau"),
    ("natural", "wood", "Bois"),
    ("natural", "tree", "Arbre"),
    ("natural", "peak", "Sommet"),
    ("natural", "beach", "Plage"),
    ("natural", "spring", "Source"),
    ("natural", "wetland", "Milieu humide"),
    ("natural", "grassland", "Prairie"),
    ("historic", "monument", "Monument"),
    ("historic", "memorial", "Mémorial"),
    ("historic", "castle", "Château"),
    ("historic", "ruins", "Ruines"),
    ("historic", "building", "Bâtiment historique"),
    ("historic", "place", "Lieu historique"),
    ("place", "city", "Ville"),
    ("place", "town", "Ville"),
    ("place", "village", "Village"),
    ("place", "hamlet", "Hameau"),
    ("place", "suburb", "Quartier"),
    ("place", "neighbourhood", "Quartier"),
    ("place", "locality", "Lieu-dit"),
    ("place", "isolated_dwelling", "Lieu isolé"),
    ("highway", "cycleway", "Piste cyclable"),
    ("highway", "footway", "Trottoir"),
    ("highway", "path", "Sentier"),
    ("highway", "pedestrian", "Rue piétonne"),
    ("highway", "steps", "Escalier"),
    ("highway", "residential", "Rue résidentielle"),
    ("highway", "living_street", "Rue partagée"),
    ("highway", "service", "Rue de service"),
    ("highway", "track", "Chemin"),
    ("highway", "motorway", "Autoroute"),
    ("railway", "station", "Gare"),
    ("railway", "halt", "Halte ferroviaire"),
    ("railway", "tram_stop", "Arrêt de tramway"),
    ("railway", "subway_entrance", "Entrée de métro"),
    ("public_transport", "platform", "Quai"),
    ("railway", "platform", "Quai"),
    ("public_transport", "station", "Station de transport"),
    ("public_transport", "stop_position", "Arrêt de transport"),
    ("landuse", "residential", "Zone résidentielle"),
    ("landuse", "forest", "Forêt"),
    ("landuse", "grass", "Espace vert"),
    ("landuse", "industrial", "Zone industrielle"),
    ("landuse", "commercial", "Zone commerciale"),
    ("landuse", "cemetery", "Cimetière"),
    ("man_made", "bridge", "Pont"),
    ("man_made", "tower", "Tour"),
    ("man_made", "water_tower", "Château d'eau"),
    ("man_made", "pier", "Quai"),
    ("man_made", "lighthouse", "Phare"),
    ("building", "yes", "Bâtiment"),
    ("building", "house", "Maison"),
];

pub fn known_category(key: &str, value: &str) -> Option<&'static str> {
    KNOWN_CATEGORIES
        .iter()
        .find(|(k, v, _)| *k == key && *v == value)
        .map(|(_, _, label)| *label)
}

/// Normalise un texte pour la recherche : minuscules, sans accents, espaces
/// uniformisés (ex. « Œuvre d'art » -> "oeuvre d art").
fn normalize_search(text: &str) -> String {
    let mut out = String::new();
    let mut last_was_space = true;
    for c in text.to_lowercase().chars() {
        let mapped: &str = match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' | 'å' => "a",
            'é' | 'è' | 'ê' | 'ë' => "e",
            'î' | 'ï' | 'í' | 'ì' => "i",
            'ô' | 'ö' | 'ó' | 'ò' | 'õ' => "o",
            'û' | 'ü' | 'ú' | 'ù' => "u",
            'ç' => "c",
            'ñ' => "n",
            'ÿ' | 'ý' => "y",
            'œ' => "oe",
            'æ' => "ae",
            _ if c.is_alphanumeric() => {
                if last_was_space && !out.is_empty() {
                    out.push(' ');
                }
                out.push(c);
                last_was_space = false;
                continue;
            }
            _ => {
                last_was_space = true;
                continue;
            }
        };
        for r in mapped.chars() {
            if last_was_space && !out.is_empty() {
                out.push(' ');
            }
            out.push(r);
            last_was_space = false;
        }
    }
    out.trim().to_string()
}

/// Retourne les couples (clé, valeur) de tags OSM correspondant à une requête
/// de catégorie (libellé français ou valeur brute), avec correspondance par
/// préfixe sur chaque mot.
pub fn category_filters(query: &str) -> Vec<(&'static str, &'static str)> {
    let normalized = normalize_search(query);
    if normalized.is_empty() {
        return Vec::new();
    }

    let mut filters = Vec::new();
    for (key, value, label) in KNOWN_CATEGORIES {
        let label_matches = normalize_search(label).starts_with(&normalized);
        let value_matches = normalize_search(value).starts_with(&normalized);
        if (label_matches || value_matches) && !filters.contains(&(*key, *value)) {
            filters.push((*key, *value));
        }
    }
    filters
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalise_les_accents_et_la_ponctuation() {
        assert_eq!(normalize_search("Café"), "cafe");
        assert_eq!(normalize_search("  Œuvre d'art "), "oeuvre d art");
        assert_eq!(normalize_search("Château-d'eau"), "chateau d eau");
    }

    #[test]
    fn trouve_la_categorie_cafe() {
        let filters = category_filters("Café");
        assert!(filters.contains(&("amenity", "cafe")));
        assert!(category_filters("cafe").contains(&("amenity", "cafe")));
        assert!(category_filters("Caf").contains(&("amenity", "cafe")));
        assert!(!category_filters("Restaurant").contains(&("amenity", "cafe")));
    }

    #[test]
    fn trouve_les_categories_par_libelle_ou_valeur() {
        assert!(category_filters("boulangerie").contains(&("shop", "bakery")));
        assert!(category_filters("Boulangerie").contains(&("shop", "bakery")));
        assert!(category_filters("parc pour chiens").contains(&("leisure", "dog_park")));
        assert!(category_filters("pharmacie").contains(&("amenity", "pharmacy")));
        assert!(category_filters("").is_empty());
    }
}
