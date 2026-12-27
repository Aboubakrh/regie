//! Téléchargement du modèle de transcription, une seule fois par PC.
use std::{
    fs::{self, OpenOptions},
    io::{Read, Write},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::Duration,
};

use sha2::{Digest, Sha256};

use crate::{
    application::ports::{ModelSource, OnProgress},
    domain::error::{Error, Result},
};

/// Whisper large v3 turbo, allégé : le plus précis qui reste utilisable sans carte graphique.
pub struct WhisperModel;

pub const FILE: &str = "ggml-large-v3-turbo-q5_0.bin";
/// Version figée du dépôt officiel de whisper.cpp.
const URL: &str = "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-large-v3-turbo-q5_0.bin";
const SIZE: u64 = 574_041_195;
const PIECE: u64 = 8 << 20;
/// Essais de suite sans rien recevoir.
const ATTEMPTS: u64 = 5;
const SHA256: &str = "394221709cd5ad1f40c46e6031ca61bce88931e6e088c188294c6d5a55ffa7e2";

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

fn offline(e: impl ToString) -> Error {
    Error::Invalid(format!("Téléchargement interrompu ({}). Relance-le, il reprendra au même endroit.", e.to_string()))
}

impl ModelSource for WhisperModel {
    fn size(&self) -> u64 {
        SIZE
    }

    fn fetch(&self, target: &Path, cancel: &AtomicBool, progress: OnProgress) -> Result<()> {
        fetch(URL, SIZE, SHA256, target, cancel, progress)
    }
}

/// Reprend un fichier incomplet, puis vérifie son empreinte avant de l'accepter.
fn fetch(url: &str, size: u64, sha256: &str, target: &Path, cancel: &AtomicBool, progress: OnProgress) -> Result<()> {
    fs::create_dir_all(target.parent().ok_or(Error::NotFound)?).map_err(failed)?;
    let partial = target.with_extension("partiel");
    let mut file = OpenOptions::new().create(true).append(true).open(&partial).map_err(failed)?;
    let mut have = file.metadata().map_err(failed)?.len();
    if have > size {
        file.set_len(0).map_err(failed)?;
        have = 0;
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(15)))
        .timeout_recv_response(Some(Duration::from_secs(20)))
        // Une connexion figée ne bloque qu'un morceau.
        .timeout_recv_body(Some(Duration::from_secs(60)))
        .build()
        .into();
    progress(have as f64 / size as f64);
    let mut failures = 0;
    while have < size {
        let before = have;
        let received = piece(&agent, url, size, &mut have, &mut file, cancel, progress);
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        match received {
            Ok(()) if have > before => failures = 0,
            Err(Error::File(reason)) => return Err(Error::File(reason)),
            result => {
                failures = if have > before { 0 } else { failures + 1 };
                if failures == ATTEMPTS {
                    return Err(result.err().unwrap_or_else(|| offline("connexion coupée")));
                }
                thread::sleep(Duration::from_secs(failures));
            }
        }
    }
    drop(file);
    if digest(&partial)? != sha256 {
        let _ = fs::remove_file(&partial);
        return Err(Error::Invalid("Le modèle reçu est abîmé. Relance le téléchargement.".into()));
    }
    fs::rename(&partial, target).map_err(failed)
}

/// Demande le morceau suivant. Ce qui est arrivé avant une coupure est gardé.
fn piece(
    agent: &ureq::Agent,
    url: &str,
    size: u64,
    have: &mut u64,
    file: &mut fs::File,
    cancel: &AtomicBool,
    progress: OnProgress,
) -> Result<()> {
    let end = (*have + PIECE).min(size) - 1;
    let response = agent.get(url).header("Range", format!("bytes={have}-{end}")).call().map_err(offline)?;
    if response.status().as_u16() != 206 {
        return Err(offline("réponse inattendue"));
    }
    let mut body = response.into_body().into_reader().take(end + 1 - *have);
    let mut buffer = vec![0; 1 << 16];
    while !cancel.load(Ordering::Relaxed) {
        let read = body.read(&mut buffer).map_err(offline)?;
        if read == 0 {
            break;
        }
        file.write_all(&buffer[..read]).map_err(failed)?;
        *have += read as u64;
        progress(*have as f64 / size as f64);
    }
    Ok(())
}

fn digest(path: &Path) -> Result<String> {
    let mut file = fs::File::open(path).map_err(failed)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1 << 20];
    loop {
        let read = file.read(&mut buffer).map_err(failed)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher.finalize().iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Petit serveur qui ne donne jamais plus de 50 000 octets à la fois.
    #[test]
    fn reprend_apres_une_coupure_et_refuse_un_fichier_abime() {
        let content: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let sha: String = Sha256::digest(&content).iter().map(|b| format!("{b:02x}")).collect();
        let server = tiny_http::Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/modele", server.server_addr());
        let served = content.clone();
        thread::spawn(move || {
            for request in server.incoming_requests() {
                let range = request.headers().iter().find(|h| h.field.equiv("Range")).unwrap().value.to_string();
                let from: usize = range.trim_start_matches("bytes=").split('-').next().unwrap().parse().unwrap();
                let body = served[from..(from + 50_000).min(served.len())].to_vec();
                let _ = request.respond(tiny_http::Response::from_data(body).with_status_code(206));
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("modeles/essai.bin");
        fs::create_dir_all(target.parent().unwrap()).unwrap();
        fs::write(target.with_extension("partiel"), &content[..80_000]).unwrap();
        let never = AtomicBool::new(false);
        fetch(&url, content.len() as u64, &sha, &target, &never, &|p| assert!(p >= 0.4)).unwrap();
        assert_eq!(fs::read(&target).unwrap(), content);

        let other = dir.path().join("autre.bin");
        assert!(fetch(&url, content.len() as u64, "faux", &other, &never, &|_| {}).is_err());
        assert!(!other.exists() && !other.with_extension("partiel").exists());
    }
}
