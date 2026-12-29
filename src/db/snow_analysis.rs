use chrono::{DateTime, Utc};
use sqlx::{FromRow, PgPool};

use crate::db::utils::distance_meters;

/// Grille régulière de profondeur de neige (analyse CaLDAS-NSRPS).
#[derive(Debug, Clone)]
pub struct SnowGrid {
    pub width: usize,
    pub height: usize,
    pub left: f64,
    pub top: f64,
    pub pixel_width: f64,
    pub pixel_height: f64,
    pub pixels: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnowGridSample {
    pub depth_cm: f64,
    pub cell_lon: f64,
    pub cell_lat: f64,
}

impl SnowGrid {
    /// Échantillonne la maille contenant le point (nearest neighbour) et
    /// retourne la profondeur en cm ainsi que le centre de la maille.
    pub fn sample(&self, lon: f64, lat: f64) -> Option<SnowGridSample> {
        if !lon.is_finite() || !lat.is_finite() {
            return None;
        }
        if self.width == 0 || self.height == 0 {
            return None;
        }

        let col = ((lon - self.left) / self.pixel_width).floor();
        let row = ((self.top - lat) / self.pixel_height).floor();
        if col < 0.0 || row < 0.0 {
            return None;
        }
        let col = col as usize;
        let row = row as usize;
        if col >= self.width || row >= self.height {
            return None;
        }

        let depth_m = f64::from(*self.pixels.get(row * self.width + col)?);
        if !depth_m.is_finite() || depth_m < 0.0 {
            return None;
        }

        Some(SnowGridSample {
            depth_cm: depth_m * 100.0,
            cell_lon: self.left + (col as f64 + 0.5) * self.pixel_width,
            cell_lat: self.top - (row as f64 + 0.5) * self.pixel_height,
        })
    }

    /// Échantillonne la maille contenant le point et retourne la profondeur
    /// en cm, ou `None` si le point est hors grille ou si la valeur est
    /// invalide.
    pub fn sample_depth_cm(&self, lon: f64, lat: f64) -> Option<f64> {
        self.sample(lon, lat).map(|sample| sample.depth_cm)
    }

    pub fn pixels_as_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.pixels.len() * 4);
        for pixel in &self.pixels {
            bytes.extend_from_slice(&pixel.to_le_bytes());
        }
        bytes
    }

    pub fn from_bytes(
        width: usize,
        height: usize,
        left: f64,
        top: f64,
        pixel_width: f64,
        pixel_height: f64,
        bytes: &[u8],
    ) -> Option<Self> {
        let expected = width.checked_mul(height)?;
        if bytes.len() != expected.checked_mul(4)? {
            return None;
        }
        let pixels = bytes
            .chunks_exact(4)
            .map(|chunk| f32::from_le_bytes(chunk.try_into().unwrap()))
            .collect();
        Some(SnowGrid {
            width,
            height,
            left,
            top,
            pixel_width,
            pixel_height,
            pixels,
        })
    }
}

#[derive(Debug, Clone, FromRow)]
struct SnowAnalysisRow {
    source: String,
    measured_at: DateTime<Utc>,
    width: i32,
    height: i32,
    grid_left: f64,
    top: f64,
    pixel_width: f64,
    pixel_height: f64,
    pixels: Vec<u8>,
}

/// Détails de neige au sol pour un point, issus de la même analyse CaLDAS que
/// la couche « Neige au sol » par ville.
#[derive(Debug, Clone)]
pub struct SnowPoint {
    pub source: String,
    pub depth_cm: f64,
    pub measured_at: DateTime<Utc>,
    pub distance_m: f64,
}

/// Enregistre la dernière grille d'analyse (une seule ligne conservée).
pub async fn save_snow_grid(
    conn: &PgPool,
    source: &str,
    measured_at: DateTime<Utc>,
    grid: &SnowGrid,
) -> Result<(), sqlx::Error> {
    let pixels = grid.pixels_as_bytes();
    sqlx::query(
        r#"
        INSERT INTO snow_analysis_grid (
            id,
            source,
            measured_at,
            width,
            height,
            grid_left,
            top,
            pixel_width,
            pixel_height,
            pixels,
            imported_at
        )
        VALUES (1, $1, $2, $3, $4, $5, $6, $7, $8, $9, now())
        ON CONFLICT (id) DO UPDATE SET
            source = EXCLUDED.source,
            measured_at = EXCLUDED.measured_at,
            width = EXCLUDED.width,
            height = EXCLUDED.height,
            grid_left = EXCLUDED.grid_left,
            top = EXCLUDED.top,
            pixel_width = EXCLUDED.pixel_width,
            pixel_height = EXCLUDED.pixel_height,
            pixels = EXCLUDED.pixels,
            imported_at = now()
        "#,
    )
    .bind(source)
    .bind(measured_at)
    .bind(grid.width as i32)
    .bind(grid.height as i32)
    .bind(grid.left)
    .bind(grid.top)
    .bind(grid.pixel_width)
    .bind(grid.pixel_height)
    .bind(pixels)
    .execute(conn)
    .await?;
    Ok(())
}

/// Indique si une grille CaLDAS a déjà été enregistrée.
pub async fn snow_analysis_available(conn: &PgPool) -> bool {
    sqlx::query_scalar::<_, bool>(
        "SELECT EXISTS(SELECT 1 FROM snow_analysis_grid WHERE id = 1)",
    )
    .fetch_one(conn)
    .await
    .unwrap_or(false)
}

/// Échantillonne la grille CaLDAS enregistrée au point demandé.
pub async fn snow_at_point(conn: &PgPool, lng: f64, lat: f64) -> Option<SnowPoint> {
    let row = match sqlx::query_as::<_, SnowAnalysisRow>(
        r#"
        SELECT
            source,
            measured_at,
            width,
            height,
            grid_left,
            top,
            pixel_width,
            pixel_height,
            pixels
        FROM snow_analysis_grid
        WHERE id = 1
        "#,
    )
    .fetch_optional(conn)
    .await
    {
        Ok(row) => row?,
        Err(error) => {
            eprintln!("Error getting snow analysis grid: {}", error);
            return None;
        }
    };

    let grid = SnowGrid::from_bytes(
        row.width.max(0) as usize,
        row.height.max(0) as usize,
        row.grid_left,
        row.top,
        row.pixel_width,
        row.pixel_height,
        &row.pixels,
    )?;
    let sample = grid.sample(lng, lat)?;
    let distance_m = distance_meters(lat, lng, sample.cell_lat, sample.cell_lon);

    Some(SnowPoint {
        source: row.source,
        depth_cm: sample.depth_cm,
        measured_at: row.measured_at,
        distance_m,
    })
}
