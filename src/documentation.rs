use askama::Template;
use axum::{
    http::{header, HeaderValue, StatusCode},
    response::{IntoResponse, Response},
};
use pulldown_cmark::{html, Options, Parser};
use std::fs;

const DOCUMENTATION_PATH: &str = "pub/documentation.md";

#[derive(Template)]
#[template(path = "documentation.html", escape = "none")]
pub struct DocumentationTemplate<'a> {
    pub content: &'a str,
}

/// Convertit le Markdown de la documentation en HTML.
pub fn markdown_to_html(markdown: &str) -> String {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_FOOTNOTES);

    let parser = Parser::new_ext(markdown, options);
    let mut output = String::new();
    html::push_html(&mut output, parser);
    output
}

/// Sert la page de documentation. Le fichier Markdown est relu à chaque
/// requête : une modification de `pub/documentation.md` est visible sans
/// redémarrage.
pub async fn documentation() -> Response {
    let markdown = match fs::read_to_string(DOCUMENTATION_PATH) {
        Ok(markdown) => markdown,
        Err(error) => {
            eprintln!("Documentation: lecture de {} impossible: {:#}", DOCUMENTATION_PATH, error);
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Documentation indisponible pour le moment.",
            )
                .into_response();
        }
    };

    let content = markdown_to_html(&markdown);
    let page = DocumentationTemplate { content: &content };

    match page.render() {
        Ok(html) => Response::builder()
            .status(StatusCode::OK)
            .header(header::CONTENT_TYPE, "text/html; charset=utf-8")
            .header(
                header::CACHE_CONTROL,
                HeaderValue::from_static("no-cache, must-revalidate"),
            )
            .body(html.into())
            .unwrap(),
        Err(error) => {
            eprintln!("Documentation: rendu HTML impossible: {:#}", error);
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                "Documentation indisponible pour le moment.",
            )
                .into_response()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn convertit_le_markdown_en_html() {
        let html = markdown_to_html(
            "# Titre\n\n\ntexte **gras** et [lien](https://example.org)\n\n\n- un\n- deux\n",
        );
        assert!(html.contains("<h1>Titre</h1>"));
        assert!(html.contains("<strong>gras</strong>"));
        assert!(html.contains(r#"<a href="https://example.org">lien</a>"#));
        assert!(html.contains("<ul>"));
    }

    #[test]
    fn convertit_les_tableaux_et_le_code() {
        let html = markdown_to_html(
            "| Colonne A | Colonne B |\n| --- | --- |\n| 1 | 2 |\n\n```sh\ncargo run\n```\n",
        );
        assert!(html.contains("<table>"));
        assert!(html.contains("<th>Colonne A</th>"));
        assert!(html.contains("<td>1</td>"));
        assert!(html.contains("<pre><code class=\"language-sh\">cargo run"));
    }
}
