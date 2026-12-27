//! Enregistrement de l'écran. Windows et X11 : ffmpeg lit l'écran directement.
//! Wayland : le système demande quoi partager, puis GStreamer transmet l'image à ffmpeg.
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Child, Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use super::{
    ffmpeg::{command, locate},
    graph::args,
    microphone::device_args,
};
use crate::{
    application::ports::{Input, Screen, ScreenChoice},
    domain::error::{Error, Result},
};

const FPS: u32 = 30;
/// Temps laissé à ffmpeg pour finir son fichier.
const PATIENCE: Duration = Duration::from_secs(20);

/// Position et taille, en pixels réels.
#[derive(Debug, Clone)]
pub struct Monitor {
    pub name: String,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub struct SystemScreen {
    monitors: Box<dyn Fn() -> Vec<Monitor> + Send + Sync>,
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

fn on_wayland() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("WAYLAND_DISPLAY").is_some()
        && std::env::var("GDK_BACKEND").as_deref() != Ok("x11")
}

/// Compression légère : le PC doit rester fluide pendant qu'on le filme.
fn encoder(target: &Path) -> Vec<String> {
    args![
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-crf",
        18,
        "-pix_fmt",
        "yuv420p",
        "-g",
        60,
        "-c:a",
        "aac",
        "-b:a",
        "160k",
        "-flush_packets",
        1,
        "-f",
        "matroska",
        target.display()
    ]
}

const EVEN: &str = "crop=trunc(iw/2)*2:trunc(ih/2)*2:0:0";

/// Image et son sont datés par la même horloge, puis ramenés au même départ.
fn grab_args(source: &str, sound: Option<&str>, target: &Path, now: f64) -> Result<Vec<String>> {
    let place: Vec<i64> = source.split(',').filter_map(|n| n.parse().ok()).collect();
    let [x, y, w, h] = place[..] else {
        return Err(Error::Invalid("Écran inconnu".into()));
    };
    let mut all = args!["-thread_queue_size", 1024, "-use_wallclock_as_timestamps", 1];
    all.extend(if cfg!(windows) {
        args![
            "-f",
            "gdigrab",
            "-framerate",
            FPS,
            "-draw_mouse",
            1,
            "-offset_x",
            x,
            "-offset_y",
            y,
            "-video_size",
            format!("{w}x{h}"),
            "-i",
            "desktop"
        ]
    } else {
        let display = std::env::var("DISPLAY").unwrap_or_else(|_| ":0".into());
        args![
            "-f",
            "x11grab",
            "-framerate",
            FPS,
            "-draw_mouse",
            1,
            "-video_size",
            format!("{w}x{h}"),
            "-i",
            format!("{display}+{x},{y}")
        ]
    });
    if let Some(sound) = sound {
        all.extend(args!["-thread_queue_size", 1024, "-use_wallclock_as_timestamps", 1]);
        all.extend(device_args(sound));
        all.extend(args![
            "-map",
            "1:a:0",
            "-af",
            format!("asetpts=PTS-{now:.6}/TB,aresample=48000:async=1000:first_pts=0"),
            "-ac",
            1
        ]);
    }
    all.extend(args![
        "-map",
        "0:v:0",
        "-copyts",
        "-vf",
        format!("setpts=PTS-{now:.6}/TB,fps={FPS}:start_time=0,{EVEN}")
    ]);
    all.extend(encoder(target));
    Ok(all)
}

/// Attend la fin de l'enregistrement. `finish` demande au programme de s'arrêter proprement.
fn follow(child: &mut Child, target: &Path, stop: &AtomicBool, started: &dyn Fn(), finish: &mut dyn FnMut(&mut Child)) {
    let mut begun = false;
    let mut asked: Option<Instant> = None;
    while let Ok(None) = child.try_wait() {
        if !begun && fs::metadata(target).is_ok_and(|m| m.len() > 0) {
            begun = true;
            started();
        }
        match asked {
            None if stop.load(Ordering::Relaxed) => {
                finish(child);
                asked = Some(Instant::now());
            }
            Some(since) if since.elapsed() > PATIENCE => {
                let _ = child.kill();
            }
            _ => {}
        }
        thread::sleep(Duration::from_millis(40));
    }
}

/// Dernière ligne écrite par un programme, lue sans jamais le bloquer.
fn listen(source: Option<impl Read + Send + 'static>) -> thread::JoinHandle<String> {
    thread::spawn(move || {
        let mut text = Vec::new();
        if let Some(mut source) = source {
            let _ = source.read_to_end(&mut text);
        }
        String::from_utf8_lossy(&text).lines().last().unwrap_or_default().to_owned()
    })
}

fn recorder() -> Result<Command> {
    let mut ffmpeg = command(&locate("ffmpeg").ok_or(Error::NoTools)?);
    ffmpeg.args(["-hide_banner", "-loglevel", "error", "-y"]).stderr(Stdio::piped());
    Ok(ffmpeg)
}

impl SystemScreen {
    pub fn new(monitors: impl Fn() -> Vec<Monitor> + Send + Sync + 'static) -> Self {
        Self { monitors: Box::new(monitors) }
    }

    fn grab(
        &self,
        source: &str,
        sound: Option<&str>,
        target: &Path,
        stop: &AtomicBool,
        ready: &dyn Fn(),
        started: &dyn Fn(),
    ) -> Result<()> {
        ready();
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_secs_f64();
        let mut child = recorder()?
            .args(grab_args(source, sound, target, now)?)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .map_err(failed)?;
        let errors = listen(child.stderr.take());
        let mut keyboard = child.stdin.take();
        follow(&mut child, target, stop, started, &mut |_| {
            if let Some(mut keyboard) = keyboard.take() {
                let _ = keyboard.write_all(b"q\n");
            }
        });
        let error = errors.join().unwrap_or_default();
        if stop.load(Ordering::Relaxed) { Ok(()) } else { Err(failed(error)) }
    }
}

impl Screen for SystemScreen {
    fn choice(&self) -> ScreenChoice {
        if on_wayland() {
            return ScreenChoice { asked_by_system: true, sources: Vec::new() };
        }
        let sources = (self.monitors)()
            .into_iter()
            .enumerate()
            .map(|(i, m)| Input {
                id: format!("{},{},{},{}", m.x, m.y, m.width, m.height),
                name: format!("Écran {} ({} × {}) {}", i + 1, m.width, m.height, m.name).trim_end().to_owned(),
            })
            .collect();
        ScreenChoice { asked_by_system: false, sources }
    }

    fn record(
        &self,
        source: &str,
        sound: Option<&str>,
        target: &Path,
        stop: &AtomicBool,
        ready: &dyn Fn(),
        started: &dyn Fn(),
    ) -> Result<()> {
        let raw = target.with_extension("mkv");
        let recorded = if on_wayland() {
            #[cfg(target_os = "linux")]
            {
                portal::record(sound, &raw, stop, ready, started)
            }
            #[cfg(not(target_os = "linux"))]
            {
                Err(Error::NoTools)
            }
        } else {
            self.grab(source, sound, &raw, stop, ready, started)
        };
        // Un fichier interrompu reste lisible : ce qui a été filmé est gardé.
        let result = recorded.and_then(|()| {
            let done = recorder()?
                .arg("-nostdin")
                .arg("-i")
                .arg(&raw)
                .args(["-c", "copy", "-movflags", "+faststart", "-f", "mp4"])
                .arg(target)
                .output()
                .map_err(failed)?;
            if done.status.success() { Ok(()) } else { Err(failed("l’enregistrement est vide")) }
        });
        let _ = fs::remove_file(&raw);
        result
    }
}

#[cfg(target_os = "linux")]
mod portal {
    //! Partage d'écran de Wayland, par le portail du bureau.
    use std::{
        collections::HashMap,
        os::{
            fd::{AsRawFd, OwnedFd},
            unix::process::CommandExt,
        },
        sync::Arc,
    };

    use zbus::{
        blocking::{Connection, Proxy},
        zvariant::{OwnedObjectPath, OwnedValue, Value},
    };

    use super::*;

    const DESKTOP: &str = "org.freedesktop.portal.Desktop";
    const PLACE: &str = "/org/freedesktop/portal/desktop";
    const CAST: &str = "org.freedesktop.portal.ScreenCast";
    type Options<'a> = HashMap<&'a str, Value<'a>>;

    fn refused(e: zbus::Error) -> Error {
        Error::File(format!("partage d’écran impossible : {e}"))
    }

    struct Portal {
        bus: Connection,
        me: String,
    }

    impl Portal {
        fn open() -> zbus::Result<Self> {
            let bus = Connection::session()?;
            let me = bus.unique_name().map(|n| n.trim_start_matches(':').replace('.', "_")).unwrap_or_default();
            Ok(Self { bus, me })
        }

        fn cast(&self) -> zbus::Result<Proxy<'_>> {
            Proxy::new(&self.bus, DESKTOP, PLACE, CAST)
        }

        /// Lance une demande et attend sa réponse. `None` si l'utilisateur a refusé.
        fn ask<'a>(
            &self,
            token: &'a str,
            call: impl FnOnce(&Proxy<'_>, Options<'a>) -> zbus::Result<()>,
            mut options: Options<'a>,
        ) -> zbus::Result<Option<HashMap<String, OwnedValue>>> {
            let path = format!("/org/freedesktop/portal/desktop/request/{}/{token}", self.me);
            let request = Proxy::new(&self.bus, DESKTOP, path, "org.freedesktop.portal.Request")?;
            // L'écoute commence avant la demande : la réponse peut être immédiate.
            let mut answers = request.receive_signal("Response")?;
            options.insert("handle_token", token.into());
            call(&self.cast()?, options)?;
            let Some(answer) = answers.next() else { return Ok(None) };
            let (code, results): (u32, HashMap<String, OwnedValue>) = answer.body().deserialize()?;
            Ok((code == 0).then_some(results))
        }

        /// Session, numéro du flux et accès à PipeWire.
        fn share(&self) -> zbus::Result<Option<(OwnedObjectPath, u32, OwnedFd)>> {
            let id = uuid::Uuid::now_v7().simple().to_string();
            let token = |step: &str| format!("regie_{step}_{id}");
            let session_token = token("session");
            let made = self.ask(
                &token("ouvrir"),
                |cast, options| cast.call_method("CreateSession", &(options,)).map(drop),
                HashMap::from([("session_handle_token", session_token.as_str().into())]),
            )?;
            if made.is_none() {
                return Ok(None);
            }
            let session = OwnedObjectPath::try_from(format!(
                "/org/freedesktop/portal/desktop/session/{}/{session_token}",
                self.me
            ))?;
            let known = |name: &str| self.cast()?.get_property::<u32>(name);
            // Écran entier ou fenêtre, avec la souris quand le bureau sait la montrer.
            let mut options: Options =
                HashMap::from([("types", (known("AvailableSourceTypes")? & 3).into()), ("multiple", false.into())]);
            if known("AvailableCursorModes").unwrap_or(0) & 2 != 0 {
                options.insert("cursor_mode", 2u32.into());
            }
            let chosen = self.ask(
                &token("choisir"),
                |cast, options| cast.call_method("SelectSources", &(&session, options)).map(drop),
                options,
            )?;
            if chosen.is_none() {
                return Ok(None);
            }
            let Some(mut results) = self.ask(
                &token("lancer"),
                |cast, options| cast.call_method("Start", &(&session, "", options)).map(drop),
                HashMap::new(),
            )?
            else {
                return Ok(None);
            };
            let streams: Vec<(u32, HashMap<String, OwnedValue>)> = match results.remove("streams") {
                Some(value) => value.try_into()?,
                None => Vec::new(),
            };
            let Some((node, _)) = streams.into_iter().next() else { return Ok(None) };
            let answer = self.cast()?.call_method("OpenPipeWireRemote", &(&session, HashMap::<&str, Value>::new()))?;
            let fd: zbus::zvariant::OwnedFd = answer.body().deserialize()?;
            Ok(Some((session, node, fd.into())))
        }
    }

    pub fn record(
        sound: Option<&str>,
        target: &Path,
        stop: &AtomicBool,
        ready: &dyn Fn(),
        started: &dyn Fn(),
    ) -> Result<()> {
        let gst = locate("gst-launch-1.0")
            .ok_or_else(|| Error::Invalid("Il manque gstreamer1.0-tools. Réinstalle Régie avec son paquet".into()))?;
        let portal = Portal::open().map_err(refused)?;
        let Some((session, node, remote)) = portal.share().map_err(refused)? else {
            return Err(Error::Cancelled);
        };
        if stop.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let ended = Arc::new(AtomicBool::new(false));
        watch(&portal.bus, &session, ended.clone());
        ready();

        let fd = remote.as_raw_fd();
        let queue = "queue max-size-buffers=0 max-size-bytes=0 max-size-time=3000000000";
        // YUY2 en largeur paire : ses lignes se suivent sans octets de remplissage, que ffmpeg ne saurait pas sauter.
        let mut line = format!(
            "matroskamux name=m streamable=true ! fdsink fd=1 \
             pipewiresrc fd={fd} path={node} do-timestamp=true keepalive-time=100 \
             ! videorate drop-only=true max-rate={FPS} ! videoconvert ! videoscale \
             ! video/x-raw,format=YUY2,width=[2,16384,2] ! {queue} ! m."
        )
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();
        if let Some(sound) = sound {
            line.extend(["pulsesrc".into(), format!("device={sound}")]);
            let rest = format!("! audioconvert ! audioresample ! audio/x-raw,format=S16LE,rate=48000,channels=1 ! {queue} ! m.");
            line.extend(rest.split_whitespace().map(str::to_owned));
        }
        let mut camera = Command::new(gst);
        camera.args(["-q", "-e"]).args(line).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        // SAFETY: `fcntl` est permis entre `fork` et `exec`, et `remote` vit jusqu'à la fin de la fonction.
        unsafe {
            camera.pre_exec(move || {
                if libc::fcntl(fd, libc::F_SETFD, 0) == -1 { Err(std::io::Error::last_os_error()) } else { Ok(()) }
            });
        }
        let mut camera = camera.spawn().map_err(failed)?;
        let complaints = listen(camera.stderr.take());
        let picture = camera.stdout.take().ok_or_else(|| failed("gstreamer"))?;
        let writer = recorder().and_then(|mut ffmpeg| {
            ffmpeg.args(["-nostdin", "-thread_queue_size", "64", "-f", "matroska", "-i", "pipe:0"]);
            ffmpeg.args(["-vf", &format!("fps={FPS},{EVEN}"), "-af", "aresample=48000:async=1000"]);
            ffmpeg.args(encoder(target)).stdin(picture).stdout(Stdio::null()).spawn().map_err(failed)
        });
        let mut writer = match writer {
            Ok(writer) => writer,
            Err(e) => {
                let _ = camera.kill();
                let _ = camera.wait();
                return Err(e);
            }
        };
        let errors = listen(writer.stderr.take());
        let id = camera.id() as libc::pid_t;
        // Arrêt demandé dans Régie, ou depuis la barre du bureau.
        let (interrupted, over) = (AtomicBool::new(false), AtomicBool::new(false));
        thread::scope(|scope| {
            let (over, interrupted) = (&over, &interrupted);
            let guard = &ended;
            scope.spawn(move || {
                let mut asked: Option<Instant> = None;
                while !over.load(Ordering::Relaxed) {
                    // Une source disparue n'envoie plus rien, même la fin.
                    if asked.is_some_and(|since| since.elapsed() > Duration::from_secs(3)) {
                        // SAFETY: voir plus bas.
                        unsafe { libc::kill(id, libc::SIGKILL) };
                    }
                    if stop.load(Ordering::Relaxed) || guard.load(Ordering::Relaxed) {
                        interrupted.store(true, Ordering::Relaxed);
                        asked.get_or_insert_with(Instant::now);
                    }
                    thread::sleep(Duration::from_millis(40));
                }
            });
            follow(&mut writer, target, interrupted, started, &mut |_| {
                // SAFETY: le programme n'a pas encore été attendu, son numéro lui appartient toujours.
                unsafe { libc::kill(id, libc::SIGINT) };
            });
            over.store(true, Ordering::Relaxed);
        });
        let _ = camera.kill();
        let _ = camera.wait();
        if let Ok(session) = Proxy::new(&portal.bus, DESKTOP, &session, "org.freedesktop.portal.Session") {
            let _ = session.call_method("Close", &());
        }
        let _ = portal.bus.close();
        let error = [complaints, errors].map(|t| t.join().unwrap_or_default()).join(" ");
        // Une fenêtre fermée ou redimensionnée coupe le partage : ce qui est filmé est gardé.
        let filmed = fs::metadata(target).is_ok_and(|m| m.len() > 0);
        if filmed || interrupted.load(Ordering::Relaxed) { Ok(()) } else { Err(failed(error.trim())) }
    }

    /// Le bureau a son propre bouton pour arrêter le partage.
    fn watch(bus: &Connection, session: &OwnedObjectPath, ended: Arc<AtomicBool>) {
        let (bus, session) = (bus.clone(), session.clone());
        thread::spawn(move || {
            let Ok(session) = Proxy::new(&bus, DESKTOP, &session, "org.freedesktop.portal.Session") else { return };
            if let Ok(mut closed) = session.receive_signal("Closed")
                && closed.next().is_some()
            {
                ended.store(true, Ordering::Relaxed);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn date_l_image_et_le_son_par_la_meme_horloge() {
        let all = grab_args("1920,0,1366,768", Some("micro"), Path::new("a.mkv"), 1_700_000_000.25).unwrap().join(" ");
        assert_eq!(all.matches("-use_wallclock_as_timestamps 1").count(), 2);
        assert_eq!(all.matches("PTS-1700000000.250000/TB").count(), 2);
        assert!(all.contains("1366x768"));
        assert!(grab_args("ailleurs", None, Path::new("a.mkv"), 0.0).is_err());
    }
}
