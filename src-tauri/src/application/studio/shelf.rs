//! Bibliothèque commune à toutes les vidéos, et sonothèque intégrée.
use std::{
    fs,
    path::{Path, PathBuf},
};

use serde_json::{Value, json};

use super::{Notice, Studio, failed, lock, patch};
use crate::{
    application::wav::WavWriter,
    domain::{
        entity::{Asset, Category, Kind, Origin},
        error::{Error, Result},
        media::category_of,
        music::SAMPLE_RATE,
        sfx,
    },
};

impl Studio {
    /// Fichier d'un bruitage, fabriqué à la première écoute.
    pub fn effect_file(&self, id: &str) -> Result<PathBuf> {
        // Le nom vient de la page : seul un bruitage connu devient un chemin.
        let effect = sfx::catalog().iter().find(|e| e.id == id).ok_or(Error::NotFound)?;
        let target = self.vault.temporary(&format!("bruit-{}.wav", effect.id));
        let _guard = lock(&self.treating);
        if !target.exists() {
            let draft = self.vault.temporary(&format!("bruit-{}.partiel", effect.id));
            let sound = sfx::make(effect.id).ok_or(Error::NotFound)?;
            let mut wav = WavWriter::create(&draft, 2, SAMPLE_RATE)?;
            wav.write(sound.into_iter().flatten().map(|x| (x * f32::from(i16::MAX)) as i16))?;
            wav.finish()?;
            fs::rename(&draft, &target).map_err(failed)?;
        }
        Ok(target)
    }

    pub fn use_effect(&self, content_id: Option<&str>, id: &str) -> Result<Value> {
        let effect = sfx::catalog().iter().find(|e| e.id == id).ok_or(Error::NotFound)?;
        self.add_found(content_id, &self.effect_file(id)?, &format!("{}.wav", effect.name), "", &words(effect.words))
    }

    /// Ajoute un fichier à la bibliothèque commune.
    pub fn import_shared(&self, path: &Path, name: &str) -> Result<Value> {
        if category_of(name) == Category::File {
            return Err(Error::Invalid("la bibliothèque garde des sons, des images et des vidéos".into()));
        }
        self.import(None, path, name)
    }

    /// Range un fichier trouvé sous un nom libre : deux sons différents peuvent porter le même.
    pub(crate) fn add_found(
        &self,
        content_id: Option<&str>,
        path: &Path,
        name: &str,
        credit: &str,
        tags: &[String],
    ) -> Result<Value> {
        let hash = self.vault.store(path)?.hash;
        if let Some(known) = self.same_file(content_id, &hash)? {
            return Ok(known);
        }
        let made = self.bring(content_id, path, &self.unused_title(content_id, name)?, false)?;
        let id = made["id"].as_str().unwrap_or_default().to_owned();
        let saved = self.workspace.save(Kind::Asset, Some(id), patch(json!({"credit": credit, "tags": tags})))?;
        (self.notify)(Notice::Records);
        Ok(saved)
    }

    /// Copie un fichier dans une vidéo, ou dans la bibliothèque sans `content_id`.
    /// Les deux vivent ensuite chacun leur vie : en supprimer un ne touche pas l'autre.
    pub fn copy_asset(&self, asset_id: &str, content_id: Option<&str>) -> Result<Value> {
        let _guard = lock(&self.importing);
        let value = self.find_value(Kind::Asset, asset_id)?;
        let asset: Asset = serde_json::from_value(value.clone()).map_err(failed)?;
        if asset.category == Category::File {
            return Err(Error::Invalid("Ce type de fichier ne va pas dans la bibliothèque".into()));
        }
        if let Some(known) = self.same_file(content_id, &asset.hash)? {
            return Ok(known);
        }
        let mut copy = patch(value);
        for own in ["id", "createdAt"] {
            copy.remove(own);
        }
        copy.extend(patch(json!({
            "title": self.unused_title(content_id, &asset.title)?, "contentId": content_id,
            "folder": "", "version": 1, "origin": Origin::Import, "updatedAt": chrono::Utc::now(),
        })));
        let saved = self.workspace.save(Kind::Asset, None, copy)?;
        (self.notify)(Notice::Records);
        Ok(saved)
    }

    fn same_file(&self, content_id: Option<&str>, hash: &str) -> Result<Option<Value>> {
        let same = |v: &Value| {
            v["hash"] == hash
                && v["contentId"].as_str() == content_id
                && v["blend"].is_null()
                && v["origin"] == "import"
        };
        Ok(self.workspace.list(Kind::Asset)?.into_iter().find(same))
    }

    /// « Pop.wav », puis « Pop 2.wav ».
    fn unused_title(&self, content_id: Option<&str>, name: &str) -> Result<String> {
        let assets = self.all::<Asset>(Kind::Asset)?;
        let used = |name: &str| assets.iter().any(|(_, a)| a.content_id.as_deref() == content_id && a.title == name);
        let (stem, extension) = name.rsplit_once('.').unwrap_or((name, ""));
        (1..)
            .map(|n| if n == 1 { name.to_owned() } else { format!("{stem} {n}.{extension}") })
            .find(|n| !used(n))
            .ok_or(Error::NotFound)
    }
}

fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_owned).collect()
}
