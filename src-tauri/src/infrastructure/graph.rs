//! Traduit un montage en arguments pour ffmpeg.
use std::path::{Path, PathBuf};

use super::{
    ffmpeg::seconds,
    picture::{Inputs, clip_filters, overlay_filters},
    subtitles,
};
use crate::domain::{
    card::color,
    console::{Bus, PEAK_Q, compressor},
    entity::{Aspect, CaptionStyle},
    export::Codec,
    mix::ENVELOPE_RATE,
    montage::{Clip, Look, Montage, Source, Template, to_frames},
    picture::Shape,
    settings::Quality,
    transition::Blend,
};

pub(super) const BACKGROUND: &str = "0x1B1C1E";
/// Étapes d'un modèle dans l'atelier. `TemplateLayer` lit la même grille.
const STEPS: u64 = 24;

macro_rules! args {
    ($($value:expr),* $(,)?) => { vec![$($value.to_string()),*] };
}
pub(super) use args;

/// Un modèle de transition ouvert par ffmpeg. `decoder` lit la transparence des WebM.
pub fn template_input(template: &Template, decoder: Option<&str>) -> Vec<String> {
    let mut input = Vec::new();
    if let Some(decoder) = decoder {
        input.extend(args!["-c:v", decoder]);
    }
    input.extend(args!["-i", template.path.display()]);
    input
}

/// Étire un modèle sur `frames` images et le prépare : masque gris, ou image à poser.
fn template_filter(template: &Template, w: u32, h: u32, fps: u64, frames: u64) -> String {
    let still = template.duration_ms == 0;
    let mask = matches!(template.blend, Blend::Mask | Blend::Reverse);
    let speed = if still { 1.0 } else { frames as f64 * 1_000.0 / (fps * template.duration_ms) as f64 };
    // La dernière image reste affichée si le fichier finit trop tôt.
    let timing = if still {
        format!("loop=loop={frames}:size=1,settb=1/{fps},setpts=N,trim=end_frame={frames},fps={fps}")
    } else {
        format!(
            "setpts=(PTS-STARTPTS)*{speed:.6},fps={fps},tpad=stop={frames}:stop_mode=clone,trim=end_frame={frames},setpts=PTS-STARTPTS,fps={fps}"
        )
    };
    let size = if mask {
        format!("scale={w}:{h}")
    } else {
        format!("scale={w}:{h}:force_original_aspect_ratio=increase,crop={w}:{h}")
    };
    let look = match template.blend {
        Blend::Mask | Blend::Reverse => {
            // Passer par le RVB donne un gris complet, de 0 à 255.
            let mut gray = "format=gbrp,extractplanes=g".to_owned();
            if template.blend == Blend::Reverse {
                gray += ",negate";
            }
            if still {
                // Un dégradé fixe : les zones noires laissent passer le nouveau plan en premier.
                gray += &format!(",geq=lum='clip((1.15*255*(N+0.5)/{frames}-lum(X,Y))/0.15,0,255)'");
            }
            gray
        }
        Blend::Alpha => "format=rgba".into(),
        Blend::Black => "format=gbrp".into(),
        Blend::Green => "chromakey=0x00D030:0.15:0.06,despill=type=green,format=rgba".into(),
    };
    format!("{timing},{size},setsar=1,{look}")
}

/// Les étapes d'un modèle, rangées dans une grille de six colonnes.
pub fn strip_args(template: &Template, decoder: Option<&str>, aspect: Aspect, target: &Path) -> Vec<String> {
    let (w, h) = match aspect {
        Aspect::Portrait => (216, 384),
        Aspect::Square => (270, 270),
        Aspect::Landscape => (384, 216),
    };
    let ready = template_filter(template, w, h, STEPS, STEPS);
    let graph = if matches!(template.blend, Blend::Mask | Blend::Reverse) {
        format!("[0:v:0]{ready}[m];color=c=white:s={w}x{h}:r={STEPS}:d=1,format=rgba[p];[p][m]alphamerge,tile=6x4[o]")
    } else {
        format!("[0:v:0]{ready},format=rgba,tile=6x4[o]")
    };
    let mut all = template_input(template, decoder);
    all.extend(args![
        "-filter_complex",
        graph,
        "-map",
        "[o]",
        "-frames:v",
        1,
        "-c:v",
        "png",
        "-f",
        "image2",
        target.display()
    ]);
    all
}

/// Une transition entre deux morceaux de `frames` images, `a` puis `b`.
fn crossing(look: &Look, a: &str, b: &str, model: usize, n: usize, size: (u32, u32), fps: u64, frames: u64) -> String {
    let (w, h) = size;
    let exact = format!(
        "format=yuv420p,setsar=1,tpad=stop=2:stop_mode=clone,trim=end_frame={frames},setpts=PTS-STARTPTS,fps={fps}[x{n}]"
    );
    let template = match look {
        Look::Native(kind) => {
            let name = kind.filter().unwrap_or("fade");
            let duration = frames as f64 / fps as f64;
            return format!("{a}{b}xfade=transition={name}:duration={duration:.6}:offset=0,{exact}");
        }
        Look::Template(template) => template,
    };
    let ready = format!("[{model}:v:0]{}[m{n}]", template_filter(template, w, h, fps, frames));
    if matches!(template.blend, Blend::Mask | Blend::Reverse) {
        return format!(
            "{ready};{b}format=yuva420p[b{n}k];[b{n}k][m{n}]alphamerge[k{n}];{a}[k{n}]overlay=format=auto,{exact}"
        );
    }
    // Posé sur la coupe, qui tombe au milieu du modèle.
    let half = frames / 2;
    let base = if half == 0 {
        format!("{a}nullsink;{b}null[j{n}]")
    } else {
        format!(
            "{a}trim=end_frame={half},setpts=PTS-STARTPTS[p{n}];{b}trim=start_frame={half},setpts=PTS-STARTPTS[q{n}];\
             [p{n}][q{n}]concat=n=2:v=1:a=0,fps={fps}[j{n}]"
        )
    };
    let laid = if template.blend == Blend::Black {
        format!("[j{n}]format=gbrp[g{n}];[g{n}][m{n}]blend=all_mode=screen,{exact}")
    } else {
        format!("[j{n}][m{n}]overlay=format=auto,{exact}")
    };
    format!("{ready};{base};{laid}")
}

/// Fichiers préparés pour l'assemblage.
pub struct Prepared<'a> {
    pub target: &'a Path,
    pub live: &'a Path,
    pub envelopes: &'a [PathBuf],
    /// Suivent l'ordre des modèles de transition du montage.
    pub decoders: &'a [Option<String>],
    /// Suivent l'ordre des calques.
    pub layer_decoders: &'a [Option<String>],
    pub masks: &'a [PathBuf],
    /// Textes et dessins, qui suivent l'ordre des calques. Vides pour les autres.
    pub cards: &'a [String],
    /// Correction du volume final, en dB.
    pub gain: f64,
    /// Fils de calcul pour les effets, et autant pour l'encodage.
    pub threads: usize,
}

/// Entrées de ffmpeg, numérotées dans l'ordre où elles sont ajoutées.
#[derive(Default)]
struct Files {
    args: Vec<String>,
    count: usize,
}

impl Files {
    fn add(&mut self, args: Vec<String>) -> usize {
        self.args.extend(args);
        self.count += 1;
        self.count - 1
    }
}

/// Tout le son du montage, jusqu'à la sortie `[son]`.
fn sound_graph(
    montage: &Montage,
    files: &mut Files,
    graph: &mut Vec<String>,
    clips: &[Option<usize>],
    prepared: &Prepared,
) {
    let end = seconds(montage.total_ms());
    let mut mixed: Vec<Vec<String>> = vec![Vec::new(); montage.buses.len()];
    let mut start = 0;
    for (i, clip) in montage.clips.iter().enumerate() {
        if let (Some(input), true, Source::Video(_)) = (clips[i], clip.volume > 0.0, &clip.source) {
            graph.push(sound_filter(input, clip.duration_ms, clip.speed, clip.volume, start, &format!("a{i}")));
            mixed[0].push(format!("[a{i}]"));
        }
        start += clip.duration_ms;
    }
    for (n, sound) in montage.sounds.iter().enumerate() {
        let input =
            files.add(args!["-ss", seconds(sound.in_ms), "-t", seconds(sound.duration_ms), "-i", sound.path.display()]);
        if sound.envelope.is_empty() {
            graph.push(sound_filter(input, sound.duration_ms, 1.0, sound.volume, sound.start_ms, &format!("s{n}")));
        } else {
            let curve =
                files.add(args!["-f", "f32le", "-ar", ENVELOPE_RATE, "-ac", 1, "-i", prepared.envelopes[n].display()]);
            let length = seconds(sound.duration_ms);
            // Une fin exacte : une courbe infinie peut bloquer la multiplication.
            graph.push(format!(
                "[{curve}:a:0]aresample=48000,pan=stereo|c0=c0|c1=c0,apad=pad_dur=0.1,atrim=duration={length},asetpts=PTS-STARTPTS[c{n}e]"
            ));
            graph.push(format!(
                "[{input}:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,atrim=duration={length},asetpts=PTS-STARTPTS[b{n}e]"
            ));
            graph.push(format!("[b{n}e][c{n}e]amultiply,adelay={}:all=1[s{n}]", sound.start_ms));
        }
        mixed[sound.bus].push(format!("[s{n}]"));
    }
    let mut buses = String::new();
    let mut count = 0;
    for (n, (inputs, bus)) in mixed.iter().zip(&montage.buses).enumerate() {
        if inputs.is_empty() || bus.volume <= 0.0 {
            // Une sortie sans destination arrête ffmpeg.
            graph.extend(inputs.iter().map(|label| format!("{label}anullsink")));
            continue;
        }
        let mix = if inputs.len() == 1 {
            String::new()
        } else {
            format!("amix=inputs={}:normalize=0:duration=longest,", inputs.len())
        };
        graph.push(format!("{}{mix}{}[p{n}]", inputs.concat(), bus_filters(bus)));
        buses += &format!("[p{n}]");
        count += 1;
    }
    if count == 0 {
        graph.push(format!("anullsrc=r=48000:cl=stereo:d={end}[son]"));
        return;
    }
    let volume = montage.master_volume.clamp(0.0, 2.0) * 10f64.powf(prepared.gain / 20.0);
    // Un silence de longueur exacte : sans fin, ffmpeg ne s'arrête parfois jamais.
    graph.push(format!(
        "{buses}amix=inputs={count}:normalize=0:duration=longest,volume={volume:.4},alimiter=limit=0.95:level=0,apad=whole_dur={end},atrim=duration={end}[son]"
    ));
}

/// Même ordre que la table de mixage de l'atelier.
fn bus_filters(bus: &Bus) -> String {
    let mut chain = vec!["aformat=sample_fmts=fltp:channel_layouts=stereo".to_owned()];
    if bus.low_cut > 0.0 {
        chain.push(format!("highpass=f={:.0}:t=q:w=0.707", bus.low_cut));
    }
    for (i, band) in bus.bands.iter().enumerate().filter(|(_, b)| b.gain != 0.0) {
        let (freq, gain) = (band.freq, band.gain);
        chain.push(match i {
            0 => format!("lowshelf=f={freq:.0}:g={gain:.1}:t=s:w=1"),
            3 => format!("highshelf=f={freq:.0}:g={gain:.1}:t=s:w=1"),
            _ => format!("equalizer=f={freq:.0}:g={gain:.1}:t=q:w={PEAK_Q}"),
        });
    }
    if bus.compression > 0.0 {
        let (threshold, ratio, makeup) = compressor(bus.compression);
        chain.push(format!(
            "acompressor=threshold={threshold:.1}dB:ratio={ratio:.2}:attack=5:release=150:knee=1:detection=peak:link=maximum:makeup={makeup:.1}dB"
        ));
    }
    if bus.pan != 0.0 {
        let angle = if bus.pan <= 0.0 { bus.pan + 1.0 } else { bus.pan } * std::f64::consts::FRAC_PI_2;
        let (l, r) = (angle.cos(), angle.sin());
        chain.push(if bus.pan <= 0.0 {
            format!("pan=stereo|c0=c0+{l:.4}*c1|c1={r:.4}*c1")
        } else {
            format!("pan=stereo|c0={l:.4}*c0|c1=c1+{r:.4}*c0")
        });
    }
    chain.push(format!("volume={:.4}", bus.volume));
    chain.join(",")
}

/// Écoute le mélange complet sans rien écrire : volume perçu et crête.
pub fn loudness_args(montage: &Montage, envelopes: &[PathBuf]) -> Vec<String> {
    let mut files = Files::default();
    let mut graph = Vec::new();
    let clips: Vec<Option<usize>> = montage
        .clips
        .iter()
        .map(|clip| match &clip.source {
            Source::Video(path) if clip.volume > 0.0 => Some(files.add(clip_input(clip, path, clip.duration_ms))),
            _ => None,
        })
        .collect();
    let nowhere = Path::new("");
    let prepared = Prepared {
        target: nowhere,
        live: nowhere,
        envelopes,
        decoders: &[],
        layer_decoders: &[],
        masks: &[],
        cards: &[],
        gain: 0.0,
        threads: 2,
    };
    // Sans limiteur final, la crête mesurée serait celle du limiteur.
    sound_graph(montage, &mut files, &mut graph, &clips, &prepared);
    graph.push("[son]ebur128=peak=true[mesure]".into());
    let mut all = files.args;
    all.extend(args!["-filter_complex", graph.join(";"), "-map", "[mesure]", "-f", "null", "-"]);
    all
}

fn clip_input(clip: &Clip, path: &Path, duration_ms: u64) -> Vec<String> {
    // Une image de marge : la coupe exacte se fait plus bas, à l'image près.
    let length = (duration_ms as f64 * clip.speed) as u64 + 100;
    args!["-ss", seconds(clip.in_ms), "-t", seconds(length), "-i", path.display()]
}

/// Au-delà, les lecteurs se partagent la mémoire.
const MANY: usize = 6;
/// Plus long, relire le passage retiré coûterait plus cher qu'ouvrir le fichier une autre fois.
const SKIPPED_MS: u64 = 5_000;

/// Longueur de la suite qui commence à chaque plan : des morceaux du même fichier, dans l'ordre,
/// séparés par de petites coupes. 0 pour un plan qui appartient à une suite commencée avant lui.
/// Une vidéo montée par le texte en a des dizaines : un lecteur pour chacun remplirait la mémoire.
fn runs(clips: &[Clip]) -> Vec<usize> {
    let end = |c: &Clip| c.in_ms + (c.duration_ms as f64 * c.speed) as u64;
    let follows = |a: &Clip, b: &Clip| {
        matches!((&a.source, &b.source), (Source::Video(x), Source::Video(y)) if x == y)
            && a.speed == b.speed
            && b.crossing.is_none()
            && b.in_ms >= end(a)
            && b.in_ms - end(a) <= SKIPPED_MS
    };
    let mut runs = Vec::with_capacity(clips.len());
    while runs.len() < clips.len() {
        let rest = &clips[runs.len()..];
        let long = 1 + rest.windows(2).take_while(|pair| follows(&pair[0], &pair[1])).count();
        runs.push(long);
        runs.extend(std::iter::repeat_n(0, long - 1));
    }
    runs
}

/// Une seule lecture pour toute la suite, dont chaque plan garde sa partie.
fn shared_input(clips: &[Clip], path: &Path, first: usize) -> (Vec<String>, String) {
    let from = clips[0].in_ms;
    let length = |c: &Clip| (c.duration_ms as f64 * c.speed) as u64;
    let last = &clips[clips.len() - 1];
    // La transition qui suit prolonge le dernier plan : elle dure au plus cinq secondes.
    let margin = (5_000.0 * last.speed) as u64;
    let whole = last.in_ms - from + length(last) + margin;
    let labels: String = (0..clips.len()).map(|n| format!("[r{}e]", first + n)).collect();
    let mut parts = format!("split={}{labels}", clips.len());
    for (n, clip) in clips.iter().enumerate() {
        let start = clip.in_ms - from;
        let more = if n + 1 == clips.len() { margin } else { 100 };
        let (i, at, end) = (first + n, seconds(start), seconds(start + length(clip) + more));
        parts += &format!(";[r{i}e]trim=start={at}:end={end},setpts=PTS-{at}/TB[r{i}]");
    }
    (args!["-ss", seconds(from), "-t", seconds(whole), "-i", path.display()], parts)
}

pub fn render_args(montage: &Montage, prepared: &Prepared) -> Vec<String> {
    let (w, h) = montage.size();
    let fps = montage.fps();
    let total = montage.total_ms();
    let with_picture = !montage.export.audio_only;
    let mut files = Files::default();
    let mut graph: Vec<String> = Vec::new();
    let (frames, crossings) = (montage.frames(), montage.crossings());
    let mut film: Vec<String> = Vec::new();
    let mut decoders = prepared.decoders.iter();
    // Entrée du son de chaque plan, puis de son image.
    let mut clips = Vec::new();
    let mut heads = Vec::new();
    let runs = if with_picture { runs(&montage.clips) } else { vec![1; montage.clips.len()] };
    // Chaque lecteur garde des images en mémoire, d'autant plus qu'il a de fils.
    let thrifty = runs.iter().filter(|n| **n > 0).count() > MANY;

    for (i, clip) in montage.clips.iter().enumerate() {
        if let (Source::Video(path), true) = (&clip.source, runs[i] != 1) {
            if runs[i] > 1 {
                let (picture, parts) = shared_input(&montage.clips[i..i + runs[i]], path, i);
                let file = files.add(picture);
                graph.push(format!("[{file}:v:0]{parts}"));
            }
            heads.push(format!("[r{i}]"));
            let heard = clip.volume > 0.0;
            clips.push(heard.then(|| files.add([args!["-vn"], clip_input(clip, path, clip.duration_ms)].concat())));
            continue;
        }
        // Le plan continue pendant la transition du suivant.
        let tail = crossings.get(i + 1).copied().unwrap_or(0);
        let lasting = clip.duration_ms + tail * 1_000 / fps + 100;
        let input = match &clip.source {
            Source::Video(path) => {
                let few = if thrifty { args!["-threads", 2] } else { Vec::new() };
                [few, clip_input(clip, path, lasting)].concat()
            }
            Source::Image(path) => {
                args!["-loop", 1, "-framerate", fps, "-t", seconds(lasting), "-i", path.display()]
            }
            Source::Loop(path) => args!["-stream_loop", -1, "-t", seconds(lasting), "-i", path.display()],
            Source::Plain(hex) => {
                let hex = color(hex, "#1B1C1E").replace('#', "0x");
                args!["-f", "lavfi", "-t", seconds(lasting), "-i", format!("color=c={hex}:s={w}x{h}:r={fps}")]
            }
            Source::Missing => {
                args!["-f", "lavfi", "-t", seconds(lasting), "-i", format!("color=c={BACKGROUND}:s={w}x{h}:r={fps}")]
            }
        };
        let file = files.add(input);
        heads.push(format!("[{file}:v:0]"));
        clips.push(Some(file));
    }
    for (i, clip) in montage.clips.iter().enumerate().filter(|_| with_picture) {
        let count = frames[i] + crossings.get(i + 1).copied().unwrap_or(0);
        clip_filters(&mut graph, clip, i, std::mem::take(&mut heads[i]), (w, h), fps, count);
        let head = crossings[i];
        let parts: Vec<(&str, u64, u64)> = [("h", 0, head), ("c", head, frames[i]), ("t", frames[i], count)]
            .into_iter()
            .filter(|(_, from, to)| to > from)
            .collect();
        if parts.len() > 1 {
            let labels: String = parts.iter().map(|(name, ..)| format!("[{name}{i}s]")).collect();
            graph.push(format!("[v{i}]split={}{labels}", parts.len()));
            for (name, from, to) in &parts {
                graph.push(format!(
                    "[{name}{i}s]trim=start_frame={from}:end_frame={to},setpts=PTS-STARTPTS,fps={fps}[{name}{i}]"
                ));
            }
        }
        let whole = |name: &str| {
            if parts.len() > 1 { format!("[{name}{i}]") } else { format!("[v{i}]") }
        };
        if let Some(cross) = &clip.crossing {
            let before = if i == 0 {
                // Le premier plan sort du noir.
                let length = head as f64 / fps as f64;
                graph.push(format!("color=c=black:s={w}x{h}:r={fps}:d={length:.6},format=yuv420p,setsar=1[noir]"));
                "[noir]".to_owned()
            } else {
                format!("[t{}]", i - 1)
            };
            let model = if let Look::Template(template) = &cross.look {
                files.add(template_input(template, decoders.next().and_then(Option::as_deref)))
            } else {
                0
            };
            graph.push(crossing(&cross.look, &before, &whole("h"), model, i, (w, h), fps, head));
            film.push(format!("[x{i}]"));
        }
        if frames[i] > head {
            film.push(whole("c"));
        }
    }
    sound_graph(montage, &mut files, &mut graph, &clips, prepared);

    if !with_picture {
        // Les images des plans ne sont pas lues.
        let mut all = files.args;
        all.extend(args![
            "-filter_complex",
            graph.join(";"),
            "-map",
            "[son]",
            "-c:a",
            "libmp3lame",
            "-b:a",
            "256k",
            "-f",
            "mp3",
            prepared.target.display()
        ]);
        return all;
    }

    let extra = seconds(total - montage.clips_ms());
    graph.push(format!(
        "{}concat=n={}:v=1:a=0,tpad=stop_mode=clone:stop_duration={extra},fps={fps}[montage]",
        film.concat(),
        film.len()
    ));
    let mut base = "[montage]".to_owned();
    for (n, layer) in montage.layers.iter().enumerate() {
        let span = (to_frames(layer.start_ms, fps), to_frames(layer.start_ms + layer.duration_ms, fps));
        if span.0 >= to_frames(total, fps) || span.1 <= span.0 {
            continue;
        }
        let length = seconds(layer.duration_ms + 100);
        let mut input = Vec::new();
        if layer.card.is_some() {
            // La dernière image reste ensuite à l'écran.
            input.extend(args!["-framerate", fps]);
        } else if layer.still {
            input.extend(args!["-loop", 1, "-framerate", fps, "-t", length]);
        } else {
            if layer.repeat {
                input.extend(args!["-stream_loop", -1]);
            } else {
                input.extend(args!["-ss", seconds(layer.in_ms)]);
            }
            input.extend(args!["-t", length]);
            if let Some(decoder) = &prepared.layer_decoders[n] {
                input.extend(args!["-c:v", decoder]);
            }
        }
        if layer.card.is_some() {
            input.extend(args!["-i", prepared.cards[n]]);
        } else {
            input.extend(args!["-i", layer.path.display()]);
        }
        let file = files.add(input);
        let mask = (layer.shape != Shape::Rect).then(|| files.add(args!["-i", prepared.masks[n].display()]));
        base = overlay_filters(&mut graph, layer, n, &Inputs { file, mask }, &base, (w, h), fps, span);
    }
    let mut last = Vec::new();
    if !montage.captions.is_empty() && montage.look.style != CaptionStyle::None {
        last.push(subtitles::FILTER.to_owned());
    }
    let ending = montage.ending_ms.min(total);
    if ending > 0 {
        last.push(format!("fade=t=out:st={}:d={}", seconds(total - ending), seconds(ending)));
    }
    last.push("split[film][vue]".into());
    graph.push(format!("{base}{}", last.join(",")));
    graph.push("[vue]fps=2,scale=360:-2[apercu]".into());

    let export = &montage.export;
    let (preset, crf) = match export.quality {
        _ if export.draft => ("veryfast", 28),
        Quality::Light => ("medium", 26),
        Quality::Standard => ("medium", 22),
        Quality::High => ("medium", 18),
    };
    let mut all = args!["-filter_complex_threads", prepared.threads];
    all.extend(files.args);
    all.extend(args![
        "-filter_complex",
        graph.join(";"),
        "-map",
        "[film]",
        "-map",
        "[son]",
        "-threads",
        prepared.threads
    ]);
    all.extend(match export.codec {
        Codec::H264 => args!["-c:v", "libx264", "-preset", preset, "-crf", crf],
        // Même rendu à l'œil avec un chiffre plus haut. L'étiquette sert aux appareils Apple.
        Codec::H265 => args![
            "-c:v",
            "libx265",
            "-preset",
            preset,
            "-crf",
            crf + 4,
            "-tag:v",
            "hvc1",
            "-x265-params",
            "log-level=error"
        ],
    });
    all.extend(args![
        "-pix_fmt",
        "yuv420p",
        "-r",
        fps,
        "-c:a",
        "aac",
        "-b:a",
        "192k",
        "-movflags",
        "+faststart",
        "-f",
        "mp4",
        prepared.target.display(),
        "-map",
        "[apercu]",
        "-c:v",
        "mjpeg",
        "-q:v",
        5,
        "-pix_fmt",
        "yuvj420p",
        "-f",
        "image2",
        "-update",
        1,
        "-atomic_writing",
        1,
        prepared.live.display(),
    ]);
    all
}

fn sound_filter(input: usize, duration_ms: u64, speed: f64, volume: f64, start_ms: u64, output: &str) -> String {
    // La hauteur de la voix ne change pas avec la vitesse. ffmpeg descend à 0,5 au plus.
    let tempo = match speed {
        1.0 => String::new(),
        s if s < 0.5 => format!("atempo=0.5,atempo={:.4},", s / 0.5),
        s => format!("atempo={s:.4},"),
    };
    format!(
        "[{input}:a:0]aresample=48000,aformat=sample_fmts=fltp:channel_layouts=stereo,{tempo}atrim=duration={},asetpts=PTS-STARTPTS,volume={volume:.3},adelay={start_ms}:all=1[{output}]",
        seconds(duration_ms)
    )
}
