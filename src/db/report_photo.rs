use crate::utils::image;
use serde::Serialize;
use sqlx::types::chrono::{DateTime, Utc};
use sqlx::{PgPool, Row};

#[allow(dead_code)]
#[derive(Debug, Clone, sqlx::FromRow)]
pub struct ReportPhoto {
    pub id: i32,
    pub report_id: i32,
    pub comment_id: Option<i32>,
    pub filename: String,
    pub thumb_filename: String,
    pub map_filename: String,
    pub width: i32,
    pub height: i32,
    pub position: i16,
    pub created_at: DateTime<Utc>,
}

/// Représentation envoyée au navigateur.
#[derive(Debug, Clone, Serialize)]
pub struct PhotoView {
    pub id: i32,
    pub url: String,
    pub thumb_url: String,
    pub map_url: String,
    pub width: i32,
    pub height: i32,
}

impl ReportPhoto {
    pub fn view(&self) -> PhotoView {
        PhotoView {
            id: self.id,
            url: format!("/images/{}", self.filename),
            thumb_url: format!("/images/{}", self.thumb_filename),
            map_url: format!("/images/{}", self.map_filename),
            width: self.width,
            height: self.height,
        }
    }
}

pub fn views(photos: &[ReportPhoto]) -> Vec<PhotoView> {
    photos.iter().map(ReportPhoto::view).collect()
}

/// Photos attachées directement à un signalement (hors commentaires).
pub async fn get_for_report(
    report_id: i32,
    conn: &PgPool,
) -> Result<Vec<ReportPhoto>, sqlx::Error> {
    sqlx::query_as(
        r#"SELECT id, report_id, comment_id, filename, thumb_filename, map_filename,
                  width, height, position, created_at
           FROM report_photo
           WHERE report_id = $1 AND comment_id IS NULL
           ORDER BY position, id"#,
    )
    .bind(report_id)
    .fetch_all(conn)
    .await
}

/// Toutes les photos d'un signalement, commentaires compris.
pub async fn get_all_for_report(
    report_id: i32,
    conn: &PgPool,
) -> Result<Vec<ReportPhoto>, sqlx::Error> {
    sqlx::query_as(
        r#"SELECT id, report_id, comment_id, filename, thumb_filename, map_filename,
                  width, height, position, created_at
           FROM report_photo
           WHERE report_id = $1
           ORDER BY comment_id NULLS FIRST, position, id"#,
    )
    .bind(report_id)
    .fetch_all(conn)
    .await
}

pub async fn insert(
    report_id: i32,
    comment_id: Option<i32>,
    filename: &str,
    thumb_filename: &str,
    map_filename: &str,
    width: i32,
    height: i32,
    position: i16,
    conn: &PgPool,
) -> Result<ReportPhoto, sqlx::Error> {
    sqlx::query_as(
        r#"INSERT INTO report_photo
               (report_id, comment_id, filename, thumb_filename, map_filename, width, height, position)
           VALUES ($1, $2, $3, $4, $5, $6, $7, $8)
           RETURNING id, report_id, comment_id, filename, thumb_filename, map_filename,
                     width, height, position, created_at"#,
    )
    .bind(report_id)
    .bind(comment_id)
    .bind(filename)
    .bind(thumb_filename)
    .bind(map_filename)
    .bind(width)
    .bind(height)
    .bind(position)
    .fetch_one(conn)
    .await
}

/// Enregistre une liste de photos téléversées pour un signalement ou un commentaire.
///
/// Les photos invalides sont ignorées (journalisées) sans faire échouer les
/// autres. Retourne les photos effectivement enregistrées.
pub async fn save_uploaded_photos(
    report_id: i32,
    comment_id: Option<i32>,
    uploads: Vec<Vec<u8>>,
    conn: &PgPool,
) -> Vec<ReportPhoto> {
    let mut saved = Vec::new();
    let mut position = 0i16;

    for bytes in uploads.into_iter().take(image::MAX_PHOTOS_PER_TARGET) {
        if bytes.is_empty() {
            continue;
        }
        let processed = match image::process_image_async(bytes).await {
            Ok(processed) => processed,
            Err(error) => {
                eprintln!(
                    "Photo ignorée pour le signalement {} (commentaire {:?}): {:#}",
                    report_id, comment_id, error
                );
                continue;
            }
        };

        let names = image::photo_filenames(report_id, comment_id);
        if let Err(error) = write_photo_files(&names, &processed).await {
            eprintln!(
                "Erreur d'écriture des fichiers photo pour le signalement {}: {:#}",
                report_id, error
            );
            continue;
        }

        match insert(
            report_id,
            comment_id,
            &names.filename,
            &names.thumb_filename,
            &names.map_filename,
            processed.width as i32,
            processed.height as i32,
            position,
            conn,
        )
        .await
        {
            Ok(photo) => {
                saved.push(photo);
                position += 1;
            }
            Err(error) => {
                eprintln!(
                    "Erreur d'enregistrement de la photo du signalement {}: {:#}",
                    report_id, error
                );
            }
        }
    }

    saved
}

async fn write_photo_files(
    names: &image::PhotoFilenames,
    processed: &image::ProcessedImage,
) -> std::io::Result<()> {
    tokio::fs::create_dir_all(image::image_dir()).await?;
    tokio::fs::write(image::image_path(&names.filename), &processed.full).await?;
    tokio::fs::write(image::image_path(&names.thumb_filename), &processed.thumb).await?;
    tokio::fs::write(image::image_path(&names.map_filename), &processed.map).await?;
    Ok(())
}

/// Génère les vignettes carte manquantes (photos migrées ou anciennes) et
/// s'assure que les dimensions sont connues lorsque c'est possible.
pub async fn ensure_map_thumbnails(conn: &PgPool) {
    let photos: Vec<ReportPhoto> = match sqlx::query_as(
        r#"SELECT id, report_id, comment_id, filename, thumb_filename, map_filename,
                  width, height, position, created_at
           FROM report_photo
           ORDER BY id"#,
    )
    .fetch_all(conn)
    .await
    {
        Ok(photos) => photos,
        Err(error) => {
            eprintln!("Photos: lecture impossible pour les vignettes carte: {:#}", error);
            return;
        }
    };

    for photo in photos {
        let map_path = image::image_path(&photo.map_filename);
        if tokio::fs::try_exists(&map_path).await.unwrap_or(false) {
            continue;
        }
        let full_path = image::image_path(&photo.filename);
        let thumb_path = image::image_path(&photo.thumb_filename);
        let source = if tokio::fs::try_exists(&full_path).await.unwrap_or(false) {
            full_path
        } else {
            thumb_path
        };
        let bytes = match tokio::fs::read(&source).await {
            Ok(bytes) => bytes,
            Err(error) => {
                eprintln!(
                    "Photos: source introuvable pour la vignette carte {}: {:#}",
                    photo.map_filename, error
                );
                continue;
            }
        };
        match image::make_map_thumbnail_async(bytes).await {
            Ok(map) => {
                if let Err(error) = tokio::fs::write(&map_path, map).await {
                    eprintln!(
                        "Photos: écriture de la vignette carte {} impossible: {:#}",
                        photo.map_filename, error
                    );
                }
            }
            Err(error) => eprintln!(
                "Photos: génération de la vignette carte {} impossible: {:#}",
                photo.map_filename, error
            ),
        }
    }

    // Complète les dimensions manquantes pour les photos migrées.
    if let Ok(rows) = sqlx::query(
        "SELECT id, filename FROM report_photo WHERE width = 0 OR height = 0",
    )
    .fetch_all(conn)
    .await
    {
        for row in rows {
            let id: i32 = row.get(0);
            let filename: String = row.get(1);
            let path = image::image_path(&filename);
            let Ok(bytes) = tokio::fs::read(&path).await else {
                continue;
            };
            let dimensions = tokio::task::spawn_blocking(move || -> Option<(u32, u32)> {
                let image = image::decode_image(&bytes).ok()?;
                Some((image.width(), image.height()))
            })
            .await
            .ok()
            .flatten();
            if let Some((width, height)) = dimensions {
                let _ = sqlx::query(
                    "UPDATE report_photo SET width = $1, height = $2 WHERE id = $3",
                )
                .bind(width as i32)
                .bind(height as i32)
                .bind(id)
                .execute(conn)
                .await;
            }
        }
    }
}
