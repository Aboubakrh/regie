//! Openverse (sons et images libres) et Pixabay (images et vidéos), par HTTPS.
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
    sync::{Mutex, PoisonError},
    time::{Duration, Instant},
};

use serde_json::{Value, json};
use ureq::{Agent, Body, http::Response};

use crate::{
    application::ports::OnlineCatalog,
    domain::{
        error::{Error, Result},
        online::{Found, Medium, Page, Query},
        settings::Settings,
    },
};

const OPENVERSE: &str = "https://api.openverse.org/v1";
const PIXABAY: &str = "https://pixabay.com/api";
const PER_PAGE: usize = 20;
/// Une réponse de recherche reste petite.
const ANSWER: u64 = 4 << 20;

pub struct Web {
    agent: Agent,
    openverse: String,
    pixabay: String,
    token: Mutex<Option<(String, String, Instant)>>,
}

fn offline(_: impl ToString) -> Error {
    Error::Invalid("Pas de réponse d’Internet. Vérifie ta connexion, puis réessaie.".into())
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().trim().to_owned()
}

fn number(value: &Value) -> u32 {
    value.as_u64().and_then(|n| u32::try_from(n).ok()).unwrap_or(0)
}

fn read(response: Response<Body>) -> Result<Value> {
    let mut data = Vec::new();
    response.into_body().into_reader().take(ANSWER).read_to_end(&mut data).map_err(offline)?;
    serde_json::from_slice(&data).map_err(|_| Error::Invalid("Réponse illisible. Réessaie plus tard.".into()))
}

/// Recherches encore permises, d'après les en-têtes de la réponse.
fn left(response: &Response<Body>) -> Option<u32> {
    let headers = response.headers().iter();
    let counts = headers.filter(|(name, _)| {
        let name = name.as_str();
        name.starts_with("x-ratelimit-available") && name.contains("search")
    });
    counts.filter_map(|(_, value)| value.to_str().ok()?.trim().parse().ok()).min()
}

impl Default for Web {
    fn default() -> Self {
        Self::new()
    }
}

impl Web {
    pub fn new() -> Self {
        Self::at(OPENVERSE, PIXABAY, true)
    }

    /// `secure` refuse toute adresse sans HTTPS, même après une redirection.
    pub fn at(openverse: &str, pixabay: &str, secure: bool) -> Self {
        let agent = Agent::config_builder()
            .https_only(secure)
            .user_agent("desktop-video-editor/1.0")
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(12)))
            .timeout_recv_response(Some(Duration::from_secs(25)))
            .timeout_recv_body(Some(Duration::from_secs(300)))
            .build()
            .into();
        Self { agent, openverse: openverse.into(), pixabay: pixabay.into(), token: Mutex::default() }
    }

    fn token(&self, access: &Settings) -> Result<Option<String>> {
        if access.openverse_id.is_empty() || access.openverse_secret.is_empty() {
            return Ok(None);
        }
        let mut kept = self.token.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((id, token, until)) = kept.as_ref()
            && *id == access.openverse_id
            && *until > Instant::now()
        {
            return Ok(Some(token.clone()));
        }
        let form = [
            ("grant_type", "client_credentials"),
            ("client_id", access.openverse_id.as_str()),
            ("client_secret", access.openverse_secret.as_str()),
        ];
        let response =
            self.agent.post(format!("{}/auth_tokens/token/", self.openverse)).send_form(form).map_err(offline)?;
        if !response.status().is_success() {
            return Err(Error::Invalid("Openverse refuse ton accès. Crée-le de nouveau dans les Paramètres.".into()));
        }
        let answer = read(response)?;
        let token = text(&answer["access_token"]);
        let life = Duration::from_secs(answer["expires_in"].as_u64().unwrap_or(600).saturating_sub(60));
        *kept = Some((access.openverse_id.clone(), token.clone(), Instant::now() + life));
        Ok(Some(token))
    }

    fn openverse(&self, query: &Query, access: &Settings) -> Result<Page> {
        let kind = if query.medium == Medium::Image { "images" } else { "audio" };
        let mut request = self
            .agent
            .get(format!("{}/{kind}/", self.openverse))
            .query("q", query.english())
            .query("page", query.page.to_string())
            .query("page_size", PER_PAGE.to_string())
            .query("license", if query.credited || query.medium == Medium::Music { "cc0,pdm,by" } else { "cc0,pdm" });
        // Aucune musique de Jamendo ne se passe de crédit. Les bruitages n'ont pas de catégorie chez Openverse : leur provenance les distingue.
        match query.medium {
            Medium::Sound => request = request.query("source", "freesound"),
            Medium::Music => request = request.query("source", "jamendo"),
            // Wikimedia refuse les téléchargements d'une application sans adresse de contact.
            _ => request = request.query("excluded_source", "wikimedia"),
        }
        let token = self.token(access)?;
        if let Some(token) = &token {
            request = request.header("Authorization", format!("Bearer {token}"));
        }
        let response = request.call().map_err(offline)?;
        match response.status().as_u16() {
            200 => {}
            429 if token.is_none() => {
                return Err(Error::Invalid(
                    "Les 10 recherches du jour sont faites. Crée ton accès gratuit dans les Paramètres pour en avoir plus.".into(),
                ));
            }
            429 => return Err(Error::Invalid("Trop de recherches d’un coup. Réessaie dans une minute.".into())),
            code => {
                return Err(Error::Invalid(format!(
                    "Openverse ne répond pas correctement ({code}). Réessaie plus tard."
                )));
            }
        }
        let left = left(&response);
        let answer = read(response)?;
        let results = answer["results"].as_array().cloned().unwrap_or_default();
        Ok(Page {
            more: answer["page_count"].as_u64().unwrap_or(0) > u64::from(query.page),
            found: results.iter().filter_map(|r| from_openverse(r, query.medium)).collect(),
            left,
        })
    }

    fn pixabay(&self, query: &Query, access: &Settings) -> Result<Page> {
        let video = query.medium == Medium::Video;
        let response = self
            .agent
            .get(format!("{}/{}", self.pixabay, if video { "videos/" } else { "" }))
            .query("key", &access.pixabay_key)
            .query("q", &query.text)
            .query("lang", "fr")
            .query("safesearch", "true")
            .query("page", query.page.to_string())
            .query("per_page", PER_PAGE.to_string())
            .call()
            .map_err(offline)?;
        match response.status().as_u16() {
            200 => {}
            429 => return Err(Error::Invalid("Trop de recherches d’un coup. Réessaie dans une minute.".into())),
            400 | 401 | 403 => {
                return Err(Error::Invalid("Pixabay refuse ta clé. Vérifie-la dans les Paramètres.".into()));
            }
            code => {
                return Err(Error::Invalid(format!(
                    "Pixabay ne répond pas correctement ({code}). Réessaie plus tard."
                )));
            }
        }
        let answer = read(response)?;
        let hits = answer["hits"].as_array().cloned().unwrap_or_default();
        Ok(Page {
            more: answer["totalHits"].as_u64().unwrap_or(0) > u64::from(query.page) * PER_PAGE as u64,
            found: hits.iter().filter_map(|h| from_pixabay(h, query.medium)).collect(),
            left: None,
        })
    }
}

fn from_openverse(r: &Value, medium: Medium) -> Option<Found> {
    let sound = medium != Medium::Image;
    let known: &[&str] =
        if sound { &["mp3", "wav", "ogg", "flac", "m4a"] } else { &["jpg", "jpeg", "png", "webp", "gif"] };
    let url = text(&r["url"]);
    let kind = match text(&r["filetype"]).to_lowercase().as_str() {
        "mp31" | "mp32" => "mp3".into(),
        "ogx" | "oga" | "opus" => "ogg".into(),
        other => other.to_owned(),
    };
    let end = url.rsplit_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    // Un format inconnu, comme le SVG, ne se lit pas dans l'atelier.
    let extension = match [&kind, &end].into_iter().find(|e| known.contains(&e.as_str())) {
        Some(extension) => extension.clone(),
        None if kind.is_empty() => known[0].into(),
        None => return None,
    };
    let duration_ms = r["duration"].as_u64().unwrap_or(0);
    let (title, author) = (text(&r["title"]), text(&r["creator"]));
    // « Porte.wav » est servi en MP3 : l'ancienne extension tromperait.
    let title = match title.rsplit_once('.') {
        Some((name, end)) if known.contains(&end.to_lowercase().as_str()) => name.trim().to_owned(),
        _ => title,
    };
    let title = if title.is_empty() { "Sans titre".into() } else { title };
    let (code, version, page) = (text(&r["license"]), text(&r["license_version"]), text(&r["foreign_landing_url"]));
    let free = matches!(code.as_str(), "cc0" | "pdm");
    let license = match code.as_str() {
        "cc0" => "CC0".into(),
        "pdm" => "Domaine public".into(),
        other => format!("CC {} {version}", other.to_uppercase()).trim().to_owned(),
    };
    let author_shown = if author.is_empty() { "auteur inconnu" } else { &author };
    Some(Found {
        id: format!("ov-{}", text(&r["id"])),
        medium,
        credit: if free { String::new() } else { format!("« {title} » par {author_shown}, {license}, {page}") },
        title,
        author,
        license,
        page,
        duration_ms,
        width: number(&r["width"]),
        height: number(&r["height"]),
        tags: tags(r["tags"].as_array().into_iter().flatten().map(|t| text(&t["name"]))),
        url,
        preview: String::new(),
        thumbnail: if sound { String::new() } else { text(&r["thumbnail"]) },
        extension,
    })
}

fn from_pixabay(h: &Value, medium: Medium) -> Option<Found> {
    let names = text(&h["tags"]);
    let mut words: Vec<&str> = names.split(',').map(str::trim).filter(|w| !w.is_empty()).collect();
    let title = if words.is_empty() { "Pixabay".into() } else { words[..words.len().min(3)].join(", ") };
    words.dedup();
    let base = |prefix: &str| Found {
        id: format!("{prefix}-{}", h["id"]),
        medium,
        title: title.clone(),
        author: text(&h["user"]),
        license: "Pixabay".into(),
        credit: String::new(),
        page: text(&h["pageURL"]),
        duration_ms: h["duration"].as_u64().unwrap_or(0) * 1_000,
        width: number(&h["imageWidth"]),
        height: number(&h["imageHeight"]),
        tags: tags(words.iter().map(|w| (*w).to_owned())),
        url: text(&h["largeImageURL"]),
        preview: text(&h["webformatURL"]),
        thumbnail: text(&h["previewURL"]),
        extension: "jpg".into(),
    };
    if medium == Medium::Image {
        let mut found = base("pi");
        // Un dessin détouré garde sa transparence.
        if found.url.to_lowercase().ends_with(".png") {
            found.extension = "png".into();
        }
        return (!found.url.is_empty()).then_some(found);
    }
    let films = &h["videos"];
    let there = |name: &str| !text(&films[name]["url"]).is_empty();
    // Au-delà de 1080p, le fichier pèse beaucoup pour rien.
    let side = |name: &str| number(&films[name]["width"]).min(number(&films[name]["height"]));
    let best = ["large", "medium", "small", "tiny"].into_iter().filter(|n| there(n)).max_by_key(|n| match side(n) {
        s @ 0..=1_080 => s,
        _ => 1,
    })?;
    let light = ["tiny", "small", "medium"].into_iter().find(|n| there(n)).unwrap_or(best);
    let mut found = base("pv");
    found.url = text(&films[best]["url"]);
    (found.width, found.height) = (number(&films[best]["width"]), number(&films[best]["height"]));
    found.preview = text(&films[light]["url"]);
    found.thumbnail = text(&films[light]["thumbnail"]);
    found.extension = "mp4".into();
    Some(found)
}

fn tags(names: impl Iterator<Item = String>) -> Vec<String> {
    let mut all: Vec<String> = Vec::new();
    for name in names.map(|n| n.to_lowercase()).filter(|n| (2..=30).contains(&n.chars().count())) {
        if !all.contains(&name) {
            all.push(name);
        }
    }
    all.truncate(12);
    all
}

impl OnlineCatalog for Web {
    fn search(&self, query: &Query, access: &Settings) -> Result<Page> {
        match query.medium {
            Medium::Video if access.pixabay_key.is_empty() => Err(Error::Invalid(
                "Les vidéos demandent une clé Pixabay gratuite, à coller dans les Paramètres.".into(),
            )),
            Medium::Image | Medium::Video if !access.pixabay_key.is_empty() => self.pixabay(query, access),
            _ => self.openverse(query, access),
        }
    }

    fn download(&self, url: &str, limit: u64, target: &Path) -> Result<()> {
        let response = self.agent.get(url).call().map_err(offline)?;
        if response.status().as_u16() != 200 {
            return Err(Error::Invalid("Ce fichier n’est plus en ligne. Choisis-en un autre.".into()));
        }
        let expected = response.headers().get("content-length").and_then(|v| v.to_str().ok()?.parse::<u64>().ok());
        let mut body = response.into_body().into_reader().take(limit + 1);
        let mut file = File::create(target).map_err(|e| Error::File(e.to_string()))?;
        let size = io::copy(&mut body, &mut file).map_err(offline)?;
        if size > limit {
            return Err(Error::Invalid("Ce fichier est trop lourd. Choisis-en un autre.".into()));
        }
        if size == 0 || expected.is_some_and(|e| e > size) {
            return Err(offline(""));
        }
        Ok(())
    }

    fn register(&self, email: &str) -> Result<(String, String)> {
        // Openverse exige un nom d'application unique.
        let name = format!("Desktop video editor {:08x}", rand::random::<u32>());
        let request = json!({
            "name": name, "email": email,
            "description": "Personal desktop video editor. Its single user searches openly licensed sounds and images for their videos.",
        });
        let response = self
            .agent
            .post(format!("{}/auth_tokens/register/", self.openverse))
            .header("Content-Type", "application/json")
            .send(request.to_string())
            .map_err(offline)?;
        if !response.status().is_success() {
            return Err(Error::Invalid(
                "Openverse n’a pas accepté la demande. Vérifie l’adresse, puis réessaie.".into(),
            ));
        }
        let answer = read(response)?;
        let access = (text(&answer["client_id"]), text(&answer["client_secret"]));
        if access.0.is_empty() || access.1.is_empty() {
            return Err(Error::Invalid("Réponse illisible. Réessaie plus tard.".into()));
        }
        Ok(access)
    }
}
