//! Téléphones acceptés sur ce PC. Le code QR porte un secret à usage unique, lu par la caméra :
//! il ne passe jamais par le réseau. Ensuite, chaque demande est signée avec une clé propre au téléphone.
use std::{
    collections::HashMap,
    fs,
    path::PathBuf,
    sync::{Mutex, MutexGuard},
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::domain::error::{Error, Result};

const INVITATION: Duration = Duration::from_secs(180);
/// Écart accepté entre l'heure d'une demande et celle du PC.
const FRESH_MS: i64 = 60_000;
const LONGEST_NAME: usize = 40;
/// Ce qui est signé à la place du contenu d'une vidéo envoyée : la lire deux fois serait trop long.
pub const STREAM: &str = "flux";

#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Phone {
    id: String,
    name: String,
    key: String,
    seen_at: DateTime<Utc>,
}

/// Ce que la fenêtre montre : jamais la clé.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PhoneView {
    pub id: String,
    pub name: String,
    pub seen_at: DateTime<Utc>,
}

/// Une demande et sa signature, telles qu'elles arrivent.
pub struct Signed<'a> {
    pub phone: &'a str,
    pub method: &'a str,
    pub target: &'a str,
    pub moment: &'a str,
    pub nonce: &'a str,
    /// Empreinte du contenu, ou `STREAM`.
    pub digest: &'a str,
    pub signature: &'a str,
}

struct Invitation {
    secret: String,
    until: Instant,
}

pub struct Phones {
    file: PathBuf,
    known: Mutex<Vec<Phone>>,
    invitation: Mutex<Option<Invitation>>,
    /// Signatures déjà servies : une demande copiée sur le réseau ne sert pas deux fois.
    used: Mutex<HashMap<String, Instant>>,
    changed: Box<dyn Fn() + Send + Sync>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    let pair = |p: &[u8]| u8::from_str_radix(std::str::from_utf8(p).ok()?, 16).ok();
    if text.len() % 2 == 0 { text.as_bytes().chunks(2).map(pair).collect() } else { None }
}

pub fn digest(body: &[u8]) -> String {
    hex(&Sha256::digest(body))
}

fn mac(key: &str, text: &str) -> Hmac<Sha256> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("toute longueur de clé convient");
    mac.update(text.as_bytes());
    mac
}

/// Le téléphone fait le même calcul, dans `src/phone/sign.ts`.
pub fn sign(key: &str, text: &str) -> String {
    hex(&mac(key, text).finalize().into_bytes())
}

/// Comparaison à durée constante.
fn matches(key: &str, text: &str, signature: &str) -> bool {
    unhex(signature).is_some_and(|s| mac(key, text).verify_slice(&s).is_ok())
}

impl Phones {
    pub fn open(file: PathBuf, changed: impl Fn() + Send + Sync + 'static) -> Self {
        let known = fs::read(&file).ok().and_then(|text| serde_json::from_slice(&text).ok()).unwrap_or_default();
        Self {
            file,
            known: Mutex::new(known),
            invitation: Mutex::default(),
            used: Mutex::default(),
            changed: Box::new(changed),
        }
    }

    pub fn list(&self) -> Vec<PhoneView> {
        lock(&self.known)
            .iter()
            .map(|p| PhoneView { id: p.id.clone(), name: p.name.clone(), seen_at: p.seen_at })
            .collect()
    }

    fn save(&self, known: &[Phone]) -> Result<()> {
        let failed = |e: std::io::Error| Error::File(e.to_string());
        let draft = self.file.with_extension("nouveau");
        fs::write(&draft, serde_json::to_vec(known)?).map_err(failed)?;
        // Ces clés ne regardent que l'utilisateur de ce PC.
        #[cfg(unix)]
        fs::set_permissions(&draft, std::os::unix::fs::PermissionsExt::from_mode(0o600)).map_err(failed)?;
        fs::rename(&draft, &self.file).map_err(failed)
    }

    /// Secret à mettre dans le code QR. Il remplace le précédent.
    pub fn invite(&self) -> String {
        let secret = hex(&rand::random::<[u8; 32]>());
        *lock(&self.invitation) = Some(Invitation { secret: secret.clone(), until: Instant::now() + INVITATION });
        secret
    }

    pub fn close_invitation(&self) {
        *lock(&self.invitation) = None;
    }

    pub fn invites(&self) -> bool {
        lock(&self.invitation).as_ref().is_some_and(|i| i.until > Instant::now())
    }

    /// `proof` montre que le téléphone a lu le code. Renvoie son identifiant ; la clé se calcule des deux côtés.
    pub fn accept(&self, name: &str, proof: &str) -> Result<String> {
        let mut invitation = lock(&self.invitation);
        let secret = invitation
            .as_ref()
            .filter(|i| i.until > Instant::now() && matches(&i.secret, &format!("lier\n{name}"), proof))
            .map(|i| i.secret.clone())
            .ok_or(Error::WrongCode)?;
        let id = Uuid::now_v7().to_string();
        let shown: String = name.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
        let phone = Phone {
            name: if shown.trim().is_empty() { "Téléphone".into() } else { shown.trim().to_owned() },
            key: sign(&secret, &format!("cle\n{id}")),
            id: id.clone(),
            seen_at: Utc::now(),
        };
        let mut known = lock(&self.known);
        let next: Vec<Phone> = known.iter().cloned().chain([phone]).collect();
        self.save(&next)?;
        *known = next;
        *invitation = None;
        drop((known, invitation));
        (self.changed)();
        Ok(id)
    }

    pub fn forget(&self, id: &str) -> Result<()> {
        let mut known = lock(&self.known);
        let next: Vec<Phone> = known.iter().filter(|p| p.id != id).cloned().collect();
        self.save(&next)?;
        *known = next;
        drop(known);
        (self.changed)();
        Ok(())
    }

    pub fn is_empty(&self) -> bool {
        lock(&self.known).is_empty()
    }

    /// Refuse une demande inconnue, modifiée, trop vieille ou déjà servie.
    pub fn verify(&self, asked: &Signed) -> bool {
        let Ok(moment) = asked.moment.parse::<i64>() else { return false };
        let now = Utc::now();
        if (now.timestamp_millis() - moment).abs() > FRESH_MS || asked.nonce.len() > 64 {
            return false;
        }
        let text = [asked.method, asked.target, asked.moment, asked.nonce, asked.digest].join("\n");
        {
            let mut known = lock(&self.known);
            let Some(phone) = known.iter_mut().find(|p| p.id == asked.phone) else { return false };
            if !matches(&phone.key, &text, asked.signature) {
                return false;
            }
            let last = std::mem::replace(&mut phone.seen_at, now);
            // Assez souvent pour que la date reste juste après un redémarrage.
            if now - last > chrono::Duration::minutes(10) {
                let _ = self.save(&known);
            }
        }
        let mut used = lock(&self.used);
        let limit = Duration::from_millis(3 * FRESH_MS as u64);
        used.retain(|_, at| at.elapsed() < limit);
        used.insert(asked.signature.to_lowercase(), Instant::now()).is_none()
    }

    /// Une image ou une vidéo se demande par une simple adresse, sans signature possible :
    /// elle porte ce laissez-passer, qui ne permet que de lire des fichiers.
    pub fn may_read(&self, ticket: &str) -> bool {
        lock(&self.known).iter().any(|p| matches(&p.key, "media", ticket))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phones() -> (tempfile::TempDir, Phones) {
        let dir = tempfile::tempdir().unwrap();
        let phones = Phones::open(dir.path().join("telephones.json"), || {});
        (dir, phones)
    }

    #[test]
    fn un_code_ne_sert_qu_une_fois() {
        let (_dir, phones) = phones();
        assert!(phones.accept("Galaxy", &sign("rien", "lier\nGalaxy")).is_err(), "aucun code affiché");
        let secret = phones.invite();
        assert!(phones.accept("Galaxy", &sign("faux", "lier\nGalaxy")).is_err());
        let proof = sign(&secret, "lier\nGalaxy");
        assert!(phones.accept("Autre nom", &proof).is_err());
        phones.accept("Galaxy", &proof).unwrap();
        assert!(phones.accept("Galaxy", &proof).is_err(), "déjà utilisé");
        assert_eq!(phones.list().len(), 1);
        phones.invite();
        phones.close_invitation();
        assert!(!phones.invites());
    }

    #[test]
    fn refuse_ce_qui_est_modifie_vieux_ou_rejoue() {
        let (dir, phones) = phones();
        let secret = phones.invite();
        let id = phones.accept("Galaxy", &sign(&secret, "lier\nGalaxy")).unwrap();
        let key = sign(&secret, &format!("cle\n{id}"));
        let ask = |target: &str, signed: &str, moment: i64, phone: &str| {
            let moment = moment.to_string();
            let signature = sign(&key, &["POST", signed, &moment, "n", "d"].join("\n"));
            phones.verify(&Signed {
                phone,
                method: "POST",
                target,
                moment: &moment,
                nonce: "n",
                digest: "d",
                signature: &signature,
            })
        };
        let now = Utc::now().timestamp_millis();
        assert!(ask("/action/library", "/action/library", now, &id));
        assert!(!ask("/action/library", "/action/library", now, &id), "copiée puis renvoyée");
        assert!(!ask("/action/export", "/action/library", now + 1, &id), "adresse changée");
        assert!(!ask("/action/library", "/action/library", now - 120_000, &id), "trop vieille");
        assert!(!ask("/action/library", "/action/library", now + 2, "inconnu"));
        assert!(phones.may_read(&sign(&key, "media")) && !phones.may_read("") && !phones.may_read("00"));

        // Gardé au redémarrage, refusé une fois retiré.
        let again = Phones::open(dir.path().join("telephones.json"), || {});
        assert!(again.may_read(&sign(&key, "media")));
        again.forget(&id).unwrap();
        assert!(again.is_empty() && !again.may_read(&sign(&key, "media")));
    }
}
