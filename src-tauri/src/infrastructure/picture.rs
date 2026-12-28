//! Filtres ffmpeg d'une image : cadrage, effets, couleurs et calques.
use super::graph::BACKGROUND;
use crate::domain::{
    entity::Fit,
    montage::{Clip, Finish, Overlay},
    picture::{Doses, Entrance, Framing, Idle, Key, Mode, Move, Shape, Window, window},
};

/// Suite de filtres. Une branche écrit d'abord ce qui précède.
struct Chain<'a> {
    graph: &'a mut Vec<String>,
    head: String,
    filters: Vec<String>,
    name: String,
    count: usize,
}

impl<'a> Chain<'a> {
    fn new(graph: &'a mut Vec<String>, head: String, name: String) -> Self {
        Self { graph, head, filters: Vec::new(), name, count: 0 }
    }

    fn add(&mut self, filter: impl Into<String>) {
        self.filters.push(filter.into());
    }

    fn label(&mut self) -> String {
        self.count += 1;
        format!("[{}_{}]", self.name, self.count)
    }

    /// Écrit la suite en cours et renvoie sa sortie.
    fn cut(&mut self) -> String {
        if !self.filters.is_empty() {
            let out = self.label();
            self.graph.push(format!("{}{}{out}", self.head, self.filters.join(",")));
            self.filters.clear();
            self.head = out;
        }
        self.head.clone()
    }

    fn fork(&mut self) -> (String, String) {
        let head = self.cut();
        let (a, b) = (self.label(), self.label());
        self.graph.push(format!("{head}split{a}{b}"));
        (a, b)
    }

    fn write(&mut self, inputs: &str, filters: &str) -> String {
        let out = self.label();
        self.graph.push(format!("{inputs}{filters}{out}"));
        out
    }

    fn end(mut self, out: &str) {
        if self.filters.is_empty() {
            self.add("null");
        }
        self.graph.push(format!("{}{}{out}", self.head, self.filters.join(",")));
    }
}

/// Nom de la table de couleurs d'un plan ou d'un calque, à côté des sous-titres.
pub fn table_name(name: &str) -> String {
    format!("{name}.cube")
}

/// Met exactement `count` images, en gardant la dernière si la source est trop courte.
fn exact(fps: u64, count: u64) -> String {
    format!("tpad=stop={count}:stop_mode=clone,trim=end_frame={count},setpts=PTS-STARTPTS,fps={fps}")
}

/// Du fichier au plan dans son cadre, effets et couleurs compris. `head` : son entrée. `count` : images à produire.
pub fn clip_filters(
    graph: &mut Vec<String>,
    clip: &Clip,
    i: usize,
    head: String,
    size: (u32, u32),
    fps: u64,
    count: u64,
) {
    let (x, y, w, h) = clip.area.pixels(size);
    let mut chain = Chain::new(graph, head, format!("v{i}"));
    if clip.speed != 1.0 {
        chain.add(format!("setpts=PTS/{:.4}", clip.speed));
    }
    chain.add(format!("fps={fps},setsar=1"));
    let source = if clip.size.0 == 0 || clip.size.1 == 0 { (w, h) } else { clip.size };
    if clip.size.0 == 0 || clip.size.1 == 0 {
        chain.add(format!("scale={w}:{h}"));
    }
    let windows = windows(&clip.framing, clip.fit, source, (w, h));
    if windows.len() > 1 {
        chain.add(exact(fps, count));
        moving(&mut chain, &windows, clip.fit, source, (w, h), fps);
    } else {
        still(&mut chain, windows[0].1, clip.fit, source, (w, h));
        chain.add(format!("setsar=1,format=yuv420p,{}", exact(fps, count)));
    }
    geometry(&mut chain, &clip.finish.doses, (w, h), fps);
    colors(&mut chain, &clip.finish, &table_name(&format!("plan{i}")), (w, h));
    if (w, h) != size {
        chain.add(format!("pad={}:{}:{x}:{y}:color={BACKGROUND}", size.0, size.1));
    }
    chain.add(format!("setsar=1,format=yuv420p,fps={fps}"));
    chain.end(&format!("[v{i}]"));
}

fn windows(framing: &[Framing], fit: Fit, source: (u32, u32), target: (u32, u32)) -> Vec<(u64, Window)> {
    let wide = |(w, h): (u32, u32)| (f64::from(w), f64::from(h));
    let mut points = framing.to_vec();
    points.sort_by_key(|p| p.at_ms);
    points.dedup_by_key(|p| p.at_ms);
    if points.is_empty() {
        points.push(Framing::default());
    }
    let all: Vec<_> =
        points.iter().map(|p| (p.at_ms, window(p, fit != Fit::Cover, wide(source), wide(target)))).collect();
    if all.iter().all(|(_, w)| *w == all[0].1) { all[..1].to_vec() } else { all }
}

/// Copie floue qui remplit le cadre derrière une image entière.
fn backdrop((w, h): (u32, u32)) -> String {
    let small = |v: u32| (v / 8).max(8) * 2;
    let (sw, sh) = (small(w), small(h));
    format!(
        "scale={sw}:{sh}:force_original_aspect_ratio=increase,crop={sw}:{sh},gblur=sigma={:.1},eq=brightness=-0.08,scale={w}:{h}",
        f64::from(w.min(h)) / 90.0
    )
}

fn still(chain: &mut Chain, view: Window, fit: Fit, source: (u32, u32), (w, h): (u32, u32)) {
    let (sw, sh) = (f64::from(source.0), f64::from(source.1));
    let (left, top) = (view.left().max(0.0), view.top().max(0.0));
    let (right, bottom) = ((view.left() + view.w).min(sw), (view.top() + view.h).min(sh));
    let crop = format!("crop={:.0}:{:.0}:{left:.0}:{top:.0}", (right - left).max(2.0), (bottom - top).max(2.0));
    let inside = view.w <= sw + 0.5 && view.h <= sh + 0.5;
    if inside {
        chain.add(format!("{crop},scale={w}:{h}:flags=bicubic"));
        return;
    }
    let even = |v: f64, most: u32| ((v / 2.0).round() as u32 * 2).clamp(2, most);
    let (ow, oh) = (even((right - left) / view.w * f64::from(w), w), even((bottom - top) / view.h * f64::from(h), h));
    let (ox, oy) = ((w - ow) / 2, (h - oh) / 2);
    if fit != Fit::Blur {
        chain.add(format!("{crop},scale={ow}:{oh}:flags=bicubic,pad={w}:{h}:{ox}:{oy}:color={BACKGROUND}"));
        return;
    }
    let (front, back) = chain.fork();
    let back = chain.write(&back, &backdrop((w, h)));
    let front = chain.write(&front, &format!("{crop},scale={ow}:{oh}:flags=bicubic"));
    chain.head = format!("{back}{front}");
    chain.add(format!("overlay={ox}:{oy}"));
}

/// Valeur qui passe d'un point à l'autre en douceur. `n` est le numéro de l'image.
fn eased(points: &[(f64, f64)], n: &str) -> String {
    let mut text = format!("({:.4}", points[0].1);
    for pair in points.windows(2) {
        let ((from, a), (to, b)) = (pair[0], pair[1]);
        if (b - a).abs() > 0.0001 {
            let length = (to - from).max(1.0);
            text += &format!("+({:.4})*(0*st(0,clip(({n}-{from:.3})/{length:.3},0,1))+ld(0)*ld(0)*(3-2*ld(0)))", b - a);
        }
    }
    text + ")"
}

/// Cadrage qui bouge : `perspective` se déplace d'une fraction de pixel, sans trembler.
fn moving(chain: &mut Chain, views: &[(u64, Window)], fit: Fit, source: (u32, u32), (w, h): (u32, u32), fps: u64) {
    let (sw, sh) = (f64::from(source.0), f64::from(source.1));
    let most = |values: &mut dyn Iterator<Item = f64>| values.fold(f64::MIN, f64::max);
    let ratio = f64::from(w) / f64::from(h);
    // Toute la partie du fichier visitée pendant le plan, à la forme du cadre.
    let left = -most(&mut views.iter().map(|(_, v)| -v.left()));
    let top = -most(&mut views.iter().map(|(_, v)| -v.top()));
    let right = most(&mut views.iter().map(|(_, v)| v.left() + v.w));
    let bottom = most(&mut views.iter().map(|(_, v)| v.top() + v.h));
    let (bw, bh) = ((right - left).max((bottom - top) * ratio), (bottom - top).max((right - left) / ratio));
    // Ce qui dépasse du fichier est ajouté autour, puis une seule coupe donne la bonne zone.
    let (pl, pt) = ((-left).max(0.0).ceil(), (-top).max(0.0).ceil());
    let (pr, pb) = ((left + bw - sw).max(0.0).ceil(), (top + bh - sh).max(0.0).ceil());
    let blurred = fit == Fit::Blur;
    let back = blurred.then(|| {
        let (front, back) = chain.fork();
        chain.head = front;
        chain.write(&back, &backdrop((w, h)))
    });
    let fill = if blurred { "black@0" } else { BACKGROUND };
    chain.add(if blurred { "format=yuva420p" } else { "format=yuv420p" });
    if pl + pt + pr + pb > 0.0 {
        let even = |v: f64| (v / 2.0).ceil() * 2.0;
        let (pl2, pt2) = (even(pl), even(pt));
        chain.add(format!(
            "pad={:.0}:{:.0}:{pl2:.0}:{pt2:.0}:color={fill}",
            even(sw + pl2 + pr + 2.0),
            even(sh + pt2 + pb + 2.0)
        ));
        chain.add(format!("crop={bw:.0}:{bh:.0}:{:.0}:{:.0}", left + pl2, top + pt2));
    } else {
        chain.add(format!("crop={bw:.0}:{bh:.0}:{left:.0}:{top:.0}"));
    }
    let even = |v: f64| (v / 2.0).round() * 2.0;
    let cw = even(bw.clamp(f64::from(w), f64::from(w) * 2.4));
    let ch = even(cw / ratio);
    let scale = cw / bw;
    let edge = |of: &dyn Fn(&Window) -> f64, from: f64| {
        let points: Vec<_> =
            views.iter().map(|(at, v)| (*at as f64 * fps as f64 / 1_000.0, (of(v) - from) * scale)).collect();
        eased(&points, "(on-1)")
    };
    let (x0, x1) = (edge(&|v| v.left(), left), edge(&|v| v.left() + v.w, left));
    let (y0, y1) = (edge(&|v| v.top(), top), edge(&|v| v.top() + v.h, top));
    chain.add(format!(
        "scale={cw:.0}:{ch:.0}:flags=bicubic,perspective=x0='{x0}':y0='{y0}':x1='{x1}':y1='{y0}':x2='{x0}':y2='{y1}':x3='{x1}':y3='{y1}':interpolation=cubic:sense=source:eval=frame,scale={w}:{h}:flags=bicubic,setsar=1"
    ));
    if let Some(back) = back {
        let front = chain.cut();
        chain.head = format!("{back}{front}");
        chain.add("overlay=0:0");
    }
    chain.add("format=yuv420p");
}

/// Effets qui déplacent les points de l'image.
fn geometry(chain: &mut Chain, d: &Doses, (w, h): (u32, u32), fps: u64) {
    if d.flip {
        chain.add("hflip");
    }
    if d.mirror {
        let (a, b) = chain.fork();
        let half = w / 2;
        let left = chain.write(&a, &format!("crop={half}:{h}:0:0"));
        let right = chain.write(&b, &format!("crop={half}:{h}:0:0,hflip"));
        chain.head = format!("{left}{right}");
        chain.add(format!("hstack,scale={w}:{h}"));
    }
    if d.pulse > 0.0 || d.shake > 0.0 {
        let t = format!("((on-1)/{fps})");
        let zoom = format!("(1+{:.4}+{:.4}*pow(1-mod({t},0.5)/0.5,2))", 0.06 * d.shake, 0.18 * d.pulse);
        let dx = format!("{:.4}*(sin({t}*31)+sin({t}*47+1))", 0.012 * d.shake);
        let dy = format!("{:.4}*(sin({t}*37+2)+sin({t}*53))", 0.012 * d.shake);
        let edge = |side: &str, delta: &str, sign: &str| format!("{side}*(0.5{sign}0.5/{zoom}+{delta})");
        let (x0, x1) = (edge("W", &dx, "-"), edge("W", &dx, "+"));
        let (y0, y1) = (edge("H", &dy, "-"), edge("H", &dy, "+"));
        chain.add(format!(
            "perspective=x0='{x0}':y0='{y0}':x1='{x1}':y1='{y0}':x2='{x0}':y2='{y1}':x3='{x1}':y3='{y1}':sense=source:eval=frame"
        ));
    }
}

/// Netteté, couleurs, puis ce qui se pose dessus.
fn colors(chain: &mut Chain, finish: &Finish, table: &str, (w, h): (u32, u32)) {
    let d = &finish.doses;
    let unit = f64::from(w.min(h)) / 1_080.0;
    if d.pixel > 0.0 {
        let cell = (4.0 + 44.0 * d.pixel) * unit;
        let few = |side: u32| (f64::from(side) / cell).round().max(2.0);
        chain.add(format!("scale={:.0}:{:.0}:flags=area,scale={w}:{h}:flags=neighbor", few(w), few(h)));
    }
    if d.blur > 0.0 {
        chain.add(format!("gblur=sigma={:.2}", 30.0 * d.blur * unit));
    }
    if d.sharpen > 0.0 {
        chain.add(format!("unsharp=5:5:{:.2}:5:5:0", 1.5 * d.sharpen));
    }
    if d.glow > 0.0 {
        chain.add("format=gbrp");
        let (sharp, soft) = chain.fork();
        let soft = chain.write(&soft, &format!("gblur=sigma={:.2}", 24.0 * unit));
        chain.head = format!("{soft}{sharp}");
        chain.add(format!("blend=all_mode=screen:all_opacity={:.3}", 0.7 * d.glow));
    }
    if d.rgb > 0.0 {
        let shift = (16.0 * d.rgb * unit).round().max(1.0);
        chain.add(format!("rgbashift=rh=-{shift}:bh={shift}"));
    }
    if d.glitch > 0.0 {
        let shift = (28.0 * d.glitch * unit).round().max(2.0);
        chain.add(format!("rgbashift=rh=-{shift}:bh={shift}:enable='lt(mod(t,1.4),0.24)'"));
        // Deux bandes glissent de côté, à des moments différents.
        for (top, tall, push, from, to) in [(0.2, 0.12, 0.09, 0.0, 0.14), (0.55, 0.08, -0.12, 0.08, 0.24)] {
            let even = |v: f64| (v / 2.0).round() as i64 * 2;
            let (y, tall) = (even(top * f64::from(h)), even(tall * f64::from(h)).max(2));
            let x = even(push * d.glitch * f64::from(w));
            let (whole, strip) = chain.fork();
            let strip = chain.write(&strip, &format!("crop={w}:{tall}:0:{y}"));
            chain.head = format!("{whole}{strip}");
            chain.add(format!("overlay={x}:{y}:enable='between(mod(t,1.4),{from},{to})'"));
        }
    }
    if finish.table.is_some() {
        chain.add(format!("format=gbrp,lut3d={table}"));
    }
    if d.flicker > 0.0 {
        chain.add(format!("eq=brightness='{:.4}*(sin(t*43)+sin(t*71))':eval=frame", 0.03 * d.flicker));
    }
    if d.vignette > 0.0 {
        chain.add(format!("vignette=angle={:.4}", 1.1 * d.vignette));
    }
    if d.grain > 0.0 {
        chain.add(format!("format=yuv420p,noise=c0s={:.0}:c0f=t", (38.0 * d.grain).max(1.0)));
    }
    if d.scan > 0.0 {
        let step = (6.0 * unit).round().max(2.0);
        let thick = (step / 2.0).floor().max(1.0);
        chain.add(format!("drawgrid=x=-20:y=0:w=iw+40:h={step}:t={thick}:c=black@{:.3}", 0.55 * d.scan));
    }
    if d.flash > 0.0 {
        chain.add(format!("format=yuv420p,fade=t=in:st=0:d={:.3}:color=white", 0.15 + 0.6 * d.flash));
    }
    if d.bars > 0.0 {
        let tall = (0.16 * d.bars * f64::from(h) / 2.0).round() * 2.0;
        chain.add(format!(
            "drawbox=x=0:y=0:w=iw:h={tall}:c=black:t=fill,drawbox=x=0:y=ih-{tall}:w=iw:h={tall}:c=black:t=fill"
        ));
    }
}

/// Découpe en niveaux de gris, bords adoucis : format PGM.
pub fn shape_mask(shape: Shape, w: u32, h: u32) -> Vec<u8> {
    let (fw, fh) = (f64::from(w), f64::from(h));
    let radius = if shape == Shape::Circle { fw.min(fh) / 2.0 } else { fw.min(fh) * 0.08 };
    let mut data = format!("P5\n{w} {h}\n255\n").into_bytes();
    for y in 0..h {
        for x in 0..w {
            // Distance au bord d'un rectangle arrondi, négative à l'intérieur.
            let dx = ((f64::from(x) + 0.5 - fw / 2.0).abs() - (fw / 2.0 - radius)).max(0.0);
            let dy = ((f64::from(y) + 0.5 - fh / 2.0).abs() - (fh / 2.0 - radius)).max(0.0);
            data.push(((radius - dx.hypot(dy) + 0.5).clamp(0.0, 1.0) * 255.0) as u8);
        }
    }
    data
}

pub fn overlay_size(layer: &Overlay, (w, h): (u32, u32)) -> (u32, u32) {
    let even = |v: f64| ((v / 2.0).round() as u32 * 2).clamp(4, 7_680);
    (even(layer.span.0 * f64::from(w)), even(layer.span.1 * f64::from(h)))
}

/// Départ depuis le bord, avec un ralenti à l'arrivée. `done` va de 0 à 1, `(x, y)` est le coin du calque.
fn slide(side: Entrance, done: &str, (x, y): (f64, f64), (w, h): (f64, f64)) -> (String, String) {
    let away = format!("pow(1-clip({done},0,1),3)");
    match side {
        Entrance::Left => (format!("({:.3})*{away}", -x - w), "0".into()),
        Entrance::Right => (format!("(W-({x:.3}))*{away}"), "0".into()),
        Entrance::Up => ("0".into(), format!("({:.3})*{away}", -y - h)),
        Entrance::Down => ("0".into(), format!("(H-({y:.3}))*{away}")),
        _ => ("0".into(), "0".into()),
    }
}

/// Taille d'un calque pendant un passage, et la plus grande atteinte. Mêmes formules que `motionOf`.
fn growth(side: Entrance, done: &str) -> Option<(String, f64)> {
    let left = format!("(1-clip({done},0,1))");
    Some(match side {
        Entrance::Pop => (format!("max(0.05,1-2.70158*pow({left},3)+1.70158*pow({left},2))"), 1.1),
        Entrance::Grow => (format!("max(0.05,1-pow({left},3))"), 1.0),
        Entrance::Zoom => (format!("(1+0.5*pow({left},3))"), 1.5),
        _ => return None,
    })
}

/// Durée du fondu qui accompagne une arrivée ou un départ.
fn fading(side: Entrance, motion: f64) -> f64 {
    match side {
        Entrance::Fade => motion,
        Entrance::Pop | Entrance::Grow | Entrance::Zoom => motion / 2.0,
        Entrance::Write | Entrance::Words => motion.min(0.15),
        _ => 0.0,
    }
}

/// Part dessinée et moment, en millisecondes, de chaque image d'un texte ou d'une figure. La dernière reste à l'écran.
pub fn card_steps(layer: &Overlay, fps: u64) -> Vec<(f64, f64)> {
    if let Some(code) = layer.card.as_ref().and_then(|c| c.code.as_ref()) {
        let end = code.end_ms().min(layer.duration_ms);
        return (0..=(end * fps).div_ceil(1_000)).map(|n| (1.0, n as f64 * 1_000.0 / fps as f64)).collect();
    }
    let motion = layer.motion(layer.duration_ms as f64 / 1_000.0);
    let count = (motion * fps as f64).ceil() as u64;
    if count == 0 || !matches!(layer.arrival(), Entrance::Write | Entrance::Words) {
        return vec![(1.0, 0.0)];
    }
    (0..=count).map(|n| ((n as f64 / fps as f64 / motion).min(1.0), 0.0)).collect()
}

/// Entrées d'un calque : le fichier, puis sa découpe s'il en a une.
pub struct Inputs {
    pub file: usize,
    pub mask: Option<usize>,
}

/// Pose un calque sur le film. `span` : première et dernière image.
#[allow(clippy::too_many_arguments)]
pub fn overlay_filters(
    graph: &mut Vec<String>,
    layer: &Overlay,
    n: usize,
    inputs: &Inputs,
    base: &str,
    size: (u32, u32),
    fps: u64,
    span: (u64, u64),
) -> String {
    let (w, h) = overlay_size(layer, size);
    let count = (span.1 - span.0).max(1);
    let seconds = |frames: u64| frames as f64 / fps as f64;
    let (start, length) = (seconds(span.0), seconds(count));
    let mut chain = Chain::new(graph, format!("[{}:v:0]", inputs.file), format!("k{n}"));
    chain.add(format!("fps={fps},setsar=1"));
    let source = if layer.size.0 == 0 || layer.size.1 == 0 { (w, h) } else { layer.size };
    let view = windows(&[], Fit::Cover, source, (w, h))[0].1;
    chain.add("format=yuva420p");
    still(&mut chain, view, Fit::Cover, source, (w, h));
    chain.add(format!("setsar=1,{}", exact(fps, count)));
    match layer.key {
        Key::None => {}
        Key::Green => chain.add("chromakey=0x00D030:0.15:0.06,despill=type=green,format=yuva420p"),
        Key::Blue => chain.add("chromakey=0x1040E0:0.15:0.06,despill=type=blue,format=yuva420p"),
    }
    geometry(&mut chain, &layer.finish.doses, (w, h), fps);

    // Les filtres de couleur perdent la transparence : elle est mise de côté.
    let (picture, alpha) = chain.fork();
    let mut alpha = chain.write(&alpha, "format=yuva420p,alphaextract");
    if let Some(mask) = inputs.mask {
        let mask = chain.write(
            &format!("[{mask}:v:0]"),
            &format!("format=gray,loop=loop={count}:size=1,setpts=N/{fps}/TB,trim=end_frame={count},fps={fps}"),
        );
        alpha = chain.write(&format!("{alpha}{mask}"), "blend=all_mode=multiply:shortest=1");
    }
    // Valeur de chaque point du mouvement. `n` compte les images depuis l'arrivée du calque.
    let track = |of: &dyn Fn(&Move) -> f64, n: &str| {
        let points: Vec<_> = layer.moves.iter().map(|m| (m.at_ms as f64 * fps as f64 / 1_000.0, of(m))).collect();
        eased(&points, n)
    };
    let changes = |of: &dyn Fn(&Move) -> f64| layer.moves.iter().any(|m| (of(m) - of(&layer.moves[0])).abs() > 0.0001);
    let (first, last) = (layer.moves[0], layer.moves[layer.moves.len() - 1]);
    let opacity = |m: &Move| m.opacity / 100.0;
    if changes(&opacity) {
        // `eq` sait changer à chaque image : v * k, écrit comme un contraste.
        let k = track(&opacity, "n");
        alpha = chain.write(&alpha, &format!("eq=contrast='{k}':brightness='0.5*{k}-0.5':eval=frame"));
    } else if opacity(&first) < 1.0 {
        alpha = chain.write(&alpha, &format!("lut=c0=val*{:.3}", opacity(&first)));
    }
    chain.head = picture;
    chain.add("format=yuv420p");
    colors(&mut chain, &layer.finish, &table_name(&format!("calque{n}")), (w, h));
    chain.add("format=yuv420p");
    let picture = chain.cut();
    chain.head = format!("{picture}{alpha}");
    chain.add("alphamerge");
    let motion = layer.motion(length);
    let (arrival, departure) = (layer.arrival(), layer.departure());
    let (into, out) = (fading(arrival, motion), fading(departure, motion));
    if into > 0.0 {
        chain.add(format!("fade=t=in:st=0:d={into:.3}:alpha=1"));
    }
    if out > 0.0 {
        chain.add(format!("fade=t=out:st={:.3}:d={out:.3}:alpha=1", length - out));
    }
    let t = format!("((on-1)/{fps})");
    let mut sizes = Vec::new();
    if motion > 0.0 {
        sizes.extend(growth(arrival, &format!("{t}/{motion:.4}")));
        sizes.extend(growth(departure, &format!("({length:.4}-{t})/{motion:.4}")));
    }
    match layer.idle {
        Idle::Zoom => sizes.push((format!("(1+0.15*{t}/{length:.4})"), 1.15)),
        Idle::Pulse => sizes.push((format!("(1+0.06*pow(sin(PI*{t}/1.2),2))"), 1.06)),
        _ => {}
    }
    if changes(&|m| m.size) {
        sizes.push((track(&|m| m.size, "(on-1)"), 1.0));
    }
    let turns = changes(&|m| m.rotation);
    let turning = if layer.idle == Idle::Swing { 4.0 } else { 0.0 };
    if sizes.is_empty() && turning == 0.0 && !turns {
        if first.rotation != 0.0 {
            let angle = first.rotation.to_radians();
            chain.add(format!("rotate={angle:.5}:ow='rotw({angle:.5})':oh='roth({angle:.5})':c=black@0"));
        }
    } else {
        // `perspective` change la taille et l'angle d'une fraction de pixel, sans trembler.
        let most: f64 = sizes.iter().map(|(_, most)| most).product();
        let (fw, fh) = (f64::from(w) * most, f64::from(h) * most);
        let diagonal = fw.hypot(fh);
        let turned = first.rotation != 0.0 || turns || turning > 0.0;
        // Rien ne se voit au-delà de deux écrans.
        let room = |side: f64, own: u32, screen: u32| {
            let side = if turned { diagonal } else { side } + 8.0;
            ((side.min(f64::from(screen) * 2.0).max(f64::from(own)) / 4.0).ceil() * 4.0) as u32
        };
        let (cw, ch) = (room(fw, w, size.0), room(fh, h, size.1));
        let even = |v: u32| v / 4 * 2;
        let (left, top) = (even(cw - w), even(ch - h));
        chain.add(format!("format=yuva420p,pad={cw}:{ch}:{left}:{top}:color=black@0"));
        let (mx, my) = (f64::from(left) + f64::from(w) / 2.0, f64::from(top) + f64::from(h) / 2.0);
        let scale = if sizes.is_empty() {
            "1".into()
        } else {
            sizes.iter().map(|(s, _)| s.as_str()).collect::<Vec<_>>().join("*")
        };
        let angle = format!(
            "({}+{:.5}*sin(2*PI*{t}/2.4))",
            track(&|m| m.rotation.to_radians(), "(on-1)"),
            f64::to_radians(turning)
        );
        let corner = |dx: f64, dy: f64| {
            let (u, v) = (dx * f64::from(cw) / 2.0, dy * f64::from(ch) / 2.0);
            let read = format!("st(1,{angle});st(0,{scale});");
            (
                format!("{read}{mx:.2}+({u:.2}*cos(ld(1))+{v:.2}*sin(ld(1)))/ld(0)"),
                format!("{read}{my:.2}+({v:.2}*cos(ld(1))-{u:.2}*sin(ld(1)))/ld(0)"),
            )
        };
        let corners = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];
        let points: Vec<_> = corners
            .iter()
            .enumerate()
            .map(|(i, (dx, dy))| {
                let (x, y) = corner(*dx, *dy);
                format!("x{i}='{x}':y{i}='{y}'")
            })
            .collect();
        chain.add(format!("perspective={}:interpolation=cubic:sense=source:eval=frame", points.join(":")));
    }
    chain.add(format!("setpts=PTS-STARTPTS+{start:.6}/TB"));

    let now = format!("((t-{start:.6})*{fps})");
    let (wide, tall) = (f64::from(size.0), f64::from(size.1));
    let x = format!("({}-w/2)", track(&|m| m.x * wide, &now));
    let y = format!("({}-h/2)", track(&|m| m.y * tall, &now));
    let (mut dx, mut dy) = (Vec::new(), Vec::new());
    for (side, done, point) in [
        (arrival, format!("(t-{start:.4})/{motion:.4}"), first),
        (departure, format!("({:.4}-t)/{motion:.4}", start + length), last),
    ] {
        if motion > 0.0 && matches!(side, Entrance::Left | Entrance::Right | Entrance::Up | Entrance::Down) {
            let own = (f64::from(w) * point.size, f64::from(h) * point.size);
            let spot = (point.x * wide - own.0 / 2.0, point.y * tall - own.1 / 2.0);
            let (a, b) = slide(side, &done, spot, own);
            dx.push(a);
            dy.push(b);
        }
    }
    if layer.idle == Idle::Float {
        dy.push(format!("H*0.012*sin(2*PI*(t-{start:.4})/3)"));
    }
    let sum = |at: &str, moves: &[String]| [vec![at.to_owned()], moves.to_vec()].concat().join("+");
    let position = format!("x='{}':y='{}'", sum(&x, &dx), sum(&y, &dy));
    let layer_label = chain.cut();
    let out = format!("[film{n}]");
    let Some(mode) = blend_mode(layer.mode) else {
        chain.graph.push(format!("{base}{layer_label}overlay={position}:eof_action=pass{out}"));
        return out;
    };
    // Le mélange se calcule sur tout l'écran, seulement pendant le calque.
    let whole = chain.write(
        "",
        &format!(
            "color=black@0:s={}x{}:r={fps}:d={length:.6},format=yuva420p,setpts=PTS+{start:.6}/TB",
            size.0, size.1
        ),
    );
    let laid = chain.write(&format!("{whole}{layer_label}"), &format!("overlay={position}:format=auto,format=rgba"));
    chain.head = laid;
    let (color, alpha) = chain.fork();
    let color = chain.write(&color, "format=gbrp");
    let alpha = chain.write(&alpha, "alphaextract");
    chain.head = base.to_owned();
    let (under, seen) = chain.fork();
    let seen = chain.write(&seen, &format!("trim=start_frame={}:end_frame={},format=gbrp", span.0, span.1));
    let mixed = chain.write(&format!("{seen}{color}"), &format!("blend=all_mode={mode}"));
    let mixed = chain.write(&format!("{mixed}{alpha}"), "alphamerge");
    chain.graph.push(format!("{under}{mixed}overlay=0:0:eof_action=pass{out}"));
    out
}

fn blend_mode(mode: Mode) -> Option<&'static str> {
    Some(match mode {
        Mode::Normal => return None,
        Mode::Screen => "screen",
        Mode::Multiply => "multiply",
        Mode::Overlay => "overlay",
        Mode::Softlight => "softlight",
        Mode::Lighten => "lighten",
        Mode::Darken => "darken",
        Mode::Difference => "difference",
    })
}
