//! Dessine les textes et les figures en images PNG transparentes.
use std::sync::OnceLock;

use fontdb::Database;
use resvg::{
    tiny_skia::{Pixmap, Transform},
    usvg::{FontdbResolver, Options, Resolvers, Tree},
};

use crate::domain::{
    card::{Card, Figure, Font, color},
    error::{Error, Result},
    picture::Entrance,
};

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../polices/SchibstedGrotesk-Bold.ttf"),
    include_bytes!("../../polices/Lora-Bold.ttf"),
    include_bytes!("../../polices/Caveat-Bold.ttf"),
    include_bytes!("../../polices/FiraCode-SemiBold.ttf"),
];

fn family(font: Font) -> &'static str {
    match font {
        Font::Sans => "Schibsted Grotesk",
        Font::Serif => "Lora",
        Font::Hand => "Caveat",
        Font::Code => "Fira Code",
    }
}

fn fonts() -> &'static FontdbResolver {
    static LOADED: OnceLock<FontdbResolver> = OnceLock::new();
    LOADED.get_or_init(|| {
        FontdbResolver::new(|| {
            let mut all = Database::new();
            FONTS.iter().for_each(|data| all.load_font_data(data.to_vec()));
            let own = all.len();
            // Pour les signes absents de nos polices : arabe, chinois, symboles.
            all.load_system_fonts();
            // Une autre graisse de la même police, installée sur ce PC, prendrait la place de la nôtre.
            let ours =
                |name: &str| [Font::Sans, Font::Serif, Font::Hand, Font::Code].iter().any(|f| family(*f) == name);
            let twins: Vec<_> =
                all.faces().skip(own).filter(|f| f.families.iter().any(|(name, _)| ours(name))).map(|f| f.id).collect();
            twins.into_iter().for_each(|id| all.remove_face(id));
            all
        })
    })
}

pub fn svg(card: &Card, (w, h): (u32, u32), unit: f64, entrance: Entrance, step: (f64, f64)) -> String {
    let font = if card.figure == Figure::Code { Font::Code } else { card.font };
    card.svg((w.into(), h.into()), unit, family(font), entrance, step)
}

pub fn png(svg: &str, (w, h): (u32, u32), hex: &str) -> Result<Vec<u8>> {
    let failed = |e: String| Error::Invalid(format!("dessin d’un calque : {e}"));
    let resolvers = Resolvers { font: fonts(), ..Resolvers::default() };
    let tree = Tree::from_str(svg, &Options::default(), &resolvers).map_err(|e| failed(e.to_string()))?;
    let mut map = Pixmap::new(w, h).ok_or_else(|| failed("taille impossible".into()))?;
    resvg::render(&tree, Transform::identity(), &mut map.as_mut());
    // Le vide prend la couleur du dessin : sans cela, les bords seraient gris après conversion en vidéo.
    let hex = color(hex, "#FFFFFF");
    let part = |at: usize| u8::from_str_radix(&hex[at..at + 2], 16).unwrap_or(255);
    let around = [part(1), part(3), part(5), 0];
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    for pixel in map.pixels() {
        let c = pixel.demultiply();
        data.extend(if c.alpha() == 0 { around } else { [c.red(), c.green(), c.blue(), c.alpha()] });
    }
    encode(&data, w, h).map_err(|e| failed(e.to_string()))
}

fn encode(data: &[u8], w: u32, h: u32) -> std::result::Result<Vec<u8>, png::EncodingError> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, w, h);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Fast);
    encoder.write_header()?.write_image_data(data)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::card::{Backing, Figure};

    #[test]
    fn chaque_police_dessine_ses_lettres() {
        for (data, font) in FONTS.iter().zip([Font::Sans, Font::Serif, Font::Hand, Font::Code]) {
            let mut alone = Database::new();
            alone.load_font_data(data.to_vec());
            assert_eq!(alone.faces().next().unwrap().families[0].0, family(font));
        }
        let card = Card { text: "Régie".into(), size: 0.2, ..Card::default() };
        let size =
            |shown| png(&svg(&card, (600, 240), 1000.0, Entrance::Write, (shown, 0.0)), (600, 240), "").unwrap().len();
        assert!(size(1.0) > size(0.5) && size(0.5) > size(0.0));
    }

    #[test]
    fn le_vide_garde_la_couleur_du_dessin() {
        let card = Card { figure: Figure::Block, color: "#FF0000".into(), backing: Backing::None, ..Card::default() };
        let file = png(&svg(&card, (40, 20), 1000.0, Entrance::Write, (0.5, 0.0)), (40, 20), &card.color).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(file)).read_info().unwrap();
        let mut data = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut data).unwrap();
        assert_eq!((&data[..4], &data[39 * 4..40 * 4]), (&[255, 0, 0, 255][..], &[255, 0, 0, 0][..]));
    }
}
