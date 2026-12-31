//! La page de Régie pour téléphone, servie sur le réseau local.
//! N'écoute que si un téléphone est accepté ou attendu.
use std::{
    io::{self, Read},
    net::IpAddr,
    sync::{
        Arc, Mutex,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};

use chrono::Utc;
use qrcodegen::{QrCode, QrCodeEcc};
use serde::Serialize;
use serde_json::{Value, json};
use tiny_http::{Method, Request, Response, Server};

use super::{
    media_server::{Files, header, name_in, send_file},
    sync_engine::{local_ip, tailscale_ip},
};
use crate::{
    application::{
        news::News,
        phones::{Phones, STREAM, Signed, digest},
        remote::{Answer, Remote},
    },
    domain::error::{Error, Result},
};

/// Toujours le même : la page gardée sur l'écran d'accueil du téléphone reste bonne.
pub const PORT: u16 = 47_616;
const PAGE: &str = "telephone.html";
const LARGEST_REQUEST: u64 = 4_000_000;
const PATIENCE: Duration = Duration::from_secs(25);
const MOST_REQUESTS: usize = 80;
const RULES: &str = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: blob:; \
    media-src 'self'; font-src 'self' data:; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

/// Un fichier de la page et son type, par son chemin.
pub type Pages = Box<dyn Fn(&str) -> Option<(Vec<u8>, String)> + Send + Sync>;

/// De quoi relier un téléphone.
#[derive(Serialize)]
pub struct Invitation {
    pub url: String,
    /// Adresse à saisir quand on ne peut pas viser le code. Sans le secret.
    pub address: String,
    /// Côté du code QR, en carrés, et tracé des carrés noirs.
    pub size: i32,
    pub path: String,
    /// Commande qui ouvre le pare-feu de ce PC, s'il est actif.
    pub firewall: Option<String>,
    /// Tailscale est connecté : le téléphone peut aussi passer par lui.
    pub tailscale: bool,
}

struct Shared {
    phones: Arc<Phones>,
    remote: Remote,
    news: Arc<News>,
    files: Files,
    pages: Pages,
    busy: AtomicUsize,
}

pub struct PhoneServer {
    shared: Arc<Shared>,
    port: u16,
    running: Mutex<Option<(Arc<Server>, u16)>>,
}

impl PhoneServer {
    pub fn new(
        phones: Arc<Phones>,
        remote: Remote,
        news: Arc<News>,
        files: Files,
        pages: Pages,
        port: u16,
    ) -> Result<Self> {
        let shared = Arc::new(Shared { phones, remote, news, files, pages, busy: AtomicUsize::new(0) });
        let server = Self { shared, port, running: Mutex::default() };
        if !server.shared.phones.is_empty() {
            server.start()?;
        }
        Ok(server)
    }

    /// Port ouvert, le même tant que le serveur tourne.
    pub fn start(&self) -> Result<u16> {
        let mut running = self.running.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, port)) = &*running {
            return Ok(*port);
        }
        let server = Server::http(("0.0.0.0", self.port))
            .or_else(|_| Server::http(("0.0.0.0", 0)))
            .map_err(|e| Error::File(e.to_string()))?;
        let server = Arc::new(server);
        let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or_default();
        *running = Some((server.clone(), port));
        let shared = self.shared.clone();
        thread::spawn(move || {
            for request in server.incoming_requests() {
                if shared.busy.fetch_add(1, Ordering::Relaxed) >= MOST_REQUESTS {
                    shared.busy.fetch_sub(1, Ordering::Relaxed);
                    let _ = say(request, 503, "Trop de demandes à la fois");
                    continue;
                }
                let shared = shared.clone();
                thread::spawn(move || {
                    // Une erreur ici veut dire que le téléphone a interrompu sa demande.
                    let _ = shared.answer(request);
                    shared.busy.fetch_sub(1, Ordering::Relaxed);
                });
            }
        });
        Ok(port)
    }

    fn stop(&self) {
        if let Some((server, _)) = self.running.lock().unwrap_or_else(|e| e.into_inner()).take() {
            server.unblock();
        }
    }

    /// `anywhere` : par Tailscale, hors de la maison aussi. Sinon par le Wi-Fi.
    pub fn invite(&self, anywhere: bool) -> Result<Invitation> {
        let away = tailscale_ip();
        let ip = if anywhere {
            away.ok_or_else(|| Error::Invalid("Tailscale n’est pas connecté sur ce PC".into()))?
        } else {
            local_ip()
                .filter(|ip| !ip.is_loopback())
                .ok_or_else(|| Error::Invalid("Ce PC n’est relié à aucun réseau".into()))?
        };
        let port = self.start()?;
        let address = format!("http://{ip}:{port}");
        // Ce qui suit le dièse reste dans le téléphone : jamais envoyé au serveur.
        let url = format!("{address}/#{}", self.shared.phones.invite());
        let code = QrCode::encode_text(&url, QrCodeEcc::Medium).map_err(|e| Error::Invalid(e.to_string()))?;
        let size = code.size();
        let dark = (0..size).flat_map(|y| (0..size).map(move |x| (x, y))).filter(|(x, y)| code.get_module(*x, *y));
        let path = dark.map(|(x, y)| format!("M{x} {y}h1v1h-1z")).collect();
        Ok(Invitation {
            url,
            address,
            size,
            path,
            firewall: if anywhere { None } else { firewall(ip, port) },
            tailscale: away.is_some(),
        })
    }

    /// Referme la porte si personne n'est venu.
    pub fn close_invitation(&self) {
        self.shared.phones.close_invitation();
        self.rest();
    }

    pub fn forget(&self, id: &str) -> Result<()> {
        self.shared.phones.forget(id)?;
        self.rest();
        Ok(())
    }

    fn rest(&self) {
        if self.shared.phones.is_empty() && !self.shared.phones.invites() {
            self.stop();
        }
    }
}

/// Le pare-feu d'Ubuntu bloque ce qui arrive du réseau. Régie ne le change jamais elle-même.
fn firewall(ip: IpAddr, port: u16) -> Option<String> {
    let IpAddr::V4(ip) = ip else { return None };
    let settings = std::fs::read_to_string("/etc/ufw/ufw.conf").ok()?;
    let active = settings.lines().any(|l| l.trim() == "ENABLED=yes");
    let [a, b, c, _] = ip.octets();
    active.then(|| format!("sudo ufw allow from {a}.{b}.{c}.0/24 to any port {port} proto tcp"))
}

fn given<'a>(request: &'a Request, name: &'static str) -> &'a str {
    request.headers().iter().find(|h| h.field.equiv(name)).map(|h| h.value.as_str()).unwrap_or_default()
}

fn say(request: Request, code: u16, text: &str) -> io::Result<()> {
    request.respond(
        Response::from_string(text)
            .with_status_code(code)
            .with_header(header("Content-Type", "text/plain; charset=utf-8"))
            .with_header(header("Cache-Control", "no-store")),
    )
}

fn give(request: Request, value: &Value) -> io::Result<()> {
    let body = serde_json::to_vec(value)?;
    request.respond(
        Response::from_data(body)
            .with_header(header("Content-Type", "application/json"))
            .with_header(header("Cache-Control", "no-store")),
    )
}

fn finish(request: Request, result: Result<Value>) -> io::Result<()> {
    match result {
        Ok(value) => give(request, &value),
        Err(e) => say(request, 422, &e.to_string()),
    }
}

fn read_body(request: &mut Request) -> io::Result<Vec<u8>> {
    let mut body = Vec::new();
    request.as_reader().take(LARGEST_REQUEST + 1).read_to_end(&mut body)?;
    if body.len() as u64 > LARGEST_REQUEST { Err(io::ErrorKind::FileTooLarge.into()) } else { Ok(body) }
}

impl Shared {
    fn answer(&self, mut request: Request) -> io::Result<()> {
        let url = request.url().to_owned();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let (get, post) = (*request.method() == Method::Get, *request.method() == Method::Post);
        match parts[..] {
            ["heure"] if get => give(request, &json!(Utc::now().timestamp_millis())),
            ["lier"] if post => {
                let asked: Value = serde_json::from_slice(&read_body(&mut request)?).unwrap_or_default();
                let text = |name: &str| asked[name].as_str().unwrap_or_default().to_owned();
                finish(request, self.phones.accept(&text("name"), &text("proof")).map(|id| json!(id)))
            }
            ["media", ticket, "telecharger", id] if get && self.phones.may_read(ticket) => match self.remote.file(id) {
                Ok((file, name)) => download(request, &file, &name),
                Err(e) => say(request, 404, &e.to_string()),
            },
            ["media", ticket, kind, id] if get && self.phones.may_read(ticket) => match self.files.locate(kind, id) {
                Some((file, mime)) => send_file(request, &file, mime, &[]),
                None => say(request, 404, ""),
            },
            ["nouvelles", since] if get => {
                if !self.allows(&request, &digest(b"")) {
                    return refuse(request);
                }
                let bulletin = self.news.wait(since.parse().unwrap_or(0), PATIENCE);
                give(request, &serde_json::to_value(bulletin)?)
            }
            ["action", command] if post => {
                let body = read_body(&mut request)?;
                if !self.allows(&request, &digest(&body)) {
                    return refuse(request);
                }
                if command == "quitter" {
                    let id = given(&request, "X-Telephone").to_owned();
                    return finish(request, self.phones.forget(&id).map(|()| Value::Null));
                }
                let args = serde_json::from_slice(&body).unwrap_or_default();
                match self.remote.call(command, &args) {
                    Ok(Answer::Json(value)) => give(request, &value),
                    Ok(Answer::Bytes(bytes)) => request.respond(
                        Response::from_data(bytes).with_header(header("Content-Type", "application/octet-stream")),
                    ),
                    Err(e) => say(request, 422, &e.to_string()),
                }
            }
            ["envoyer", content_id] if post => {
                if !self.allows(&request, STREAM) {
                    return refuse(request);
                }
                let Some(name) = name_in(query) else {
                    return say(request, 400, "Nom de fichier absent");
                };
                let made = self.files.receive(&mut request, |file| self.remote.receive(content_id, file, &name));
                finish(request, made)
            }
            ["media", ..] => say(request, 403, ""),
            _ if get => self.page(request, path),
            _ => say(request, 404, ""),
        }
    }

    fn allows(&self, request: &Request, digest: &str) -> bool {
        let given = |name| given(request, name);
        self.phones.verify(&Signed {
            phone: given("X-Telephone"),
            method: request.method().as_str(),
            target: request.url(),
            moment: given("X-Moment"),
            nonce: given("X-Numero"),
            digest,
            signature: given("X-Signature"),
        })
    }

    fn page(&self, request: Request, path: &str) -> io::Result<()> {
        let name = if path == "/" { PAGE } else { path.trim_start_matches('/') };
        // Seulement la page du téléphone et ce qu'elle charge.
        let allowed = name == PAGE || name.starts_with("assets/");
        let Some((body, mime)) = allowed.then(|| (self.pages)(name)).flatten() else {
            return say(request, 404, "");
        };
        // Le nom de ces fichiers change avec leur contenu.
        let cache = if name == PAGE { "no-store" } else { "public, max-age=31536000, immutable" };
        request.respond(
            Response::from_data(body)
                .with_header(header("Content-Type", &mime))
                .with_header(header("Cache-Control", cache))
                .with_header(header("Content-Security-Policy", RULES))
                .with_header(header("X-Content-Type-Options", "nosniff"))
                .with_header(header("Referrer-Policy", "no-referrer")),
        )
    }
}

fn refuse(request: Request) -> io::Result<()> {
    say(request, 401, "Ce téléphone n’est pas relié à ce PC")
}

fn download(request: Request, file: &std::path::Path, name: &str) -> io::Result<()> {
    let safe: String = name
        .bytes()
        .map(|b| {
            if b.is_ascii_alphanumeric() || b"-_.".contains(&b) {
                char::from(b).to_string()
            } else {
                format!("%{b:02X}")
            }
        })
        .collect();
    let extra = [header("Content-Disposition", &format!("attachment; filename*=UTF-8''{safe}"))];
    send_file(request, file, "application/octet-stream", &extra)
}
