//! Lecture, aperçus et assemblage des vidéos avec ffmpeg.
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicBool, Ordering},
    thread,
};

use serde_json::Value;

use super::{
    card,
    face::Faces,
    graph::{Prepared, args, loudness_args, render_args, strip_args},
    picture::{card_steps, overlay_size, shape_mask, table_name},
    subtitles::Subtitles,
};
use crate::{
    application::ports::{MediaInfo, MediaTools, OnProgress, WAVE_RATE},
    domain::{
        attention::{self, Change},
        console::{Loudness, correction},
        entity::{Aspect, Category},
        error::{Error, Result},
        montage::{Look, Montage, Source, Template},
        picture::Shape,
        transition::{Blend, guess_blend},
        voice::{Span, Treatment},
    },
};

const SAMPLE_RATE: usize = 8_000;

pub struct Ffmpeg {
    ffmpeg: Option<PathBuf>,
    ffprobe: Option<PathBuf>,
}

/// Cherche à côté de l'application (Windows), puis dans le PATH.
pub(super) fn locate(name: &str) -> Option<PathBuf> {
    let file = format!("{name}{}", std::env::consts::EXE_SUFFIX);
    let beside = std::env::current_exe().ok().and_then(|exe| exe.parent().map(Path::to_owned));
    let path = std::env::var_os("PATH").unwrap_or_default();
    beside.into_iter().chain(std::env::split_paths(&path)).map(|dir| dir.join(&file)).find(|f| f.is_file())
}

pub(super) fn command(program: &Path) -> Command {
    #[allow(unused_mut)]
    let mut command = Command::new(program);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        command.creation_flags(CREATE_NO_WINDOW);
    }
    command
}

/// Travail de fond : les autres logiciels passent d'abord.
fn background(program: &Path) -> Command {
    #[cfg(unix)]
    {
        let mut command = command(Path::new("nice"));
        command.args(["-n", "10"]).arg(program);
        command
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        const BELOW_NORMAL_PRIORITY_CLASS: u32 = 0x0000_4000;
        let mut command = Command::new(program);
        command.creation_flags(CREATE_NO_WINDOW | BELOW_NORMAL_PRIORITY_CLASS);
        command
    }
}

/// Au-delà d'un tiers des cœurs, les effets chauffent le PC sans aller plus vite.
fn threads() -> usize {
    let all = thread::available_parallelism().map_or(4, |n| n.get());
    (all / 3).clamp(2, 8)
}

/// Images gardées d'un GIF pour l'aperçu. Mêmes nombres que `frameAt`, dans l'atelier.
const FRAME_COLUMNS: u64 = 8;
fn frame_count(duration_ms: u64) -> u64 {
    (duration_ms * 12 / 1_000).clamp(1, 64)
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

pub(super) fn seconds(ms: u64) -> String {
    format!("{}.{:03}", ms / 1_000, ms % 1_000)
}

/// Petite taille de même forme, dont le plus grand côté fait au plus `side`.
fn reduced((w, h): (u32, u32), side: u32) -> (u32, u32) {
    let scale = f64::from(side) / f64::from(w.max(h).max(1));
    let small = |v: u32| ((f64::from(v) * scale).round() as u32).max(16);
    (small(w), small(h))
}

/// Écrit à côté puis renomme : un aperçu visible est toujours complet.
fn atomically(target: &Path, write: impl FnOnce(&Path) -> Result<()>) -> Result<()> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    let temporary = target.with_file_name(format!("en-cours-{name}"));
    let result = write(&temporary).and_then(|()| fs::rename(&temporary, target).map_err(failed));
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn is_matroska(path: &Path) -> bool {
    let mut head = [0; 4];
    fs::File::open(path).and_then(|mut f| f.read_exact(&mut head)).is_ok() && head == [0x1A, 0x45, 0xDF, 0xA3]
}

/// Dit quel plan pose problème. Les plans sont les premiers fichiers donnés à ffmpeg.
fn unreadable(error: Error, clips: usize) -> Error {
    let Error::File(text) = &error else { return error };
    let number =
        text.split_once("[vist#").and_then(|(_, t)| t.split_once(':')).and_then(|(n, _)| n.parse::<usize>().ok());
    match number {
        Some(n) if n < clips => failed(format!(
            "la vidéo du plan {} est illisible à cet endroit. Remplace-la, ou choisis un autre passage.",
            n + 1
        )),
        Some(_) => {
            failed("la vidéo d’un calque est illisible à cet endroit. Remplace-la, ou choisis un autre passage.")
        }
        None => error,
    }
}

impl Ffmpeg {
    pub fn detect() -> Self {
        Self { ffmpeg: locate("ffmpeg"), ffprobe: locate("ffprobe") }
    }

    /// Lance ffmpeg et suit sa progression jusqu'à la fin.
    fn run(&self, args: Vec<String>, total_ms: u64, cancel: &AtomicBool, progress: OnProgress) -> Result<()> {
        self.run_in(&std::env::temp_dir(), args, total_ms, cancel, progress)
    }

    /// `folder` contient les fichiers cités par leur seul nom.
    fn run_in(
        &self,
        folder: &Path,
        args: Vec<String>,
        total_ms: u64,
        cancel: &AtomicBool,
        progress: OnProgress,
    ) -> Result<()> {
        let mut child = background(self.ffmpeg.as_deref().ok_or(Error::NoTools)?)
            .current_dir(folder)
            .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-progress", "pipe:1", "-nostats"])
            .args(args)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .map_err(failed)?;
        let mut stderr = child.stderr.take().ok_or_else(|| failed("ffmpeg"))?;
        let errors = thread::spawn(move || {
            let mut text = Vec::new();
            let _ = stderr.read_to_end(&mut text);
            String::from_utf8_lossy(&text).into_owned()
        });
        let stdout = child.stdout.take().ok_or_else(|| failed("ffmpeg"))?;
        for line in BufReader::new(stdout).lines().map_while(std::result::Result::ok) {
            if cancel.load(Ordering::Relaxed) {
                let _ = child.kill();
                break;
            }
            if let Some(micros) = line.strip_prefix("out_time_us=").and_then(|v| v.parse::<u64>().ok()) {
                progress((micros as f64 / 1_000.0 / total_ms.max(1) as f64).min(1.0));
            }
        }
        let status = child.wait().map_err(failed)?;
        let errors = errors.join().unwrap_or_default();
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if !status.success() {
            // La ligne qui nomme un fichier dit plus que la dernière.
            let line = errors.lines().find(|l| l.contains("[vist#")).or(errors.lines().last());
            return Err(failed(line.unwrap_or("ffmpeg a échoué")));
        }
        Ok(())
    }

    /// Certaines captures d'écran (webm, mkv) ont un index faux : ffmpeg y saute au
    /// mauvais endroit et ne lit plus rien. Une copie sans perte refait l'index.
    fn indexed(&self, source: &Path, copy: PathBuf, cancel: &AtomicBool) -> Result<PathBuf> {
        if !is_matroska(source) {
            return Ok(source.to_owned());
        }
        let args = args![
            "-i",
            source.display(),
            "-map",
            "0:v",
            "-map",
            "0:a?",
            "-c",
            "copy",
            "-f",
            "matroska",
            copy.display()
        ];
        match self.run(args, 1, cancel, &|_| {}) {
            Ok(()) => Ok(copy),
            Err(Error::Cancelled) => Err(Error::Cancelled),
            Err(_) => Ok(source.to_owned()),
        }
    }

    /// Le même montage, dont chaque vidéo se lit à partir de n'importe quel instant.
    fn seekable(&self, montage: &Montage, folder: &Path, cancel: &AtomicBool) -> Result<Montage> {
        let mut montage = montage.clone();
        let mut known: HashMap<PathBuf, PathBuf> = HashMap::new();
        let clips = montage.clips.iter_mut().filter_map(|c| match &mut c.source {
            Source::Video(path) => Some(path),
            _ => None,
        });
        let layers = montage.layers.iter_mut().filter(|l| l.card.is_none() && !l.still).map(|l| &mut l.path);
        for path in clips.chain(layers) {
            if !known.contains_key(path) {
                let copy = folder.join(format!("source{}.mkv", known.len()));
                known.insert(path.clone(), self.indexed(path, copy, cancel)?);
            }
            path.clone_from(&known[path]);
        }
        Ok(montage)
    }

    /// Fait défiler un passage en petit et en gris. `see` reçoit l'instant et l'image.
    fn watch(
        &self,
        source: &Path,
        (from_ms, length_ms): (u64, u64),
        fps: u32,
        (w, h): (u32, u32),
        progress: OnProgress,
        see: &mut dyn FnMut(u64, &[u8]),
    ) -> Result<()> {
        let mut child = command(self.ffmpeg.as_deref().ok_or(Error::NoTools)?)
            .args([
                "-v",
                "error",
                "-nostdin",
                "-threads",
                "4",
                "-ss",
                &seconds(from_ms),
                "-t",
                &seconds(length_ms),
                "-i",
            ])
            .arg(source)
            .args(["-map", "0:v:0", "-vf", &format!("fps={fps},scale={w}:{h}:flags=area,format=gray")])
            .args(["-f", "rawvideo", "pipe:1"])
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(failed)?;
        let mut film = child.stdout.take().ok_or_else(|| failed("image illisible"))?;
        let mut image = vec![0; (w * h) as usize];
        let mut n = 0;
        while film.read_exact(&mut image).is_ok() {
            let at = n * 1_000 / u64::from(fps);
            see(at, &image);
            progress((at as f64 / length_ms.max(1) as f64).min(1.0));
            n += 1;
        }
        let _ = child.wait();
        if n == 0 { Err(failed("image illisible")) } else { Ok(()) }
    }

    /// Son en mono, seize bits.
    fn listen(&self, source: &Path, rate: usize) -> Result<Vec<i16>> {
        let output = command(self.ffmpeg.as_deref().ok_or(Error::NoTools)?)
            .args(["-v", "error", "-nostdin", "-i"])
            .arg(source)
            .args(["-map", "0:a:0", "-ac", "1", "-ar", &rate.to_string(), "-f", "s16le", "pipe:1"])
            .output()
            .map_err(failed)?;
        if !output.status.success() {
            return Err(failed("son illisible"));
        }
        Ok(output.stdout.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
    }

    /// Le décodeur habituel ignore la transparence des vidéos WebM.
    fn decoder(&self, source: &Path) -> Option<String> {
        let output = command(self.ffprobe.as_deref()?)
            .args(["-v", "error", "-select_streams", "v:0", "-show_entries", "stream=codec_name", "-of", "csv=p=0"])
            .arg(source)
            .output()
            .ok()?;
        match String::from_utf8_lossy(&output.stdout).trim() {
            "vp9" => Some("libvpx-vp9".into()),
            "vp8" => Some("libvpx".into()),
            _ => None,
        }
    }

    fn loudness_with(&self, montage: &Montage, envelopes: &Envelopes, cancel: &AtomicBool) -> Result<Loudness> {
        if cancel.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        let output = command(self.ffmpeg.as_deref().ok_or(Error::NoTools)?)
            .args(["-hide_banner", "-loglevel", "info", "-nostdin", "-nostats"])
            .args(loudness_args(montage, &envelopes.0))
            .output()
            .map_err(failed)?;
        let text = String::from_utf8_lossy(&output.stderr);
        if !output.status.success() {
            return Err(failed(text.lines().last().unwrap_or("mesure impossible")));
        }
        Ok(parse_loudness(&text))
    }

    fn quick(&self, args: Vec<String>) -> Result<()> {
        self.run(args, 1, &AtomicBool::new(false), &|_| {})
    }
}

impl MediaTools for Ffmpeg {
    fn available(&self) -> bool {
        self.ffmpeg.is_some() && self.ffprobe.is_some()
    }

    fn probe(&self, path: &Path, category: Category) -> Result<MediaInfo> {
        let output = command(self.ffprobe.as_deref().ok_or(Error::NoTools)?)
            .args(["-v", "error", "-show_format", "-show_streams", "-of", "json"])
            .arg(path)
            .output()
            .map_err(failed)?;
        let json: Value = serde_json::from_slice(&output.stdout).unwrap_or_default();
        let streams = json["streams"].as_array().map(Vec::as_slice).unwrap_or_default();
        let of = |kind: &str| streams.iter().find(|s| s["codec_type"] == kind);
        let (video, audio) = (of("video"), of("audio"));
        let readable = if category == Category::Audio { audio.is_some() } else { video.is_some() };
        if !output.status.success() || !readable {
            return Err(failed("fichier illisible ou incomplet"));
        }
        let animated = video.is_some_and(|v| v["codec_name"] == "gif");
        let number = |v: &Value| v.as_u64().unwrap_or(0) as u32;
        let (mut width, mut height) = video.map(|v| (number(&v["width"]), number(&v["height"]))).unwrap_or_default();
        // Les vidéos de téléphone sont souvent stockées couchées, avec une rotation.
        let rotation = video
            .and_then(|v| v["side_data_list"].as_array())
            .and_then(|l| l.iter().find_map(|d| d["rotation"].as_f64()))
            .unwrap_or(0.0);
        if (rotation.abs() - 90.0).abs() < 1.0 || (rotation.abs() - 270.0).abs() < 1.0 {
            (width, height) = (height, width);
        }
        let duration = json["format"]["duration"].as_str().and_then(|d| d.parse::<f64>().ok()).unwrap_or(0.0);
        Ok(MediaInfo {
            duration_ms: if category == Category::Image && !animated { 0 } else { (duration * 1_000.0).round() as u64 },
            width,
            height,
            has_audio: audio.is_some(),
        })
    }

    fn poster(&self, source: &Path, at_ms: u64, target: &Path) -> Result<()> {
        let copy = target.with_extension("index.mkv");
        let result = self.indexed(source, copy.clone(), &AtomicBool::new(false)).and_then(|source| {
            atomically(target, |out| {
                self.quick(args![
                    "-ss",
                    seconds(at_ms),
                    "-i",
                    source.display(),
                    "-frames:v",
                    1,
                    "-vf",
                    "scale='min(480,iw)':-2",
                    "-q:v",
                    4,
                    "-f",
                    "mjpeg",
                    out.display()
                ])
            })
        });
        let _ = fs::remove_file(copy);
        result
    }

    fn moment(&self, proxy: &Path, at_ms: u64, target: &Path) -> Result<()> {
        atomically(target, |out| {
            self.quick(args![
                "-ss",
                seconds(at_ms),
                "-i",
                proxy.display(),
                "-frames:v",
                1,
                "-an",
                "-vf",
                "scale=-2:120",
                "-q:v",
                5,
                "-f",
                "mjpeg",
                out.display()
            ])?;
            // Au-delà de la fin, ffmpeg réussit sans rien écrire.
            if fs::metadata(out).map_or(0, |m| m.len()) == 0 { Err(Error::NotFound) } else { Ok(()) }
        })
    }

    fn proxy(&self, source: &Path, duration_ms: u64, target: &Path, progress: OnProgress) -> Result<()> {
        atomically(target, |out| {
            let args = args![
                "-i",
                source.display(),
                "-map",
                "0:v:0",
                "-map",
                "0:a:0?",
                "-vf",
                "scale='if(gt(iw,ih),min(960,iw),min(540,iw))':-2,format=yuv420p",
                "-c:v",
                "libx264",
                "-preset",
                "veryfast",
                "-crf",
                26,
                "-g",
                15,
                "-threads",
                4,
                "-c:a",
                "aac",
                "-b:a",
                "128k",
                "-movflags",
                "+faststart",
                "-f",
                "mp4",
                out.display()
            ];
            self.run(args, duration_ms, &AtomicBool::new(false), progress)
        })
    }

    fn samples(&self, source: &Path, rate: usize) -> Result<Vec<f32>> {
        Ok(self.listen(source, rate)?.iter().map(|s| f32::from(*s) / 32_768.0).collect())
    }

    fn waveform(&self, source: &Path, target: &Path) -> Result<()> {
        let samples = self.listen(source, SAMPLE_RATE)?;
        let peaks: Vec<u8> = samples
            .chunks(SAMPLE_RATE / WAVE_RATE)
            .map(|c| (c.iter().map(|s| s.unsigned_abs()).max().unwrap_or(0) >> 7).min(255) as u8)
            .collect();
        atomically(target, |out| fs::write(out, peaks).map_err(failed))
    }

    fn changes(
        &self,
        source: &Path,
        size: (u32, u32),
        from_ms: u64,
        length_ms: u64,
        progress: OnProgress,
    ) -> Result<Vec<(u64, Change)>> {
        let small = reduced(size, attention::ACTION_WIDTH);
        let mut before: Vec<u8> = Vec::new();
        let mut found = Vec::new();
        self.watch(source, (from_ms, length_ms), attention::ACTION_FPS, small, progress, &mut |at, image| {
            if !before.is_empty() {
                found.push((at, attention::change(&before, image, (small.0 as usize, small.1 as usize))));
            }
            before.clear();
            before.extend_from_slice(image);
        })?;
        Ok(found)
    }

    fn faces(
        &self,
        source: &Path,
        size: (u32, u32),
        from_ms: u64,
        length_ms: u64,
        progress: OnProgress,
    ) -> Result<Vec<(u64, Option<(f64, f64)>)>> {
        let small = reduced(size, attention::FACE_WIDTH);
        let mut finder = Faces::new().map_err(failed)?;
        let mut found = Vec::new();
        self.watch(source, (from_ms, length_ms), attention::FACE_FPS, small, progress, &mut |at, image| {
            found.push((at, finder.find(image, small)));
        })?;
        Ok(found)
    }

    fn render(
        &self,
        montage: &Montage,
        target: &Path,
        live: &Path,
        cancel: &AtomicBool,
        progress: OnProgress,
    ) -> Result<()> {
        let envelopes = Envelopes::write(montage, target)?;
        let gain = match montage.loudness {
            Some(wanted) => correction(self.loudness_with(montage, &envelopes, cancel)?, wanted),
            None => 0.0,
        };
        let decoders: Vec<_> = montage
            .clips
            .iter()
            .filter_map(|c| c.crossing.as_ref())
            .filter_map(|c| if let Look::Template(t) = &c.look { Some(self.decoder(&t.path)) } else { None })
            .collect();
        let layer_decoders: Vec<_> =
            montage.layers.iter().map(|l| if l.still { None } else { self.decoder(&l.path) }).collect();
        let folder = Subtitles::write(montage, &target.with_extension("sous-titres"))?;
        let write = |name: String, data: Vec<u8>| {
            let path = folder.path().join(name);
            fs::write(&path, data).map(|()| path).map_err(failed)
        };
        let finishes = montage.clips.iter().enumerate().map(|(i, c)| (format!("plan{i}"), &c.finish));
        let layers = montage.layers.iter().enumerate().map(|(n, l)| (format!("calque{n}"), &l.finish));
        for (name, finish) in finishes.chain(layers) {
            if let Some(table) = &finish.table {
                write(table_name(&name), table.cube().into_bytes())?;
            }
        }
        let mut masks = Vec::new();
        for (n, layer) in montage.layers.iter().enumerate() {
            let (w, h) = overlay_size(layer, montage.size());
            let data = if layer.shape == Shape::Rect { Vec::new() } else { shape_mask(layer.shape, w, h) };
            masks.push(write(format!("masque{n}.pgm"), data)?);
        }
        let mut cards = Vec::new();
        for (n, layer) in montage.layers.iter().enumerate() {
            let Some(card) = &layer.card else {
                cards.push(String::new());
                continue;
            };
            let frame = montage.size();
            let unit = f64::from(frame.0.min(frame.1));
            let steps = card_steps(layer, montage.fps());
            let size = overlay_size(layer, frame);
            let mut former: Option<(String, PathBuf)> = None;
            for (i, step) in steps.iter().enumerate() {
                if cancel.load(Ordering::Relaxed) {
                    return Err(Error::Cancelled);
                }
                let svg = card::svg(card, size, unit, layer.arrival(), *step);
                let name = format!("carte{n}-{i:04}.png");
                // Entre deux lettres, l'image ne change pas : un lien suffit.
                if let Some((same, path)) = &former
                    && *same == svg
                    && fs::hard_link(path, folder.path().join(&name)).is_ok()
                {
                    continue;
                }
                let path = write(name, card::png(&svg, size, &card.color)?)?;
                former = Some((svg, path));
            }
            cards.push(format!("carte{n}-%04d.png"));
        }
        let prepared = Prepared {
            target,
            live,
            envelopes: &envelopes.0,
            decoders: &decoders,
            layer_decoders: &layer_decoders,
            masks: &masks,
            cards: &cards,
            gain,
            threads: threads(),
        };
        let montage = &self.seekable(montage, folder.path(), cancel)?;
        self.run_in(folder.path(), render_args(montage, &prepared), montage.total_ms(), cancel, progress)
            .map_err(|e| unreadable(e, montage.clips.len()))
    }

    fn loudness(&self, montage: &Montage, near: &Path) -> Result<Loudness> {
        self.loudness_with(montage, &Envelopes::write(montage, near)?, &AtomicBool::new(false))
    }

    fn inspect(&self, source: &Path, still: bool) -> Result<Blend> {
        const SIDE: usize = 16;
        let decoder = self.decoder(source);
        let output = command(self.ffmpeg.as_deref().ok_or(Error::NoTools)?)
            .args(["-v", "error", "-nostdin", "-t", "15"])
            .args(decoder.iter().flat_map(|d| ["-c:v", d]))
            .arg("-i")
            .arg(source)
            .args([
                "-map",
                "0:v:0",
                "-vf",
                &format!("{}scale={SIDE}:{SIDE},format=rgba", if still { "" } else { "fps=12," }),
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .output()
            .map_err(failed)?;
        let frames: Vec<&[u8]> = output.stdout.chunks_exact(SIDE * SIDE * 4).collect();
        if frames.is_empty() {
            return Err(failed("modèle illisible"));
        }
        Ok(guess_blend(&frames, still))
    }

    fn strip(&self, template: &Template, aspect: Aspect, target: &Path) -> Result<()> {
        let decoder = self.decoder(&template.path);
        atomically(target, |out| self.quick(strip_args(template, decoder.as_deref(), aspect, out)))
    }

    fn frames(&self, source: &Path, duration_ms: u64, target: &Path) -> Result<()> {
        let count = frame_count(duration_ms);
        let rate = count as f64 * 1_000.0 / duration_ms.max(1) as f64;
        let filters = format!(
            "fps={rate:.5},tpad=stop={count}:stop_mode=clone,trim=end_frame={count},scale='min(300,iw)':-2,format=rgba,tile={FRAME_COLUMNS}x{}",
            count.div_ceil(FRAME_COLUMNS)
        );
        atomically(target, |out| {
            self.quick(args![
                "-i",
                source.display(),
                "-vf",
                filters,
                "-frames:v",
                1,
                "-c:v",
                "png",
                "-f",
                "image2",
                out.display()
            ])
        })
    }

    fn treat(&self, source: &Path, treatment: &Treatment, target: &Path) -> Result<()> {
        atomically(target, |out| {
            self.quick(args![
                "-i",
                source.display(),
                "-map",
                "0:a:0",
                "-af",
                voice_filters(treatment),
                "-ar",
                48_000,
                "-c:a",
                "pcm_s16le",
                "-f",
                "wav",
                out.display()
            ])
        })
    }

    fn keep(&self, source: &Path, spans: &[Span], target: &Path) -> Result<()> {
        let labels = |name: &str| (0..spans.len()).map(|i| format!("[{name}{i}]")).collect::<String>();
        let mut graph = format!("[0:a:0]asplit={}{}", spans.len(), labels("a"));
        for (i, (start, end)) in spans.iter().enumerate() {
            graph += &format!(";[a{i}]atrim={}:{},asetpts=PTS-STARTPTS[b{i}]", seconds(*start), seconds(*end));
        }
        graph += &format!(";{}concat=n={}:v=0:a=1[son]", labels("b"), spans.len());
        self.quick(args![
            "-i",
            source.display(),
            "-filter_complex",
            graph,
            "-map",
            "[son]",
            "-c:a",
            "pcm_s16le",
            "-f",
            "wav",
            target.display()
        ])
    }
}

/// Courbes de volume, effacées à la fin de l'assemblage.
struct Envelopes(Vec<PathBuf>);

impl Envelopes {
    fn write(montage: &Montage, near: &Path) -> Result<Self> {
        let made = Self((0..montage.sounds.len()).map(|n| near.with_extension(format!("volume{n}"))).collect());
        for (sound, path) in montage.sounds.iter().zip(&made.0).filter(|(s, _)| !s.envelope.is_empty()) {
            fs::write(path, sound.envelope.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>()).map_err(failed)?;
        }
        Ok(made)
    }
}

impl Drop for Envelopes {
    fn drop(&mut self) {
        for path in &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

/// Lit le bilan de `ebur128`. Un silence donne « -inf ».
fn parse_loudness(text: &str) -> Loudness {
    let summary = text.rsplit_once("Summary:").map_or("", |(_, s)| s);
    let value = |name: &str| {
        let line = summary.lines().find_map(|l| l.trim().strip_prefix(name))?;
        line.split_whitespace().next()?.parse::<f64>().ok().filter(|v| v.is_finite())
    };
    Loudness { lufs: value("I:").unwrap_or(-70.0), peak: value("Peak:").unwrap_or(-70.0) }
}

/// Du plus technique au plus esthétique : nettoyer, équilibrer, puis colorer.
fn voice_filters(t: &Treatment) -> String {
    let part = |amount: u8| f64::from(amount) / 100.0;
    let mut chain = vec!["aresample=48000".to_owned()];
    // Plus fort, sans rien toucher d'autre : les graves d'une musique restent.
    if (Treatment { loud: false, ..*t }) != Treatment::default() {
        chain.push("highpass=f=75".into());
    }
    if t.noise > 0 {
        chain.push(format!("afftdn=nr={:.1}:nf={:.1}:tn=1", 6.0 + 24.0 * part(t.noise), -50.0 + 15.0 * part(t.noise)));
    }
    if t.pitch != 0 {
        let ratio = 2f64.powf(f64::from(t.pitch) / 12.0);
        chain.push(format!("asetrate={:.0},aresample=48000,atempo={:.6}", 48_000.0 * ratio, 1.0 / ratio));
    }
    if t.warmth > 0 {
        chain.push(format!("equalizer=f=170:t=q:w=0.9:g={:.1}", 6.0 * part(t.warmth)));
    }
    if t.clarity > 0 {
        let g = part(t.clarity);
        chain.push(format!("equalizer=f=380:t=q:w=1:g={:.1}", -3.0 * g));
        chain.push(format!("equalizer=f=3800:t=q:w=0.9:g={:.1},treble=f=9000:g={:.1}", 5.0 * g, 3.0 * g));
    }
    if t.compression > 0 {
        let g = part(t.compression);
        chain.push(format!(
            "acompressor=threshold={:.1}dB:ratio={:.2}:attack=6:release=140:knee=4:makeup={:.1}dB",
            -14.0 - 12.0 * g,
            1.5 + 3.5 * g,
            1.0 + 5.0 * g
        ));
    }
    if t.sibilance > 0 {
        chain.push(format!("deesser=i={:.2}:m=0.5:f=0.5", part(t.sibilance)));
    }
    if t.room > 0 {
        let g = part(t.room) * 0.45;
        chain.push(format!("aecho=0.9:0.9:29|47|83:{:.3}|{:.3}|{:.3}", g, g * 0.7, g * 0.45));
    }
    if t.leveled {
        chain.push("loudnorm=I=-16:TP=-1.5:LRA=8,aresample=48000".into());
    }
    if t.loud {
        chain.push("volume=2".into());
    }
    chain.push("alimiter=limit=0.95:level=0".into());
    chain.join(",")
}
