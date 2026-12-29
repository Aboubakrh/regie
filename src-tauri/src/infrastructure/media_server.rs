//! Sert les vidéos à la fenêtre de Régie. Les lecteurs intégrés à WebKit et à
//! WebView2 ont besoin de HTTP pour avancer librement dans un gros fichier.
//! N'écoute que ce PC, et chaque adresse contient un jeton renouvelé au démarrage.
use std::{
    fs::{self, File},
    io::{self, Read, Seek, SeekFrom},
    path::{Path, PathBuf},
    sync::Arc,
    thread,
};

use tiny_http::{Header, Method, Request, Response, Server, StatusCode};
use uuid::Uuid;

use crate::{
    application::{
        online::Finder,
        ports::{MediaVault, Preview},
        studio::Studio,
    },
    domain::error::{Error, Result},
};

/// À la place d'une vidéo : la bibliothèque commune.
const SHARED: &str = "bibliotheque";

pub struct MediaServer {
    pub base_url: String,
}

/// Fichiers que Régie sait montrer, pour la fenêtre comme pour un téléphone.
#[derive(Clone)]
pub struct Files {
    pub vault: Arc<dyn MediaVault>,
    pub studio: Arc<Studio>,
    pub finder: Arc<Finder>,
}

struct Context {
    token: String,
    files: Files,
}

impl MediaServer {
    pub fn start(files: Files) -> Result<Self> {
        let server = Server::http("127.0.0.1:0").map_err(|e| Error::File(e.to_string()))?;
        let port = server.server_addr().to_ip().map(|a| a.port()).unwrap_or_default();
        let token = format!("{:032x}", rand::random::<u128>());
        let base_url = format!("http://127.0.0.1:{port}/{token}");
        let context = Arc::new(Context { token, files });
        thread::spawn(move || {
            for request in server.incoming_requests() {
                let context = context.clone();
                thread::spawn(move || {
                    // Une erreur ici veut dire que la fenêtre a interrompu sa lecture.
                    let _ = context.answer(request);
                });
            }
        });
        Ok(Self { base_url })
    }
}

pub(super) fn header(name: &str, value: &str) -> Header {
    Header::from_bytes(name, value).expect("en-tête constant et valide")
}

fn status(request: Request, code: u16, text: &str) -> io::Result<()> {
    request.respond(
        Response::from_string(text)
            .with_status_code(code)
            .with_header(header("Access-Control-Allow-Origin", "*"))
            .with_header(header("Access-Control-Allow-Headers", "*")),
    )
}

impl Files {
    pub(super) fn locate(&self, kind: &str, id: &str) -> Option<(PathBuf, &'static str)> {
        match kind {
            "film" => {
                let proxy = self.vault.preview(id, Preview::Proxy);
                if proxy.exists() { Some((proxy, "video/mp4")) } else { self.original(id) }
            }
            "fichier" => self.original(id),
            "voix" => {
                let (hash, key) = id.split_once('.')?;
                Some((self.vault.treated(hash, key), "audio/wav"))
            }
            "modele" => {
                let (hash, key) = id.split_once('.')?;
                Some((self.vault.strip(hash, key), "image/png"))
            }
            "image" => Some((self.vault.preview(id, Preview::Poster), "image/jpeg")),
            "instant" => {
                let (hash, at) = id.split_once('.')?;
                Some((self.studio.moment(hash, at.parse().ok()?).ok()?, "image/jpeg"))
            }
            "bruit" => Some((self.studio.effect_file(id).ok()?, "audio/wav")),
            // Seulement ce qu'une recherche a trouvé : jamais une adresse venue de la page.
            "ligne" => typed(self.finder.preview(id).ok()?),
            "vignette" => typed(self.finder.thumbnail(id).ok()?),
            "direct" => Some((self.studio.live_image(id), "image/jpeg")),
            _ => None,
        }
    }

    /// Range d'abord l'envoi dans un fichier provisoire, sans passer en mémoire.
    pub(super) fn receive<T>(&self, request: &mut Request, keep: impl FnOnce(&Path) -> Result<T>) -> Result<T> {
        let temporary = self.vault.temporary(&Uuid::now_v7().to_string());
        let expected = request.body_length().unwrap_or(0) as u64;
        let copied = File::create(&temporary).and_then(|mut f| io::copy(request.as_reader(), &mut f));
        let result = match copied {
            Ok(n) if n == expected && n > 0 => keep(&temporary),
            Ok(_) => Err(Error::File("envoi interrompu".into())),
            Err(e) => Err(Error::File(e.to_string())),
        };
        let _ = fs::remove_file(&temporary);
        result
    }

    fn original(&self, hash: &str) -> Option<(PathBuf, &'static str)> {
        typed(self.vault.path(hash)?)
    }
}

impl Context {
    fn answer(&self, request: Request) -> io::Result<()> {
        let url = request.url().to_owned();
        let (path, query) = url.split_once('?').unwrap_or((&url, ""));
        let parts: Vec<&str> = path.trim_start_matches('/').split('/').collect();
        let [token, kind, id] = parts[..] else {
            return status(request, 404, "");
        };
        if token != self.token {
            return status(request, 403, "");
        }
        match (request.method(), kind) {
            (Method::Options, _) => status(request, 204, ""),
            (Method::Post, "import") => self.upload(request, id, query),
            (Method::Get | Method::Head, _) => match self.files.locate(kind, id) {
                Some((file, mime)) => send_file(request, &file, mime, &[]),
                None => status(request, 404, ""),
            },
            _ => status(request, 405, ""),
        }
    }

    /// Fichier glissé dans la fenêtre. Il arrive par morceaux, sans passer en mémoire.
    fn upload(&self, mut request: Request, content_id: &str, query: &str) -> io::Result<()> {
        let Some(name) = name_in(query) else {
            return status(request, 400, "Nom de fichier absent");
        };
        let result = self.files.receive(&mut request, |file| {
            if content_id == SHARED {
                self.files.studio.import_shared(file, &name)
            } else {
                self.files.studio.import(Some(content_id), file, &name)
            }
        });
        match result {
            Ok(asset) => status(request, 200, &asset.to_string()),
            Err(e) => status(request, 422, &e.to_string()),
        }
    }
}

/// Nom du fichier envoyé, sans aucun dossier.
pub(super) fn name_in(query: &str) -> Option<String> {
    let name = decode(query.strip_prefix("nom=").unwrap_or_default());
    Path::new(&name).file_name().map(|n| n.to_string_lossy().into_owned())
}

fn typed(path: PathBuf) -> Option<(PathBuf, &'static str)> {
    let mut start = [0; 16];
    let n = File::open(&path).ok()?.read(&mut start).ok()?;
    Some((path, sniff(&start[..n])))
}

pub(super) fn send_file(request: Request, path: &Path, mime: &str, extra: &[Header]) -> io::Result<()> {
    let Ok(mut file) = File::open(path) else {
        return status(request, 404, "");
    };
    let size = file.metadata()?.len();
    let asked = request.headers().iter().find(|h| h.field.equiv("Range")).map(|h| h.value.to_string());
    let range = asked.as_deref().and_then(|r| parse_range(r, size));
    let (start, end) = range.unwrap_or((0, size.saturating_sub(1)));
    let length = if size == 0 { 0 } else { end - start + 1 };
    file.seek(SeekFrom::Start(start))?;
    let mut headers = vec![
        header("Content-Type", mime),
        header("Accept-Ranges", "bytes"),
        header("Cache-Control", "no-cache"),
        // Un masque CSS exige cette autorisation. L'adresse contient déjà un jeton secret.
        header("Access-Control-Allow-Origin", "*"),
    ];
    headers.extend_from_slice(extra);
    if range.is_some() {
        headers.push(header("Content-Range", &format!("bytes {start}-{end}/{size}")));
    }
    let code = StatusCode(if range.is_some() { 206 } else { 200 });
    request.respond(
        Response::new(code, headers, file.take(length), Some(length as usize), None)
            // Au-delà de ce seuil la longueur disparaît, et le lecteur ne peut plus avancer.
            .with_chunked_threshold(usize::MAX),
    )
}

fn parse_range(text: &str, size: u64) -> Option<(u64, u64)> {
    let (start, end) = text.strip_prefix("bytes=")?.split(',').next()?.trim().split_once('-')?;
    let last = size.checked_sub(1)?;
    let (start, end) = match (start.parse::<u64>().ok(), end.parse::<u64>().ok()) {
        (Some(s), Some(e)) => (s, e.min(last)),
        (Some(s), None) => (s, last),
        (None, Some(n)) => (size.saturating_sub(n), last),
        (None, None) => return None,
    };
    (start <= end).then_some((start, end))
}

fn sniff(start: &[u8]) -> &'static str {
    match start {
        [_, _, _, _, b'f', b't', b'y', b'p', ..] => "video/mp4",
        [0x1A, 0x45, 0xDF, 0xA3, ..] => "video/webm",
        [0x89, b'P', b'N', b'G', ..] => "image/png",
        [0xFF, 0xD8, ..] => "image/jpeg",
        [b'G', b'I', b'F', ..] => "image/gif",
        [b'R', b'I', b'F', b'F', _, _, _, _, b'W', b'E', b'B', b'P', ..] => "image/webp",
        [b'R', b'I', b'F', b'F', ..] => "audio/wav",
        [b'I', b'D', b'3', ..] | [0xFF, 0xE0..=0xFF, ..] => "audio/mpeg",
        [b'O', b'g', b'g', b'S', ..] => "audio/ogg",
        [b'f', b'L', b'a', b'C', ..] => "audio/flac",
        _ => "application/octet-stream",
    }
}

pub(super) fn decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.bytes();
    while let Some(b) = rest.next() {
        if b == b'%' {
            let hex: String = rest.by_ref().take(2).map(char::from).collect();
            bytes.extend(u8::from_str_radix(&hex, 16));
        } else {
            bytes.push(b);
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lit_les_plages_demandees() {
        assert_eq!(parse_range("bytes=0-", 100), Some((0, 99)));
        assert_eq!(parse_range("bytes=10-500", 100), Some((10, 99)));
        assert_eq!(parse_range("bytes=-10", 100), Some((90, 99)));
        assert_eq!(parse_range("bytes=100-", 100), None);
    }

    #[test]
    fn decode_les_noms_accentues() {
        assert_eq!(decode("sc%C3%A8ne%2003.mp4"), "scène 03.mp4");
    }
}
