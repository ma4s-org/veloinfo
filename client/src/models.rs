//! Types d'API et logique de présentation (pur Rust, testable nativement).

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::HashMap;

fn deserialize_boolish<'de, D>(deserializer: D) -> Result<bool, D::Error>
where
    D: Deserializer<'de>,
{
    let value = Value::deserialize(deserializer)?;
    Ok(match value {
        Value::Bool(b) => b,
        Value::String(s) => s != "false" && s != "0" && s != "",
        Value::Number(n) => n.as_i64().unwrap_or(1) != 0,
        _ => true,
    })
}


#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Photo {
    #[serde(default)]
    pub id: Option<i32>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub thumb_url: Option<String>,
    #[serde(default, alias = "thumbUrl", alias = "filename")]
    pub fallback_thumb: Option<String>,
    #[serde(default, alias = "full_url")]
    pub fallback_url: Option<String>,
    #[serde(default)]
    pub map_url: Option<String>,
    #[serde(default)]
    pub width: Option<i32>,
    #[serde(default)]
    pub height: Option<i32>,
}

impl Photo {
    pub fn resolve_url(value: Option<&str>) -> Option<String> {
        let value = value?;
        if value.is_empty() || value == "null" {
            return None;
        }
        if value.starts_with('/') || value.starts_with("http://") || value.starts_with("https://") {
            Some(value.to_string())
        } else {
            Some(format!("/images/{value}"))
        }
    }

    pub fn thumb_url(&self) -> Option<String> {
        Self::resolve_url(
            self.thumb_url
                .as_deref()
                .or(self.fallback_thumb.as_deref())
                .or(self.url.as_deref())
                .or(self.fallback_url.as_deref()),
        )
    }

    pub fn full_url(&self) -> Option<String> {
        Self::resolve_url(
            self.url
                .as_deref()
                .or(self.fallback_url.as_deref())
                .or(self.thumb_url.as_deref())
                .or(self.fallback_thumb.as_deref()),
        )
    }

    pub fn from_json_value(value: &Value) -> Option<Self> {
        match value {
            Value::String(url) => Self::resolve_url(Some(url)).map(|url| Photo {
                url: Some(url.clone()),
                thumb_url: Some(url),
                ..Default::default()
            }),
            Value::Object(_) => serde_json::from_value(value.clone()).ok(),
            _ => None,
        }
    }
}

/// Normalise les photos d'un objet API, avec repli sur `photo_path_thumbnail`.
pub fn normalize_photos_from_value(data: &Value) -> Vec<Photo> {
    if let Some(array) = data.as_array() {
        return array.iter().filter_map(Photo::from_json_value).collect();
    }
    if let Some(array) = data.get("photos").and_then(Value::as_array) {
        if !array.is_empty() {
            return array.iter().filter_map(Photo::from_json_value).collect();
        }
    }
    if let Some(legacy) = data
        .get("photo_path_thumbnail")
        .and_then(Value::as_str)
        .and_then(|v| Photo::resolve_url(Some(v)))
    {
        return vec![Photo {
            url: Some(legacy.clone()),
            thumb_url: Some(legacy),
            ..Default::default()
        }];
    }
    Vec::new()
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct SnowInfo {
    #[serde(default)]
    pub quantity: String,
    #[serde(default)]
    pub measured_at: String,
    #[serde(default)]
    pub source: String,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct PointDetail {
    #[serde(default)]
    pub icon: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub value: String,
    #[serde(default)]
    pub url: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct PointData {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: Option<String>,
    #[serde(default)]
    pub details: Vec<PointDetail>,
    #[serde(default)]
    pub snow: Option<SnowInfo>,
}

pub fn safe_url(url: Option<&str>) -> Option<String> {
    let trimmed = url?.trim();
    if trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("tel:")
        || trimmed.starts_with("mailto:")
    {
        Some(trimmed.to_string())
    } else {
        None
    }
}

pub fn truncate(value: &str, max_length: usize) -> String {
    let count = value.chars().count();
    if count <= max_length {
        return value.to_string();
    }
    let available = max_length.saturating_sub(1);
    let head = (available as f64 / 2.0).ceil() as usize;
    let tail = (available as f64 / 2.0).floor() as usize;
    let head_str: String = value.chars().take(head).collect();
    let tail_str: String = value
        .chars()
        .rev()
        .take(tail)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    format!("{head_str}…{tail_str}")
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ScoreCircle {
    #[serde(default)]
    pub score: f64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ContributionReply {
    #[serde(default)]
    pub id: i32,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub timeago: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub photo_path_thumbnail: Option<String>,
    #[serde(default)]
    pub photos: Vec<Photo>,
    #[serde(default)]
    pub replies: Vec<ContributionReply>,
}

impl ContributionReply {
    pub fn photos(&self) -> Vec<Photo> {
        if !self.photos.is_empty() {
            self.photos.clone()
        } else if let Some(legacy) = self
            .photo_path_thumbnail
            .as_deref()
            .and_then(|v| Photo::resolve_url(Some(v)))
        {
            vec![Photo {
                url: Some(legacy.clone()),
                thumb_url: Some(legacy),
                ..Default::default()
            }]
        } else {
            Vec::new()
        }
    }

    pub fn find_comment(&self, id: i32) -> Option<String> {
        if self.id == id {
            return Some(self.comment.clone());
        }
        for child in &self.replies {
            if let Some(found) = child.find_comment(id) {
                return Some(found);
            }
        }
        None
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct Contribution {
    #[serde(default)]
    pub id: Option<i32>,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub timeago: String,
    #[serde(default)]
    pub score_circle: ScoreCircle,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub report_id: i32,
    #[serde(default)]
    pub photo_path_thumbnail: Option<String>,
    #[serde(default)]
    pub photos: Vec<Photo>,
    #[serde(default)]
    pub user_name: String,
    #[serde(default = "default_true", deserialize_with = "deserialize_boolish")]
    pub enabled: bool,
    #[serde(default)]
    pub replies: Vec<ContributionReply>,
}

fn default_true() -> bool {
    true
}

impl Contribution {
    pub fn photos(&self) -> Vec<Photo> {
        if !self.photos.is_empty() {
            return self.photos.clone();
        }
        if let Some(legacy) = self
            .photo_path_thumbnail
            .as_deref()
            .and_then(|v| Photo::resolve_url(Some(v)))
        {
            return vec![Photo {
                url: Some(legacy.clone()),
                thumb_url: Some(legacy),
                ..Default::default()
            }];
        }
        Vec::new()
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct InfoPanelData {
    #[serde(default)]
    pub arrow: Option<String>,
    #[serde(default)]
    pub contributions: Vec<Contribution>,
    #[serde(default)]
    pub force_up: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct SegmentData {
    #[serde(default)]
    pub report_id: Option<i32>,
    #[serde(default)]
    pub way_ids: String,
    #[serde(default)]
    pub score_circle: ScoreCircle,
    #[serde(default)]
    pub segment_name: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub timeago: String,
    #[serde(default)]
    pub comment: String,
    #[serde(default)]
    pub edit: bool,
    #[serde(default)]
    pub is_reporting: bool,
    #[serde(default)]
    pub photos: Vec<Photo>,
    #[serde(default)]
    pub photo_path_thumbnail: Option<String>,
    #[serde(default)]
    pub replies: Vec<ContributionReply>,
    #[serde(default = "default_true", deserialize_with = "deserialize_boolish")]
    pub enabled: bool,
    #[serde(default)]
    pub geom_json: String,
    #[serde(default)]
    pub fit_bounds: bool,
    #[serde(default)]
    pub user_name: String,
    #[serde(default)]
    pub martin_url: String,
}

impl SegmentData {
    pub fn photos(&self) -> Vec<Photo> {
        if !self.photos.is_empty() {
            return self.photos.clone();
        }
        self.photo_path_thumbnail
            .as_deref()
            .and_then(|v| Photo::resolve_url(Some(v)))
            .map(|legacy| {
                vec![Photo {
                    url: Some(legacy.clone()),
                    thumb_url: Some(legacy),
                    ..Default::default()
                }]
            })
            .unwrap_or_default()
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct SearchResult {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub lat: f64,
    #[serde(default)]
    pub lng: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct SearchResponse {
    #[serde(default)]
    pub query: String,
    #[serde(default)]
    pub search_results: Vec<SearchResult>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct RecentTarget {
    pub lng: String,
    pub lat: String,
    pub name: String,
}

/// Met à niveau l'ancien format texte du localStorage et met la cible en tête.
pub fn push_recent_target(mut list: Vec<RecentTarget>, target: RecentTarget, max: usize) -> Vec<RecentTarget> {
    list.retain(|t| !(t.lng == target.lng && t.lat == target.lat && t.name == target.name));
    list.insert(0, target);
    list.truncate(max);
    list
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct RoadWork {
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub source_name: String,
    #[serde(default)]
    pub impact: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub start_date: Option<String>,
    #[serde(default)]
    pub end_date: Option<String>,
    #[serde(default)]
    pub street: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
struct WorksResponse {
    #[serde(default)]
    works: Vec<RoadWork>,
}

pub fn parse_works_response(value: Value) -> Vec<RoadWork> {
    serde_json::from_value::<WorksResponse>(value)
        .map(|r| r.works)
        .unwrap_or_default()
}

#[derive(Clone, Debug, Default)]
pub struct RoadWorkGroup {
    pub source_name: String,
    pub impact: String,
    pub kind: String,
    pub start_date: Option<String>,
    pub end_date: Option<String>,
    pub streets: Vec<String>,
}

/// Regroupe les travaux par source, impact, période et type.
pub fn group_works(works: &[RoadWork]) -> Vec<RoadWorkGroup> {
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<RoadWorkGroup> = Vec::new();
    for work in works {
        let key = format!(
            "{}|{}|{}|{}|{}",
            work.source,
            work.start_date.as_deref().unwrap_or(""),
            work.end_date.as_deref().unwrap_or(""),
            work.impact,
            work.kind
        );
        let i = *index.entry(key).or_insert_with(|| {
            groups.push(RoadWorkGroup {
                source_name: work.source_name.clone(),
                impact: work.impact.clone(),
                kind: work.kind.clone(),
                start_date: work.start_date.clone(),
                end_date: work.end_date.clone(),
                streets: Vec::new(),
            });
            groups.len() - 1
        });
        if let Some(street) = &work.street {
            if !street.is_empty() && !groups[i].streets.contains(street) {
                groups[i].streets.push(street.clone());
            }
        }
    }
    groups
}

pub fn impact_label(impact: &str) -> (&'static str, &'static str, &'static str) {
    match impact {
        "bike_path" => ("Piste cyclable touchée", "var(--vi-danger, #b91c1c)", "🚲"),
        "blocked" => ("Rue fermée", "var(--vi-danger, #b91c1c)", "⛔"),
        "traffic" => ("Circulation touchée", "var(--vi-warning, #c2410c)", "⚠️"),
        "parking" => ("Stationnement touché", "var(--vi-text-muted, #4b5563)", "🅿️"),
        "sidewalk" => ("Trottoir touché", "var(--vi-text-muted, #4b5563)", "🚶"),
        "other" => ("Autre impact", "var(--vi-text-muted, #4b5563)", "ℹ️"),
        _ => ("Impact non précisé", "var(--vi-text-muted, #4b5563)", "❓"),
    }
}

pub fn work_kind_label(kind: &str) -> &'static str {
    match kind {
        "segment" => "Tronçon",
        "point" => "Entrave ponctuelle",
        _ => "Zone",
    }
}

/// Formate une date ISO YYYY-MM-DD en français long (ex. « 5 janvier 2026 »).
pub fn format_french_date(value: &str) -> Option<String> {
    let mut parts = value.split('-');
    let year: i32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    if parts.next().is_some() || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    const MONTHS: [&str; 12] = [
        "janvier", "février", "mars", "avril", "mai", "juin", "juillet", "août",
        "septembre", "octobre", "novembre", "décembre",
    ];
    Some(format!("{day} {} {year}", MONTHS[(month - 1) as usize]))
}

pub fn date_range_label(start: Option<&str>, end: Option<&str>) -> String {
    let start_label = start.and_then(format_french_date);
    let end_label = end.and_then(format_french_date);
    match (start_label, end_label) {
        (Some(a), Some(b)) => format!("Du {a} au {b}"),
        (Some(a), None) => format!("À partir du {a}"),
        (None, Some(b)) => format!("Jusqu'au {b}"),
        (None, None) => "Dates non précisées".to_string(),
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct SnowSide {
    #[serde(default)]
    pub side: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub schedule: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq)]
pub struct SnowDetails {
    #[serde(default)]
    pub street: Option<String>,
    #[serde(default)]
    pub between: Option<String>,
    #[serde(default)]
    pub sides: Vec<SnowSide>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct SnowSegment {
    #[serde(default)]
    pub snow_id: i64,
    #[serde(default)]
    pub city: String,
    #[serde(default)]
    pub kind: String,
    #[serde(default)]
    pub status: String,
    #[serde(default)]
    pub raw_status: Option<String>,
    #[serde(default)]
    pub detail: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default)]
    pub street: Option<String>,
    #[serde(default)]
    pub details: Option<SnowDetails>,
}

#[derive(Clone, Debug, Default)]
pub struct SnowGroup {
    pub ids: Vec<String>,
    pub snow_id: i64,
    pub city: String,
    pub kind: String,
    pub status: String,
    pub raw_status: Option<String>,
    pub detail: Option<String>,
    pub name: Option<String>,
    pub street: Option<String>,
    pub details: Option<SnowDetails>,
}

fn snow_details_key(details: Option<&SnowDetails>) -> String {
    match details {
        None => String::new(),
        Some(d) => {
            let mut parts = vec![
                d.street.clone().unwrap_or_default(),
                d.between.clone().unwrap_or_default(),
            ];
            for side in &d.sides {
                parts.push(format!(
                    "{}~{}~{}",
                    side.side,
                    side.status,
                    side.schedule.as_deref().unwrap_or("")
                ));
            }
            parts.join("|")
        }
    }
}

pub fn group_snow_segments(segments: &[SnowSegment]) -> Vec<SnowGroup> {
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<SnowGroup> = Vec::new();
    for segment in segments {
        let key = format!(
            "{}|{}|{}|{}|{}|{}|{}",
            segment.city,
            segment.kind,
            segment.status,
            segment.street.as_deref().unwrap_or(""),
            segment.name.as_deref().unwrap_or(""),
            segment.detail.as_deref().unwrap_or(""),
            snow_details_key(segment.details.as_ref())
        );
        let i = *index.entry(key).or_insert_with(|| {
            groups.push(SnowGroup {
                ids: Vec::new(),
                snow_id: segment.snow_id,
                city: segment.city.clone(),
                kind: segment.kind.clone(),
                status: segment.status.clone(),
                raw_status: segment.raw_status.clone(),
                detail: segment.detail.clone(),
                name: segment.name.clone(),
                street: segment.street.clone(),
                details: segment.details.clone(),
            });
            groups.len() - 1
        });
        groups[i]
            .ids
            .push(format!("{}:{}:{}", segment.city, segment.kind, segment.snow_id));
    }
    groups
}

pub struct SnowStatus {
    pub label: String,
    pub color: &'static str,
    pub icon: &'static str,
}

pub fn snow_status(group: &SnowGroup) -> SnowStatus {
    if group.kind == "light" || group.kind == "light_street" {
        match group.status.as_str() {
            "in_progress" => {
                return SnowStatus {
                    label: "Feu clignotant allumé".into(),
                    color: "var(--vi-pink, #be185d)",
                    icon: "🚜",
                }
            }
            "planned" => {
                return SnowStatus {
                    label: "Feu clignotant programmé".into(),
                    color: "var(--vi-orange, #f97316)",
                    icon: "📅",
                }
            }
            "not_planned" => {
                return SnowStatus {
                    label: "Feu clignotant éteint".into(),
                    color: "var(--vi-success, #16a34a)",
                    icon: "❄️",
                }
            }
            "other" => {
                return SnowStatus {
                    label: "Feu clignotant hors service".into(),
                    color: "var(--vi-text-muted, #6b7280)",
                    icon: "⚠️",
                }
            }
            _ => {}
        }
    }
    if group.kind == "operation" {
        let mut base = snow_status_base(&group.status);
        base.label = match &group.raw_status {
            Some(raw) if !raw.is_empty() => format!("Déneigement — {raw}"),
            _ => "Déneigement en cours".to_string(),
        };
        return base;
    }
    snow_status_base(&group.status)
}

fn snow_status_base(status: &str) -> SnowStatus {
    match status {
        "in_progress" => SnowStatus {
            label: "En cours".into(),
            color: "var(--vi-pink, #be185d)",
            icon: "🚜",
        },
        "planned" => SnowStatus {
            label: "Planifié".into(),
            color: "var(--vi-pink-strong, #9d174d)",
            icon: "📅",
        },
        "completed" => SnowStatus {
            label: "Terminé".into(),
            color: "var(--vi-success, #16a34a)",
            icon: "✅",
        },
        "not_planned" => SnowStatus {
            label: "Aucune opération planifiée".into(),
            color: "var(--vi-info, #0891b2)",
            icon: "ℹ️",
        },
        "no_info" => SnowStatus {
            label: "Aucune information".into(),
            color: "var(--vi-text-muted, #6b7280)",
            icon: "❔",
        },
        _ => SnowStatus {
            label: "Autre information".into(),
            color: "var(--vi-text-muted, #6b7280)",
            icon: "ℹ️",
        },
    }
}

pub fn capitalize_first(value: &str) -> String {
    let mut chars = value.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

pub fn snow_place(group: &SnowGroup) -> String {
    group
        .name
        .clone()
        .or_else(|| group.details.as_ref().and_then(|d| d.street.clone()))
        .or_else(|| group.street.clone())
        .unwrap_or_default()
}

pub fn parse_snow_detail_ids(ids: &[String]) -> String {
    ids.join(",")
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct RouteVerteStatsBucket {
    #[serde(default)]
    pub with_infra: f64,
    #[serde(default)]
    pub without_infra: f64,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct RouteVerteStats {
    #[serde(default)]
    pub total: RouteVerteStatsBucket,
    #[serde(default)]
    pub visible: RouteVerteStatsBucket,
}

pub fn fmt_km(km: f64) -> String {
    let rounded = (km * 10.0).round() / 10.0;
    format!("{:.1}", rounded).replace('.', ",")
}

pub fn route_duration_text(distance_km: f64) -> String {
    let duration = distance_km / 15.0;
    let hours = duration.floor();
    let minutes = ((duration - hours) * 60.0).round() as i64;
    if hours >= 1.0 {
        format!("{} heures et {} minutes à 15 km/h", hours as i64, minutes)
    } else {
        format!("{} minutes à 15 km/h", minutes)
    }
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct RoutePanelJson {
    #[serde(default)]
    pub coordinates: Option<Vec<Vec<[f64; 2]>>>,
    #[serde(default)]
    pub names: Option<Vec<Vec<Option<String>>>>,
    #[serde(default)]
    pub ferry: bool,
    #[serde(default)]
    pub error: Option<String>,
}

/// Payload JSON final d'un calcul d'itinéraire (format=json).
pub fn route_panel_payload(
    safe: &[(f64, f64)],
    fast: &[(f64, f64)],
    names_safe: &[Option<String>],
    names_fast: &[Option<String>],
    ferry: bool,
) -> Value {
    serde_json::json!({
        "coordinates": [
            safe.iter().map(|(lng, lat)| [*lng, *lat]).collect::<Vec<_>>(),
            fast.iter().map(|(lng, lat)| [*lng, *lat]).collect::<Vec<_>>(),
        ],
        "names": [names_safe, names_fast],
        "ferry": ferry,
        "error": "",
    })
}

pub fn route_error_payload(error: &str) -> Value {
    serde_json::json!({
        "coordinates": [],
        "names": [[], []],
        "ferry": false,
        "error": error,
    })
}

#[derive(Clone, Debug, Default, Deserialize)]
pub struct UsageRouteGeometry {
    #[serde(default)]
    pub coordinates: Option<Vec<[f64; 2]>>,
    #[serde(default)]
    pub error: Option<String>,
}

pub fn extract_geom_coords(geom_json: &str) -> Option<Vec<[f64; 2]>> {
    if geom_json.trim().is_empty() {
        return None;
    }
    let geom: Value = serde_json::from_str(geom_json).ok()?;
    let mut coords: Vec<[f64; 2]> = Vec::new();
    fn push_line(value: &Value, out: &mut Vec<[f64; 2]>) {
        if let Some(arr) = value.as_array() {
            if arr.len() >= 2 && arr[0].is_number() && arr[1].is_number() {
                if let (Some(x), Some(y)) = (arr[0].as_f64(), arr[1].as_f64()) {
                    out.push([x, y]);
                }
            } else {
                for item in arr {
                    push_line(item, out);
                }
            }
        }
    }
    if geom.is_array() {
        push_line(&geom, &mut coords);
    } else if let Some(geom_type) = geom.get("type").and_then(Value::as_str) {
        match geom_type {
            "LineString" => push_line(geom.get("coordinates")?, &mut coords),
            "MultiLineString" => {
                if let Some(lines) = geom.get("coordinates").and_then(Value::as_array) {
                    if let Some(first) = lines.first() {
                        push_line(first, &mut coords);
                    }
                }
            }
            "Polygon" => {
                if let Some(rings) = geom.get("coordinates").and_then(Value::as_array) {
                    if let Some(first) = rings.first() {
                        push_line(first, &mut coords);
                    }
                }
            }
            "MultiPolygon" => {
                if let Some(polys) = geom.get("coordinates").and_then(Value::as_array) {
                    if let Some(first) = polys.first() {
                        if let Some(ring) = first.as_array().and_then(|p| p.first()) {
                            push_line(ring, &mut coords);
                        }
                    }
                }
            }
            _ => push_line(geom.get("coordinates")?, &mut coords),
        }
    } else {
        push_line(&geom, &mut coords);
    }
    if coords.is_empty() {
        None
    } else {
        Some(coords)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn normalise_les_photos_et_les_urls() {
        let legacy = json!({"photo_path_thumbnail": "abc.jpg"});
        let photos = normalize_photos_from_value(&legacy);
        assert_eq!(photos.len(), 1);
        assert_eq!(photos[0].url.as_deref(), Some("/images/abc.jpg"));
        let list = json!({"photos": [{"url": "/images/x.jpeg", "thumb_url": "/images/x-thumb.jpeg"}]});
        let photos = normalize_photos_from_value(&list);
        assert_eq!(photos[0].thumb_url().as_deref(), Some("/images/x-thumb.jpeg"));
        assert_eq!(Photo::resolve_url(Some("null")), None);
        assert_eq!(Photo::resolve_url(Some("http://x/y")), Some("http://x/y".into()));
        assert!(normalize_photos_from_value(&json!({})).is_empty());
    }

    #[test]
    fn details_de_point_urls_sures_et_troncature() {
        assert_eq!(safe_url(Some("https://exemple.qc")).as_deref(), Some("https://exemple.qc"));
        assert_eq!(safe_url(Some("javascript:alert(1)")), None);
        assert_eq!(safe_url(Some("tel:+15145551234")).as_deref(), Some("tel:+15145551234"));
        assert_eq!(truncate("abcdefghij", 6), "abc…ij");
        assert_eq!(truncate("abc", 10), "abc");
    }

    #[test]
    fn deserialise_les_contributions_et_boolish() {
        let data: InfoPanelData = serde_json::from_value(json!({
            "arrow": "▼",
            "contributions": [{
                "id": 4,
                "report_id": 9,
                "created_at": "10:00 - 1 janvier",
                "timeago": "il y a 2 min",
                "name": "Rue X",
                "comment": "ok",
                "user_name": "Martin",
                "enabled": "false",
                "score_circle": {"score": 0.8},
                "replies": [{"id": 7, "comment": "réponse", "replies": [{"id": 8, "comment": "sous-réponse"}]}]
            }]
        })).unwrap();
        assert_eq!(data.arrow.as_deref(), Some("▼"));
        assert!(!data.contributions[0].enabled);
        assert_eq!(data.contributions[0].replies[0].find_comment(8).as_deref(), Some("sous-réponse"));
        assert_eq!(data.contributions[0].replies[0].find_comment(99), None);
    }

    #[test]
    fn cibles_recentes_sans_doublon_et_limitees() {
        let target = |n: &str| RecentTarget {
            lng: format!("{n}"),
            lat: "45".into(),
            name: format!("Lieu {n}"),
        };
        let mut list: Vec<RecentTarget> = (0..15).map(|i| target(&i.to_string())).collect();
        list = push_recent_target(list, target("5"), 15);
        assert_eq!(list.len(), 15);
        assert_eq!(list[0].lng, "5");
        assert_eq!(list.iter().filter(|t| t.lng == "5").count(), 1);
        list = push_recent_target(list, target("99"), 15);
        assert_eq!(list[0].lng, "99");
        assert_eq!(list.len(), 15);
        assert!(list.iter().all(|t| t.lng != "14"));
    }

    #[test]
    fn groupe_les_travaux_et_formate_les_dates() {
        let works = vec![
            RoadWork { source: "montreal".into(), source_name: "Ville de Montréal".into(), impact: "bike_path".into(), kind: "segment".into(), start_date: Some("2026-01-05".into()), end_date: Some("2026-01-10".into()), street: Some("Rue A".into()) },
            RoadWork { source: "montreal".into(), source_name: "Ville de Montréal".into(), impact: "bike_path".into(), kind: "segment".into(), start_date: Some("2026-01-05".into()), end_date: Some("2026-01-10".into()), street: Some("Rue B".into()) },
            RoadWork { source: "montreal".into(), source_name: "Ville de Montréal".into(), impact: "bike_path".into(), kind: "segment".into(), start_date: Some("2026-01-05".into()), end_date: Some("2026-01-10".into()), street: Some("Rue A".into()) },
            RoadWork { source: "laval".into(), source_name: "Ville de Laval".into(), impact: "traffic".into(), kind: "zone".into(), start_date: None, end_date: None, street: None },
        ];
        let groups = group_works(&works);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].streets, vec!["Rue A", "Rue B"]);
        assert_eq!(date_range_label(Some("2026-01-05"), Some("2026-01-10")), "Du 5 janvier 2026 au 10 janvier 2026");
        assert_eq!(date_range_label(Some("2026-12-31"), None), "À partir du 31 décembre 2026");
        assert_eq!(date_range_label(None, Some("2026-02-01")), "Jusqu'au 1 février 2026");
        assert_eq!(date_range_label(None, None), "Dates non précisées");
        assert_eq!(format_french_date("pas-une-date"), None);
        assert_eq!(impact_label("blocked").0, "Rue fermée");
        assert_eq!(work_kind_label("point"), "Entrave ponctuelle");
    }

    #[test]
    fn groupe_et_decrit_le_deneigement() {
        let segments = vec![
            SnowSegment { snow_id: 1, city: "montreal".into(), kind: "street".into(), status: "in_progress".into(), street: Some("Rue A".into()), ..Default::default() },
            SnowSegment { snow_id: 2, city: "montreal".into(), kind: "street".into(), status: "in_progress".into(), street: Some("Rue A".into()), ..Default::default() },
            SnowSegment { snow_id: 7, city: "quebec".into(), kind: "light".into(), status: "planned".into(), name: Some("Rue B".into()), ..Default::default() },
            SnowSegment { snow_id: 8, city: "quebec".into(), kind: "operation".into(), status: "in_progress".into(), raw_status: Some("Ramassage".into()), ..Default::default() },
        ];
        let groups = group_snow_segments(&segments);
        assert_eq!(groups.len(), 3);
        assert_eq!(groups[0].ids, vec!["montreal:street:1", "montreal:street:2"]);
        assert_eq!(snow_place(&groups[0]), "Rue A");
        assert_eq!(snow_status(&groups[0]).label, "En cours");
        assert_eq!(snow_status(&groups[1]).label, "Feu clignotant programmé");
        assert_eq!(snow_status(&groups[2]).label, "Déneigement — Ramassage");
        assert_eq!(capitalize_first("abc"), "Abc");
    }

    #[test]
    fn formate_km_et_duree_itineraire() {
        assert_eq!(fmt_km(12.34), "12,3");
        assert_eq!(fmt_km(0.0), "0,0");
        assert_eq!(route_duration_text(15.0), "1 heures et 0 minutes à 15 km/h");
        assert_eq!(route_duration_text(7.5), "30 minutes à 15 km/h");
    }

    #[test]
    fn extrait_les_coordonnees_de_geometries_variees() {
        assert_eq!(
            extract_geom_coords(r#"[[[ -73.5, 45.5 ], [ -73.4, 45.6 ]]]"#).unwrap(),
            vec![[-73.5, 45.5], [-73.4, 45.6]]
        );
        assert_eq!(
            extract_geom_coords(r#"{"type":"LineString","coordinates":[[-73.5,45.5],[-73.4,45.6]]}"#).unwrap().len(),
            2
        );
        assert_eq!(
            extract_geom_coords(r#"{"type":"Polygon","coordinates":[[[0,0],[1,0],[1,1],[0,0]]]}"#).unwrap().len(),
            4
        );
        assert_eq!(extract_geom_coords(""), None);
        assert_eq!(extract_geom_coords("[]"), None);
    }

    #[test]
    fn payload_route_et_erreur() {
        let payload = route_panel_payload(
            &[(1.0, 2.0), (3.0, 4.0)],
            &[(1.0, 2.0)],
            &[Some("A".into()), None],
            &[None],
            true,
        );
        let parsed: RoutePanelJson = serde_json::from_value(payload).unwrap();
        assert!(parsed.ferry);
        assert_eq!(parsed.coordinates.unwrap()[0].len(), 2);
        assert_eq!(parsed.names.unwrap()[0][0].as_deref(), Some("A"));
        let err: RoutePanelJson = serde_json::from_value(route_error_payload("boom")).unwrap();
        assert_eq!(err.error.as_deref(), Some("boom"));
        let works = parse_works_response(json!({"works": [{"source": "x", "source_name": "X", "impact": "unknown", "kind": "zone"}]}));
        assert_eq!(works.len(), 1);
    }
    #[test]
    fn deserialise_les_reponses_d_api_completes() {
        let point: PointData = serde_json::from_value(json!({
            "name": "Station Bixi",
            "category": "Station Bixi",
            "details": [{"icon": "📍", "label": "Adresse", "value": "Rue X", "url": null}],
            "snow": {"quantity": "18 cm", "measured_at": "29 décembre 2026 à 08:48", "source": "ECCC"}
        })).unwrap();
        assert_eq!(point.name, "Station Bixi");
        assert_eq!(point.details[0].label, "Adresse");
        assert_eq!(point.snow.unwrap().quantity, "18 cm");
        assert!(safe_url(Some("mailto:a@b.c")).is_some());
        assert_eq!(safe_url(Some("data:text/html,x")), None);

        let segment: SegmentData = serde_json::from_value(json!({
            "report_id": 12,
            "score_circle": {"score": 0.4},
            "name": "Rue Principale",
            "segment_name": "Rue Principale",
            "comment": "Test",
            "created_at": "10:00 - 1 janvier",
            "timeago": "il y a 1 min",
            "enabled": false,
            "user_name": "Anonyme",
            "geom_json": "[]",
            "photos": [{"url": "/images/a.jpeg", "thumb_url": "/images/a-thumb.jpeg"}]
        })).unwrap();
        assert_eq!(segment.report_id, Some(12));
        assert!(!segment.enabled);
        assert_eq!(segment.photos().len(), 1);
        assert_eq!(segment.photos()[0].thumb_url().as_deref(), Some("/images/a-thumb.jpeg"));

        let stats: RouteVerteStats = serde_json::from_value(json!({
            "total": {"with_infra": 10.5, "without_infra": 2.0},
            "visible": {"with_infra": 3.2, "without_infra": 0.5}
        })).unwrap();
        assert_eq!(stats.total.with_infra, 10.5);
        assert_eq!(fmt_km(stats.total.with_infra + stats.total.without_infra), "12,5");

        let search: SearchResponse = serde_json::from_value(json!({
            "query": "parc",
            "search_results": [{"name": "Parc La Fontaine", "lat": 45.52, "lng": -73.57}]
        })).unwrap();
        assert_eq!(search.search_results[0].name, "Parc La Fontaine");

        let works = parse_works_response(json!({"works": []}));
        assert!(works.is_empty());
        let works = parse_works_response(json!({"invalide": true}));
        assert!(works.is_empty());
    }

    #[test]
    fn normalise_les_photos_dans_tous_les_formats() {
        let photos = normalize_photos_from_value(&json!(["a.jpg", "https://x/b.png"]));
        assert_eq!(photos.len(), 2);
        assert_eq!(photos[0].thumb_url().as_deref(), Some("/images/a.jpg"));
        assert_eq!(photos[1].full_url().as_deref(), Some("https://x/b.png"));
        let photos = normalize_photos_from_value(&json!({"photos": [], "photo_path_thumbnail": "/images/legacy.jpeg"}));
        assert_eq!(photos.len(), 1);
        assert_eq!(photos[0].url.as_deref(), Some("/images/legacy.jpeg"));
        let photos = normalize_photos_from_value(&json!({"photos": ["ignored-format"], "photo_path_thumbnail": "legacy.jpg"}));
        assert_eq!(photos[0].url.as_deref(), Some("/images/ignored-format"));
    }

    #[test]
    fn libelles_travaux_deneigement_et_geometries() {
        for (impact, expected) in [
            ("bike_path", "Piste cyclable touchée"),
            ("blocked", "Rue fermée"),
            ("traffic", "Circulation touchée"),
            ("parking", "Stationnement touché"),
            ("sidewalk", "Trottoir touché"),
            ("other", "Autre impact"),
            ("inconnu", "Impact non précisé"),
        ] {
            assert_eq!(impact_label(impact).0, expected);
        }
        assert_eq!(work_kind_label("zone"), "Zone");
        assert_eq!(format_french_date("2026-02-29"), Some("29 février 2026".into()));
        assert_eq!(format_french_date("2026-13-01"), None);
        assert_eq!(format_french_date("2026-01"), None);

        let segments = vec![
            SnowSegment {
                snow_id: 1, city: "montreal".into(), kind: "street".into(), status: "in_progress".into(),
                name: Some("Rue A".into()),
                details: Some(SnowDetails {
                    street: Some("Rue A".into()), between: Some("de B à C".into()),
                    sides: vec![SnowSide { side: "côté pair".into(), status: "terminé".into(), schedule: None }],
                }),
                ..Default::default()
            },
            SnowSegment {
                snow_id: 2, city: "montreal".into(), kind: "street".into(), status: "in_progress".into(),
                name: Some("Rue A".into()),
                details: Some(SnowDetails {
                    street: Some("Rue A".into()), between: Some("de B à C".into()),
                    sides: vec![SnowSide { side: "côté pair".into(), status: "terminé".into(), schedule: None }],
                }),
                ..Default::default()
            },
            SnowSegment {
                snow_id: 3, city: "montreal".into(), kind: "street".into(), status: "in_progress".into(),
                name: Some("Rue A".into()),
                details: Some(SnowDetails {
                    street: Some("Rue A".into()), between: Some("de B à C".into()),
                    sides: vec![SnowSide { side: "côté impair".into(), status: "en cours".into(), schedule: Some("demain".into()) }],
                }),
                ..Default::default()
            },
        ];
        let groups = group_snow_segments(&segments);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].ids.len(), 2);
        assert_eq!(parse_snow_detail_ids(&groups[0].ids), "montreal:street:1,montreal:street:2");
        assert_eq!(snow_status(&groups[0]).label, "En cours");
        assert_eq!(snow_status_base_public("completed"), "Terminé");
        assert_eq!(capitalize_first(""), "");
        assert_eq!(snow_place(&SnowGroup { details: Some(SnowDetails { street: Some("Rue D".into()), ..Default::default() }), ..Default::default() }), "Rue D");

        assert_eq!(extract_geom_coords(r#"{"type":"MultiPolygon","coordinates":[[[[0,0],[1,0],[1,1],[0,0]]]]}"#).unwrap().len(), 4);
        assert_eq!(extract_geom_coords(r#"{"type":"MultiLineString","coordinates":[[[0,0],[1,1]],[[2,2],[3,3]]]}"#).unwrap().len(), 2);
        assert_eq!(route_duration_text(0.0), "0 minutes à 15 km/h");
        assert_eq!(route_duration_text(22.5), "1 heures et 30 minutes à 15 km/h");
    }

    fn snow_status_base_public(status: &str) -> String {
        let group = SnowGroup { status: status.into(), ..Default::default() };
        snow_status(&group).label
    }

}
