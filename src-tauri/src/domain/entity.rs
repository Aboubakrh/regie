//! Forme et règles de validation de chaque type d'élément.
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use super::{
    card::Card,
    console::{Band, Bus, flat},
    error::{Error, Result},
    grade::Grade,
    picture::{Area, Effect, Entrance, Framing, Idle, Key, Mode, Move, Shape},
    template::Template,
    transcript::{Caption, Word},
    transition::{Blend, Transition},
    voice::Treatment,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Content,
    Task,
    Routine,
    Resource,
    /// Plan d'une vidéo, dans l'ordre du montage.
    Scene,
    /// Fichier utilisé en production.
    Asset,
    /// Son posé sur la ligne de temps.
    Cue,
    /// Image ou vidéo posée par-dessus les plans.
    Layer,
    /// Habillage de vidéo à reprendre.
    Template,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Content => "content",
            Kind::Task => "task",
            Kind::Routine => "routine",
            Kind::Resource => "resource",
            Kind::Scene => "scene",
            Kind::Asset => "asset",
            Kind::Cue => "cue",
            Kind::Layer => "layer",
            Kind::Template => "template",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [
            Kind::Content,
            Kind::Task,
            Kind::Routine,
            Kind::Resource,
            Kind::Scene,
            Kind::Asset,
            Kind::Cue,
            Kind::Layer,
            Kind::Template,
        ]
        .into_iter()
        .find(|k| k.as_str() == s)
    }

    /// Complète les champs manquants et refuse les valeurs hors du modèle.
    pub fn normalize(self, values: Map<String, Value>) -> Result<Map<String, Value>> {
        match self {
            Kind::Content => through::<Content>(values),
            Kind::Task => through::<Task>(values),
            Kind::Routine => through::<Routine>(values),
            Kind::Resource => through::<Resource>(values),
            Kind::Scene => through::<Scene>(values),
            Kind::Asset => through::<Asset>(values),
            Kind::Cue => through::<Cue>(values),
            Kind::Layer => through::<Layer>(values),
            Kind::Template => through::<Template>(values),
        }
    }
}

fn through<T: DeserializeOwned + Serialize>(values: Map<String, Value>) -> Result<Map<String, Value>> {
    let invalid = |e: serde_json::Error| Error::Invalid(format!("Donnée invalide : {e}"));
    let typed: T = serde_json::from_value(Value::Object(values)).map_err(invalid)?;
    match serde_json::to_value(typed).map_err(invalid)? {
        Value::Object(map) => Ok(map),
        _ => unreachable!("une structure se sérialise toujours en objet"),
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Idea,
    Script,
    Production,
    Ready,
    Published,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Platform {
    #[default]
    Tiktok,
    Instagram,
    Linkedin,
    X,
    Youtube,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Format {
    #[default]
    Video,
    Carousel,
    Post,
    Thread,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Style {
    #[default]
    Editorial,
    Maximalist,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Content {
    pub title: String,
    pub hook: String,
    pub script: String,
    pub caption: String,
    pub hashtags: String,
    pub notes: String,
    pub status: Status,
    pub platform: Platform,
    pub format: Format,
    pub style: Style,
    pub aspect: Aspect,
    pub caption_style: CaptionStyle,
    pub caption_place: CaptionPlace,
    pub caption_effect: CaptionEffect,
    /// Taille du texte, en pour cent.
    #[serde(default = "full_size")]
    pub caption_size: u32,
    /// Couleurs « #RRGGBB ». Vide : celle du style.
    pub caption_color: String,
    pub caption_accent: String,
    /// Fondu au noir à la fin de la vidéo.
    pub ending_ms: u64,
    /// Pistes son ajoutées ou réglées. Les autres gardent leur volume normal.
    pub lanes: Vec<Lane>,
    pub markers: Vec<Marker>,
    #[serde(default = "full_volume")]
    pub master_volume: f64,
    /// Volume perçu visé à l'export, en LUFS.
    pub loudness: Option<f64>,
    pub scheduled_for: Option<NaiveDate>,
    pub published_at: Option<DateTime<Utc>>,
    /// Nom du dossier où il est rangé. Vide : aucun.
    pub folder: String,
    /// Contenu d'origine quand celui-ci est une déclinaison.
    pub parent_id: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

fn full_size() -> u32 {
    100
}

fn full_volume() -> f64 {
    1.0
}

/// Moment ou passage du montage à retrouver.
#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Marker {
    pub id: String,
    pub title: String,
    pub start_ms: u64,
    /// 0 : un simple point.
    pub duration_ms: u64,
    /// Plan, son ou calque qu'il suit. `start_ms` compte alors dans son fichier. Vide : le montage.
    pub on: String,
}

/// Réglage d'une piste son entière.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lane {
    pub track: Track,
    pub index: u32,
    pub volume: f64,
    pub muted: bool,
    /// De -100, tout à gauche, à 100.
    pub pan: i32,
    pub eq: [Band; 4],
    /// Coupe les graves sous cette fréquence. 0 : rien.
    pub low_cut: u32,
    /// De 0 à 100.
    pub compression: u32,
}

impl Default for Lane {
    fn default() -> Self {
        Self {
            track: Track::Voice,
            index: 0,
            volume: 1.0,
            muted: false,
            pan: 0,
            eq: flat(),
            low_cut: 0,
            compression: 0,
        }
    }
}

impl Content {
    /// Volume de la piste où se trouve ce son : 0 si elle est coupée.
    pub fn lane_volume(&self, track: Track, index: u32) -> f64 {
        self.bus(track, index).volume
    }

    pub fn bus(&self, track: Track, index: u32) -> Bus {
        let lane = self.lanes.iter().find(|l| l.track == track && l.index == index).cloned().unwrap_or_default();
        let within = |v: f64, low: f64, high: f64| if v.is_finite() { v.clamp(low, high) } else { low };
        Bus {
            volume: if lane.muted { 0.0 } else { within(lane.volume, 0.0, 2.0) },
            pan: f64::from(lane.pan.clamp(-100, 100)) / 100.0,
            bands: lane.eq.map(|b| Band { freq: within(b.freq, 20.0, 18_000.0), gain: within(b.gain, -18.0, 18.0) }),
            low_cut: f64::from(lane.low_cut.min(1_000)),
            compression: f64::from(lane.compression.min(100)) / 100.0,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Task {
    pub title: String,
    pub notes: String,
    pub area: String,
    pub due: Option<NaiveDate>,
    pub done: bool,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RoutineTarget {
    #[default]
    Content,
    Task,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Routine {
    pub title: String,
    pub target: RoutineTarget,
    /// 1 = lundi, 7 = dimanche.
    pub weekday: u32,
    pub count: u32,
    pub active: bool,
    pub created_at: Option<DateTime<Utc>>,
}

impl Default for Routine {
    fn default() -> Self {
        Self {
            title: String::new(),
            target: RoutineTarget::Content,
            weekday: 1,
            count: 1,
            active: true,
            created_at: None,
        }
    }
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResourceType {
    #[default]
    Links,
    Guide,
    Mediakit,
    Offer,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ResourceState {
    #[default]
    Todo,
    Draft,
    Live,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Resource {
    pub title: String,
    #[serde(rename = "type")]
    pub kind: ResourceType,
    pub state: ResourceState,
    pub url: String,
    pub price: String,
    pub notes: String,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Aspect {
    #[default]
    Portrait,
    Square,
    Landscape,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SceneState {
    #[default]
    Todo,
    Doing,
    Done,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptionStyle {
    #[default]
    None,
    /// Texte foncé sur une plaque claire.
    Plate,
    /// Texte blanc cerné de noir.
    Outline,
    /// Texte clair sur une plaque foncée.
    Dark,
    /// Texte blanc avec une ombre légère.
    Soft,
}

/// Animation des sous-titres.
#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptionEffect {
    #[default]
    None,
    Fade,
    /// Grandit en arrivant.
    Pop,
    /// Monte en arrivant.
    Rise,
    /// Les mots s'ajoutent un par un.
    Words,
    /// Le mot dit change de couleur.
    Highlight,
    /// Un seul mot à la fois.
    Solo,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum CaptionPlace {
    #[default]
    Bottom,
    Middle,
    Top,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Fit {
    #[default]
    Cover,
    Contain,
    /// Image entière, sur sa propre copie floue.
    Blur,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Scene {
    pub title: String,
    pub content_id: String,
    /// Ordre dans le montage. Décimal : un plan se glisse entre deux autres
    /// sans renuméroter le reste.
    pub position: f64,
    /// Ce qui est dit pendant le plan.
    pub narration: String,
    /// Ce qu'on voit à l'écran.
    pub direction: String,
    pub state: SceneState,
    pub asset_id: Option<String>,
    pub in_ms: u64,
    pub duration_ms: u64,
    pub fit: Fit,
    /// Volume du son d'origine du plan, de 0 à 2.
    pub volume: f64,
    /// Passage depuis le plan précédent.
    pub transition: Transition,
    pub transition_ms: u64,
    /// Modèle importé, quand la transition en est un.
    pub transition_asset: Option<String>,
    /// 2 : deux fois plus vite.
    pub speed: f64,
    /// Points de cadrage dans le temps du plan. Vide : centré.
    pub framing: Vec<Framing>,
    /// Fond uni d'un plan sans fichier, « #RRGGBB ». Vide : aucun.
    pub backdrop: String,
    pub area: Area,
    pub grade: Grade,
    pub effects: Vec<Effect>,
    pub created_at: Option<DateTime<Utc>>,
}

impl Default for Scene {
    fn default() -> Self {
        Self {
            title: String::new(),
            content_id: String::new(),
            position: 0.0,
            narration: String::new(),
            direction: String::new(),
            state: SceneState::Todo,
            asset_id: None,
            in_ms: 0,
            duration_ms: 4_000,
            fit: Fit::Cover,
            volume: 0.0,
            transition: Transition::None,
            transition_ms: 500,
            transition_asset: None,
            speed: 1.0,
            framing: Vec::new(),
            backdrop: String::new(),
            area: Area::default(),
            grade: Grade::default(),
            effects: Vec::new(),
            created_at: None,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Category {
    Video,
    Image,
    Audio,
    #[default]
    File,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Origin {
    #[default]
    Import,
    /// Vidéo assemblée par Régie.
    Render,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Asset {
    /// Nom du fichier. Réimporter le même nom remplace la version précédente.
    pub title: String,
    /// `None` : bibliothèque commune à toutes les vidéos.
    pub content_id: Option<String>,
    /// Dossier de la liste des fichiers. Vide : aucun.
    pub folder: String,
    /// Mots pour le retrouver dans la bibliothèque.
    pub tags: Vec<String>,
    /// Auteur et licence à citer. Vide : rien à citer.
    pub credit: String,
    pub category: Category,
    pub origin: Origin,
    pub hash: String,
    pub size: u64,
    pub duration_ms: u64,
    pub width: u32,
    pub height: u32,
    pub has_audio: bool,
    pub version: u32,
    /// Ce qui est dit dans ce fichier, ligne par ligne.
    pub captions: Vec<Caption>,
    /// Chaque mot entendu, hésitations comprises, pour monter en lisant.
    pub words: Vec<Word>,
    /// Présent pour un modèle de transition importé.
    pub blend: Option<Blend>,
    pub updated_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
}

impl Asset {
    /// Image qui bouge : un GIF.
    pub fn is_animated(&self) -> bool {
        self.category == Category::Image && self.title.to_lowercase().ends_with(".gif")
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Track {
    #[default]
    Voice,
    Music,
    Sfx,
    /// Son d'origine des plans et des calques. N'existe que dans la table de mixage.
    Film,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Cue {
    pub title: String,
    pub content_id: String,
    pub asset_id: String,
    pub track: Track,
    /// Rang parmi les pistes du même genre.
    pub lane: u32,
    pub start_ms: u64,
    pub in_ms: u64,
    pub duration_ms: u64,
    pub volume: f64,
    pub fade_in_ms: u64,
    pub fade_out_ms: u64,
    /// Part du volume retirée quand la voix parle, de 0 à 1.
    pub duck: f64,
    /// Recommence jusqu'à remplir la durée.
    pub repeat: bool,
    /// Ne concerne que la piste voix.
    pub treatment: Treatment,
    pub created_at: Option<DateTime<Utc>>,
}

impl Default for Cue {
    fn default() -> Self {
        Self {
            title: String::new(),
            content_id: String::new(),
            asset_id: String::new(),
            track: Track::Voice,
            lane: 0,
            start_ms: 0,
            in_ms: 0,
            duration_ms: 0,
            volume: 1.0,
            fade_in_ms: 0,
            fade_out_ms: 0,
            duck: 0.0,
            repeat: false,
            treatment: Treatment::default(),
            created_at: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Layer {
    pub title: String,
    pub content_id: String,
    /// Vide pour un texte ou un dessin.
    pub asset_id: String,
    pub card: Option<Card>,
    /// Le plus grand est au-dessus.
    pub lane: u32,
    pub start_ms: u64,
    pub in_ms: u64,
    pub duration_ms: u64,
    /// Centre, puis taille, en fractions de l'écran.
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    /// En degrés.
    pub rotation: f64,
    /// De 0 à 100.
    pub opacity: u32,
    pub mode: Mode,
    pub shape: Shape,
    pub key: Key,
    pub entrance: Entrance,
    pub exit: Entrance,
    pub idle: Idle,
    /// Vide : le calque reste à sa place.
    pub moves: Vec<Move>,
    /// Durée de l'arrivée et du départ.
    pub motion_ms: u64,
    pub volume: f64,
    /// Recommence jusqu'à remplir la durée.
    pub repeat: bool,
    pub grade: Grade,
    pub effects: Vec<Effect>,
    pub created_at: Option<DateTime<Utc>>,
}

impl Default for Layer {
    fn default() -> Self {
        Self {
            title: String::new(),
            content_id: String::new(),
            asset_id: String::new(),
            card: None,
            lane: 0,
            start_ms: 0,
            in_ms: 0,
            duration_ms: 4_000,
            x: 0.5,
            y: 0.5,
            w: 0.5,
            h: 0.5,
            rotation: 0.0,
            opacity: 100,
            mode: Mode::Normal,
            shape: Shape::Rect,
            key: Key::None,
            entrance: Entrance::Fade,
            exit: Entrance::Fade,
            idle: Idle::None,
            moves: Vec::new(),
            motion_ms: 300,
            volume: 0.0,
            repeat: false,
            grade: Grade::default(),
            effects: Vec::new(),
            created_at: None,
        }
    }
}
