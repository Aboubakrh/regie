//! Téléphone Android relié en USB ou par Wi-Fi, piloté avec `adb`. Régie n'installe rien
//! dessus et n'y lit que la liste des vidéos de l'appareil photo.
use std::{
    fs,
    io::Read,
    net::{Ipv4Addr, SocketAddr, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant},
};

use serde::{Deserialize, Serialize};

use super::ffmpeg::{command, locate};
use crate::{
    application::ports::{Clip, OnProgress, Phone, PhoneLink},
    domain::error::{Error, Result},
};

const CAMERA: &str = "/sdcard/DCIM/Camera";
/// Port habituel d'adb par le réseau. Seul un PC accepté sur le téléphone peut s'en servir.
const PORT: u16 = 5555;
const SERVER: ([u8; 4], u16) = ([127, 0, 0, 1], 5037);

pub struct Android {
    /// Fichier qui retient le téléphone relié par Wi-Fi.
    memory: PathBuf,
    /// Régie n'arrête que le serveur adb qu'elle a lancé : Android Studio a le sien.
    started: AtomicBool,
}

impl Android {
    pub fn new(memory: PathBuf) -> Self {
        Self { memory, started: AtomicBool::new(false) }
    }

    fn remembered(&self) -> Option<Remembered> {
        serde_json::from_slice(&fs::read(&self.memory).ok()?).ok()
    }
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

fn adb() -> Result<Command> {
    Ok(command(&locate("adb").ok_or_else(|| Error::Invalid("L’outil adb manque sur ce PC".into()))?))
}

fn output(args: &[&str]) -> Result<String> {
    let output = adb()?.args(args).stdin(Stdio::null()).output().map_err(failed)?;
    if !output.status.success() {
        let text = String::from_utf8_lossy(&output.stderr);
        return Err(Error::Invalid(format!("Le téléphone ne répond pas ({})", text.trim())));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Une ligne de `adb devices -l`.
#[derive(Debug, PartialEq)]
struct Listed {
    serial: String,
    state: Status,
    name: String,
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum Status {
    Ready,
    Unauthorized,
    Forbidden,
    /// Vu, mais muet : un Wi-Fi coupé laisse le téléphone dans cet état.
    Offline,
}

/// Téléphone relié par Wi-Fi, retenu d'une séance à l'autre.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Remembered {
    id: String,
    name: String,
    address: SocketAddr,
}

/// `adb devices -l` : un numéro de série, un état, puis des détails.
fn parse_devices(text: &str) -> Vec<Listed> {
    text.lines()
        .skip(1)
        .filter_map(|line| {
            let (serial, rest) = line.split_once(char::is_whitespace)?;
            let rest = rest.trim_start();
            let state = match rest {
                _ if serial.starts_with("emulator-") => return None,
                _ if rest.starts_with("device") => Status::Ready,
                _ if rest.starts_with("unauthorized") || rest.starts_with("authorizing") => Status::Unauthorized,
                _ if rest.starts_with("no permissions") => Status::Forbidden,
                _ => Status::Offline,
            };
            let model = rest.split_whitespace().find_map(|w| w.strip_prefix("model:")).unwrap_or("Téléphone");
            Some(Listed { serial: serial.to_owned(), state, name: model.replace('_', " ") })
        })
        .collect()
}

fn is_wireless(serial: &str) -> bool {
    serial.parse::<SocketAddr>().is_ok() || serial.contains("._adb-tls-connect")
}

/// Le câble d'abord : il copie plus vite. Le Wi-Fi prend la suite quand on le retire.
fn choose(listed: &[Listed], remembered: Option<&Remembered>) -> PhoneLink {
    let ready = |wireless: bool| {
        listed.iter().find(|l| l.state == Status::Ready && is_wireless(&l.serial) == wireless)
    };
    let known = |serial: &str| remembered.filter(|r| r.address.to_string() == serial);
    if let Some(cable) = ready(false) {
        return PhoneLink::Ready {
            serial: cable.serial.clone(),
            id: cable.serial.clone(),
            name: cable.name.clone(),
            wireless: false,
            cable_free: listed
                .iter()
                .any(|l| l.state == Status::Ready && known(&l.serial).is_some_and(|r| r.id == cable.serial)),
        };
    }
    if let Some(air) = ready(true) {
        return PhoneLink::Ready {
            serial: air.serial.clone(),
            id: known(&air.serial).map_or_else(|| air.serial.clone(), |r| r.id.clone()),
            name: air.name.clone(),
            wireless: true,
            cable_free: true,
        };
    }
    if listed.iter().any(|l| l.state == Status::Unauthorized) {
        PhoneLink::Unauthorized
    } else if listed.iter().any(|l| l.state == Status::Forbidden) {
        PhoneLink::Forbidden
    } else {
        remembered.map_or(PhoneLink::Absent, |r| PhoneLink::Away { name: r.name.clone() })
    }
}

/// Adresses du téléphone sur un Wi-Fi, ou sur son propre partage de connexion.
fn parse_addresses(text: &str) -> Vec<Ipv4Addr> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split_whitespace().skip(1);
            let card = words.next()?;
            if !["wlan", "swlan", "ap", "softap"].iter().any(|kind| card.starts_with(kind)) {
                return None;
            }
            words.skip_while(|w| *w != "inet").nth(1)?.split('/').next()?.parse().ok()
        })
        .collect()
}

fn reachable(address: &SocketAddr) -> bool {
    TcpStream::connect_timeout(address, Duration::from_millis(400)).is_ok()
}

fn devices() -> Result<Vec<Listed>> {
    output(&["devices", "-l"]).map(|text| parse_devices(&text))
}

/// `adb connect` réussit toujours en apparence : seule la liste dit la vérité.
fn connect(address: &SocketAddr) -> Result<Vec<Listed>> {
    let address = address.to_string();
    if devices()?.iter().any(|l| l.serial == address && l.state == Status::Offline) {
        let _ = output(&["disconnect", &address]);
    }
    let _ = output(&["connect", &address]);
    devices()
}

/// Une ligne par fichier : taille, puis chemin.
fn parse_clips(text: &str) -> Vec<Clip> {
    text.lines()
        .filter_map(|line| {
            let (size, path) = line.trim_end().split_once(' ')?;
            let name = path.rsplit('/').next()?.to_owned();
            // Android nomme « .pending » une vidéo qui n'est pas finie.
            (!name.starts_with('.')).then_some(Clip { size: size.parse().ok()?, name })
        })
        .collect()
}

fn stop(children: &mut [Child]) {
    for child in children {
        let _ = child.kill();
        let _ = child.wait();
    }
}

/// Protège un nom pour le shell du téléphone.
fn quoted(path: &str) -> String {
    format!("'{}'", path.replace('\'', r"'\''"))
}

/// Retire du tampon la dernière image JPEG complète.
fn last_picture(buffer: &mut Vec<u8>) -> Option<Vec<u8>> {
    let end = buffer.windows(2).rposition(|w| w == [0xFF, 0xD9])? + 2;
    let start = buffer[..end].windows(3).rposition(|w| w == [0xFF, 0xD8, 0xFF])?;
    let picture = buffer[start..end].to_vec();
    buffer.drain(..end);
    Some(picture)
}

impl Phone for Android {
    fn link(&self) -> PhoneLink {
        if locate("adb").is_none() {
            return PhoneLink::NoTool;
        }
        if TcpStream::connect_timeout(&SocketAddr::from(SERVER), Duration::from_millis(300)).is_err() {
            // Le serveur reste en marche : lui laisser notre sortie bloquerait la lecture.
            let launched = adb().and_then(|mut adb| {
                adb.arg("start-server")
                    .stdin(Stdio::null())
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .map_err(failed)
            });
            self.started.store(launched.is_ok(), Ordering::Relaxed);
        }
        let Ok(listed) = devices() else { return PhoneLink::Absent };
        let remembered = self.remembered();
        let link = choose(&listed, remembered.as_ref());
        match remembered {
            Some(phone) if matches!(link, PhoneLink::Away { .. }) && reachable(&phone.address) => {
                connect(&phone.address).map_or(link, |listed| choose(&listed, Some(&phone)))
            }
            _ => link,
        }
    }

    fn open_camera(&self, serial: &str) -> Result<()> {
        output(&["-s", serial, "shell", "input keyevent KEYCODE_WAKEUP; am start -a android.media.action.VIDEO_CAMERA"])
            .map(|_| ())
    }

    fn shutter(&self, serial: &str) -> Result<()> {
        output(&["-s", serial, "shell", "input keyevent KEYCODE_CAMERA"]).map(|_| ())
    }

    fn tap(&self, serial: &str, x: f64, y: f64, landscape: bool) -> Result<()> {
        let text = output(&["-s", serial, "shell", "wm size"])?;
        let size = text.lines().last().and_then(|l| l.rsplit(' ').next()).and_then(|s| s.split_once('x'));
        let (a, b): (f64, f64) = size
            .and_then(|(w, h)| Some((w.trim().parse().ok()?, h.trim().parse().ok()?)))
            .ok_or_else(|| Error::Invalid("Taille de l’écran du téléphone inconnue".into()))?;
        let (width, height) = if landscape { (a.max(b), a.min(b)) } else { (a.min(b), a.max(b)) };
        let place = format!("input tap {} {}", (x * width).round(), (y * height).round());
        output(&["-s", serial, "shell", &place]).map(|_| ())
    }

    fn clips(&self, serial: &str) -> Result<Vec<Clip>> {
        let list = format!("find {CAMERA} -maxdepth 1 -type f -name '*.mp4' -exec stat -c '%s %n' {{}} +");
        output(&["-s", serial, "shell", &list]).map(|text| parse_clips(&text))
    }

    fn copy(&self, serial: &str, clip: &Clip, target: &Path, cancel: &AtomicBool, progress: OnProgress) -> Result<()> {
        let mut file = fs::File::create(target).map_err(failed)?;
        let mut child = adb()?
            .args(["-s", serial, "exec-out", &format!("cat {}", quoted(&format!("{CAMERA}/{}", clip.name)))])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        let mut source = child.stdout.take().ok_or_else(|| failed("copie"))?;
        let mut buffer = vec![0; 1 << 18];
        let mut done = 0;
        let copied = loop {
            if cancel.load(Ordering::Relaxed) {
                break Err(Error::Cancelled);
            }
            match source.read(&mut buffer) {
                Ok(0) => break Ok(()),
                Ok(n) => {
                    if let Err(e) = std::io::Write::write_all(&mut file, &buffer[..n]) {
                        break Err(failed(e));
                    }
                    done += n as u64;
                    progress(done as f64 / clip.size.max(1) as f64);
                }
                Err(e) => break Err(failed(e)),
            }
        };
        stop(&mut [child]);
        copied?;
        if done == clip.size { Ok(()) } else { Err(Error::Invalid("La copie de la vidéo a été coupée".into())) }
    }

    fn watch(&self, serial: &str, ended: &AtomicBool, seen: &mut dyn FnMut(Vec<u8>)) -> Result<()> {
        let ffmpeg: PathBuf = locate("ffmpeg").ok_or(Error::NoTools)?;
        // Android arrête cette diffusion au bout de trois minutes : l'appelant la relance.
        let mut screen = adb()?
            .args(["-s", serial, "exec-out", "screenrecord --output-format=h264 --bit-rate 6000000 -"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        let Some(film) = screen.stdout.take() else { return Err(failed("image")) };
        let decoder = command(&ffmpeg)
            .args(["-hide_banner", "-loglevel", "error", "-probesize", "32768", "-analyzeduration", "0"])
            .args(["-flags", "low_delay", "-threads", "1", "-f", "h264", "-i", "pipe:0"])
            .args(["-vf", "scale='if(gt(iw,ih),960,540)':-2:out_range=full,format=yuvj420p", "-fps_mode", "passthrough"])
            .args(["-c:v", "mjpeg", "-q:v", "6", "-f", "image2pipe", "-flush_packets", "1", "pipe:1"])
            .stdin(Stdio::from(film))
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn();
        let mut decoder = match decoder {
            Ok(decoder) => decoder,
            Err(e) => {
                stop(&mut [screen]);
                return Err(failed(e));
            }
        };
        let pictures = decoder.stdout.take();
        let finished = AtomicBool::new(false);
        thread::scope(|scope| {
            // Un écran immobile n'envoie rien : la fermeture n'attend pas l'image suivante.
            scope.spawn(|| {
                while !ended.load(Ordering::Relaxed) && !finished.load(Ordering::Relaxed) {
                    thread::sleep(Duration::from_millis(50));
                }
                stop(&mut [screen, decoder]);
            });
            let mut buffer = Vec::new();
            let mut chunk = vec![0; 1 << 16];
            if let Some(mut pictures) = pictures {
                while let Ok(n @ 1..) = pictures.read(&mut chunk) {
                    buffer.extend_from_slice(&chunk[..n]);
                    if let Some(picture) = last_picture(&mut buffer) {
                        seen(picture);
                    }
                }
            }
            finished.store(true, Ordering::Relaxed);
        });
        Ok(())
    }

    fn free_cable(&self, serial: &str) -> Result<()> {
        let Some(cable) = devices()?.into_iter().find(|l| l.serial == serial && !is_wireless(serial)) else {
            return Err(Error::Invalid("Branche d’abord le téléphone avec son câble".into()));
        };
        let addresses = parse_addresses(&output(&["-s", serial, "shell", "ip -o -4 addr show"])?);
        if addresses.is_empty() {
            return Err(Error::Invalid("Active le Wi-Fi du téléphone, sur le même réseau que ce PC".into()));
        }
        output(&["-s", serial, "tcpip", &PORT.to_string()])?;
        // Le téléphone met une à trois secondes à ouvrir son port.
        let limit = Instant::now() + Duration::from_secs(10);
        while Instant::now() < limit {
            for address in addresses.iter().map(|ip| SocketAddr::from((*ip, PORT))).filter(reachable) {
                let listed = connect(&address)?;
                let answers = |l: &Listed| l.serial == address.to_string() && l.state != Status::Offline;
                if listed.iter().any(answers) {
                    let phone = Remembered { id: cable.serial, name: cable.name, address };
                    return fs::write(&self.memory, serde_json::to_vec(&phone).map_err(failed)?).map_err(failed);
                }
            }
            thread::sleep(Duration::from_millis(300));
        }
        // Rien n'a répondu : le port ne reste pas ouvert pour rien.
        let _ = output(&["-s", serial, "usb"]);
        Err(Error::Invalid("Le PC ne joint pas le téléphone. Mets les deux sur le même Wi-Fi, puis réessaie".into()))
    }

    fn forget(&self) -> Result<()> {
        if let Some(phone) = self.remembered() {
            let address = phone.address.to_string();
            let _ = output(&["-s", &address, "usb"]);
            let _ = output(&["disconnect", &address]);
            fs::remove_file(&self.memory).map_err(failed)?;
        }
        Ok(())
    }

    fn release(&self) {
        // Sous Windows, un adb resté ouvert empêcherait de mettre Régie à jour.
        if self.started.swap(false, Ordering::Relaxed) {
            let _ = output(&["kill-server"]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn list(lines: &str) -> Vec<Listed> {
        parse_devices(&format!("List of devices attached\n{lines}\n\n"))
    }

    #[test]
    fn reconnait_l_etat_du_telephone() {
        let state = |line: &str| choose(&list(line), None);
        assert_eq!(state(""), PhoneLink::Absent);
        assert_eq!(state("R58N\tunauthorized usb:1-2 transport_id:1"), PhoneLink::Unauthorized);
        assert_eq!(state("R58N   no permissions (missing udev rules?); see [http://x]"), PhoneLink::Forbidden);
        assert_eq!(state("emulator-5554   device product:sdk model:sdk"), PhoneLink::Absent);
        assert_eq!(
            state("R58N   device usb:1-2 product:o1s model:SM_G991B device:o1s transport_id:2"),
            PhoneLink::Ready { serial: "R58N".into(), id: "R58N".into(), name: "SM G991B".into(), wireless: false, cable_free: false }
        );
    }

    #[test]
    fn garde_le_meme_telephone_du_cable_au_wifi() {
        let phone = Remembered { id: "R58N".into(), name: "SM G991B".into(), address: "192.168.1.20:5555".parse().unwrap() };
        let cable = "R58N   device usb:1-2 model:SM_G991B";
        let air = "192.168.1.20:5555   device model:SM_G991B";
        let link = |lines: &str| match choose(&list(lines), Some(&phone)) {
            PhoneLink::Ready { serial, id, wireless, cable_free, .. } => (serial, id, wireless, cable_free),
            other => panic!("{other:?}"),
        };
        assert_eq!(link(cable), ("R58N".into(), "R58N".into(), false, false));
        assert_eq!(link(&format!("{air}\n{cable}")), ("R58N".into(), "R58N".into(), false, true));
        assert_eq!(link(air), ("192.168.1.20:5555".into(), "R58N".into(), true, true));
        let away = PhoneLink::Away { name: "SM G991B".into() };
        assert_eq!(choose(&list(""), Some(&phone)), away);
        assert_eq!(choose(&list("192.168.1.20:5555   offline transport_id:3"), Some(&phone)), away);
    }

    #[test]
    fn trouve_l_adresse_wifi_et_pas_celle_de_la_carte_sim() {
        let text = "1: lo    inet 127.0.0.1/8 scope host lo\n\
                    12: rmnet0    inet 10.44.1.2/30 scope global rmnet0\n\
                    30: wlan0    inet 192.168.1.20/24 brd 192.168.1.255 scope global wlan0\n";
        assert_eq!(parse_addresses(text), [Ipv4Addr::new(192, 168, 1, 20)]);
    }

    #[test]
    fn ignore_les_videos_en_cours_d_ecriture() {
        let clips = parse_clips("1200 /sdcard/DCIM/Camera/20261227_120000.mp4\r\n5 /sdcard/DCIM/Camera/.pending-1-x.mp4\n");
        assert_eq!(clips, [Clip { size: 1_200, name: "20261227_120000.mp4".into() }]);
        assert_eq!(quoted("l'été.mp4"), r"'l'\''été.mp4'");
    }

    #[test]
    fn garde_la_derniere_image_complete() {
        let mut buffer = vec![0xFF, 0xD8, 0xFF, 1, 0xFF, 0xD9, 0xFF, 0xD8, 0xFF, 2, 0xFF, 0xD9, 0xFF, 0xD8];
        assert_eq!(last_picture(&mut buffer).unwrap(), [0xFF, 0xD8, 0xFF, 2, 0xFF, 0xD9]);
        assert_eq!(buffer, [0xFF, 0xD8]);
        assert!(last_picture(&mut buffer).is_none());
    }
}
