use geojson::GeoJson;
use sqlx::postgres::Postgres;
use std::str::FromStr;
use std::time::Duration;
use time::OffsetDateTime;

use super::road_work_import::replace_road_works;

// Couche « Rue en Chantier / Street under construction » du service public de
// Westmount. L'URL est millésimée : à mettre à jour chaque année (le service
// 2025 existe aussi sous InfoTravauxPublic2025).
//
// Attention : cette couche ne contient souvent qu'une ligne droite entre le
// début et la fin de la rue (ex. Mountain n'a que deux points et coupe les
// îlots). On la recale sur le réseau routier OSM (table transportation), qui
// est aussi celui du fond de carte, pour que la ligne reste alignée avec la
// chaussée.
const ROAD_WORK_URL: &str = "https://cartes.westmount.org/server/rest/services/InfoTravauxPublic2026/FeatureServer/7/query";

// Etat : 1 = à venir, 2 = en cours, 3 = terminé. On ne garde que l'état 2.
const ACTIVE_WORKS_FILTER: &str = "Etat = 2";
const SOURCE: &str = "westmount";

// Le serveur ArcGIS de Westmount gèle parfois les connexions pendant une à
// deux minutes : la connexion TCP/TLS s'établit, puis aucune réponse n'arrive.
// Une requête suivante réussit généralement. Sans nouvelle tentative, l'import
// échouait et une alerte était publiée alors que les données restaient
// récupérables peu après.
const REQUEST_TIMEOUT: Duration = Duration::from_secs(60);
const MAX_ATTEMPTS: usize = 4;
const RETRY_DELAYS: [Duration; MAX_ATTEMPTS - 1] = [
    Duration::from_secs(5),
    Duration::from_secs(20),
    Duration::from_secs(60),
];

/// Décrit une erreur reqwest avec sa chaîne de causes, car son affichage seul
/// (« error sending request for url ») ne dit pas s'il s'agit d'un délai
/// dépassé, d'un échec DNS ou d'une connexion interrompue.
fn describe_error(error: &reqwest::Error) -> String {
    let mut description = error.to_string();
    if error.is_timeout() {
        description.push_str(" (timeout)");
    } else if error.is_connect() {
        description.push_str(" (connect)");
    } else if error.is_body() {
        description.push_str(" (body)");
    }

    let mut source = std::error::Error::source(error);
    while let Some(cause) = source {
        description.push_str(&format!(": {}", cause));
        source = cause.source();
    }
    description
}

/// Télécharge une FeatureCollection GeoJSON et renvoie le corps brut ainsi que
/// le nombre d'éléments, pour pouvoir l'injecter directement dans PostGIS.
///
/// Les erreurs réseau et les réponses 5xx/429 sont retentées : le service de
/// Westmount est régulièrement lent ou momentanément indisponible.
async fn fetch_feature_collection(
    client: &reqwest::Client,
    url: &str,
    params: &[(&str, &str)],
) -> Option<(String, usize)> {
    fetch_feature_collection_with_delays(client, url, params, &RETRY_DELAYS).await
}

/// Variante avec délais injectables, pour les tests.
async fn fetch_feature_collection_with_delays(
    client: &reqwest::Client,
    url: &str,
    params: &[(&str, &str)],
    retry_delays: &[Duration],
) -> Option<(String, usize)> {
    let max_attempts = retry_delays.len() + 1;

    for attempt in 1..=max_attempts {
        if attempt > 1 {
            let delay = retry_delays[attempt - 2];
            println!(
                "Retrying {} in {}s (attempt {}/{})",
                url,
                delay.as_secs(),
                attempt,
                max_attempts
            );
            tokio::time::sleep(delay).await;
        }

        let response = match client.get(url).query(params).send().await {
            Ok(response) => response,
            Err(e) => {
                println!(
                    "Error fetching {} (attempt {}/{}): {}",
                    url,
                    attempt,
                    max_attempts,
                    describe_error(&e)
                );
                continue;
            }
        };

        let status = response.status();
        if !status.is_success() {
            println!(
                "Request to {} failed with status {} (attempt {}/{})",
                url, status, attempt, max_attempts
            );
            if status.is_server_error() || status == reqwest::StatusCode::TOO_MANY_REQUESTS {
                continue;
            }
            return None;
        }

        let body = match response.text().await {
            Ok(body) => body,
            Err(e) => {
                println!(
                    "Error reading response from {} (attempt {}/{}): {}",
                    url,
                    attempt,
                    max_attempts,
                    describe_error(&e)
                );
                continue;
            }
        };

        return match GeoJson::from_str(&body) {
            Ok(GeoJson::FeatureCollection(collection)) => {
                Some((body, collection.features.len()))
            }
            Ok(_) => {
                println!(
                    "Unexpected geojson from {}: expected a FeatureCollection",
                    url
                );
                None
            }
            Err(e) => {
                println!("Error parsing geojson from {}: {}", url, e);
                None
            }
        };
    }

    println!("Giving up on {} after {} attempts", url, max_attempts);
    None
}

/// Télécharge les rues en chantier actives de Westmount, les recale sur le
/// réseau routier OSM et remplace les travaux précédemment importés pour cette
/// source.
pub async fn fetch_westmount_data(conn: &sqlx::Pool<Postgres>) {
    let client = match reqwest::Client::builder()
        .timeout(REQUEST_TIMEOUT)
        .user_agent(concat!("veloinfo/", env!("CARGO_PKG_VERSION")))
        .build()
    {
        Ok(client) => client,
        Err(e) => {
            println!("Error building westmount http client: {}", e);
            return;
        }
    };

    let (works_json, works_count) = match fetch_feature_collection(
        &client,
        ROAD_WORK_URL,
        &[
            ("where", ACTIVE_WORKS_FILTER),
            ("outFields", "*"),
            ("returnGeometry", "true"),
            ("f", "geojson"),
        ],
    )
    .await
    {
        Some(result) => result,
        None => return,
    };

    // Les lignes de la couche 7 n'ont pas de dates : on utilise la date du jour,
    // comme l'import de Montréal qui renseigne des dates fixes.
    let today = OffsetDateTime::now_utc().date();

    match replace_road_works(conn, SOURCE, &works_json, today).await {
        Some(inserted) => println!(
            "Done fetching westmount data ({} road works from {} source features)",
            inserted, works_count
        ),
        None => println!("Error replacing westmount road works"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::{TcpListener, TcpStream};

    async fn respond(stream: &mut TcpStream, status: &str, body: &str) {
        let mut request = [0u8; 1024];
        let _ = stream.read(&mut request).await;
        let response = format!(
            "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            status,
            body.len(),
            body
        );
        stream.write_all(response.as_bytes()).await.unwrap();
    }

    #[tokio::test]
    async fn retente_apres_une_erreur_serveur() {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let body = r#"{"type":"FeatureCollection","features":[{"type":"Feature","geometry":{"type":"Point","coordinates":[0,0]},"properties":{}}]}"#;

        let server = tokio::spawn(async move {
            let (mut first, _) = listener.accept().await.unwrap();
            respond(&mut first, "503 Service Unavailable", "").await;
            let (mut second, _) = listener.accept().await.unwrap();
            respond(&mut second, "200 OK", body).await;
        });

        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(5))
            .build()
            .unwrap();

        let result = fetch_feature_collection_with_delays(
            &client,
            &format!("http://{}", address),
            &[],
            &[Duration::ZERO],
        )
        .await;

        server.await.unwrap();
        let (json, count) = result.expect("la deuxième tentative doit réussir");
        assert_eq!(count, 1);
        assert!(json.contains("FeatureCollection"));
    }
}
