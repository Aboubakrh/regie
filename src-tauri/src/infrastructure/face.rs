//! Cherche un visage dans une image en gris. Le modèle SeetaFace est compris dans l'application.
use rustface::{Detector, ImageData, create_detector_with_model, read_model};

const MODEL: &[u8] = include_bytes!("../../visages/seeta_fd_frontal_v1.0.bin");

pub struct Faces {
    detector: Box<dyn Detector>,
    last: Option<(f64, f64)>,
}

impl Faces {
    pub fn new() -> std::io::Result<Self> {
        let mut detector = create_detector_with_model(read_model(MODEL)?);
        detector.set_min_face_size(24);
        detector.set_score_thresh(1.8);
        detector.set_pyramid_scale_factor(0.8);
        detector.set_slide_window_step(4, 4);
        Ok(Self { detector, last: None })
    }

    /// Milieu du visage, en fractions de l'image. À plusieurs, on reste sur la même personne.
    pub fn find(&mut self, gray: &[u8], (w, h): (u32, u32)) -> Option<(f64, f64)> {
        let found = self.detector.detect(&ImageData::new(gray, w, h));
        let worth = |x: f64, y: f64, side: f64| {
            let far = self.last.map_or(0.0, |(a, b)| ((a - x).powi(2) + (b - y).powi(2)).sqrt());
            side - far
        };
        let best = found
            .iter()
            .map(|face| {
                let b = face.bbox();
                let x = (f64::from(b.x()) + f64::from(b.width()) / 2.0) / f64::from(w);
                let y = (f64::from(b.y()) + f64::from(b.height()) / 2.0) / f64::from(h);
                (worth(x, y, f64::from(b.width()) / f64::from(w)), (x.clamp(0.0, 1.0), y.clamp(0.0, 1.0)))
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))?;
        self.last = Some(best.1);
        self.last
    }
}
