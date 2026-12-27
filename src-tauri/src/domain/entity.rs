//! Forme et règles de validation de chaque type d'élément.
use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};

use super::{
    error::{Error, Result},
    transcript::Caption,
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
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        [Kind::Content, Kind::Task, Kind::Routine, Kind::Resource, Kind::Scene, Kind::Asset, Kind::Cue]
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
    pub scheduled_for: Option<NaiveDate>,
    pub published_at: Option<DateTime<Utc>>,
    /// Contenu d'origine quand celui-ci est une déclinaison.
    pub parent_id: Option<String>,
    pub created_at: Option<DateTime<Utc>>,
}

fn full_size() -> u32 {
    100
}

/// Réglage d'une piste son entière.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Lane {
    pub track: Track,
    pub index: u32,
    pub volume: f64,
    pub muted: bool,
}

impl Default for Lane {
    fn default() -> Self {
        Self { track: Track::Voice, index: 0, volume: 1.0, muted: false }
    }
}

impl Content {
    /// Volume de la piste où se trouve ce son : 0 si elle est coupée.
    pub fn lane_volume(&self, track: Track, index: u32) -> f64 {
        let lane = self.lanes.iter().find(|l| l.track == track && l.index == index);
        lane.map_or(1.0, |l| if l.muted { 0.0 } else { l.volume.clamp(0.0, 2.0) })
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
    /// Présent pour un modèle de transition importé.
    pub blend: Option<Blend>,
    pub updated_at: Option<DateTime<Utc>>,
    pub created_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Track {
    #[default]
    Voice,
    Music,
    Sfx,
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
