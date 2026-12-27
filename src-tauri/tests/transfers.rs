//! Envoi de fichiers entre deux instances réelles, sur de vraies connexions TCP.
mod common;

use std::{fs, path::PathBuf, time::Duration};

use common::{Pc, id_of, link, paired, pc, wait_for};
use serde_json::Value;

fn list(pc: &Pc) -> Vec<Value> {
    serde_json::to_value(pc.transfers.list().unwrap()).unwrap().as_array().unwrap().clone()
}

fn all_in(pc: &Pc, state: &str, count: usize) -> bool {
    let list = list(pc);
    list.len() == count && list.iter().all(|t| t["state"] == state)
}

fn received(pc: &Pc) -> PathBuf {
    pc.dir.path().join("recus")
}

fn hidden(pc: &Pc) -> Vec<PathBuf> {
    let Ok(dir) = fs::read_dir(received(pc)) else { return Vec::new() };
    dir.flatten().map(|e| e.path()).filter(|p| p.file_name().unwrap().to_string_lossy().starts_with('.')).collect()
}

fn noise(size: usize) -> Vec<u8> {
    (0..size as u32 / 4).flat_map(|n| n.wrapping_mul(2_654_435_761).to_le_bytes()).collect()
}

#[test]
fn un_dossier_et_un_fichier_arrivent_a_l_identique() {
    let (a, b) = paired();
    let folder = a.dir.path().join("Cours été");
    fs::create_dir_all(folder.join("vide")).unwrap();
    fs::create_dir_all(folder.join("semaine 1")).unwrap();
    let big = noise(3_000_000);
    fs::write(folder.join("semaine 1/vidéo.mp4"), &big).unwrap();
    fs::write(folder.join("zéro.txt"), "").unwrap();
    let file = a.dir.path().join("facture.pdf");
    fs::write(&file, "facture").unwrap();

    a.transfers.send(&id_of(&b), &[folder, file.clone()]).unwrap();
    wait_for("arrivée", || all_in(&a, "done", 1) && all_in(&b, "done", 1));
    let inbox = received(&b);
    assert_eq!(fs::read(inbox.join("Cours été/semaine 1/vidéo.mp4")).unwrap(), big);
    assert_eq!(fs::read(inbox.join("Cours été/zéro.txt")).unwrap(), b"");
    assert!(inbox.join("Cours été/vide").is_dir());
    assert_eq!(fs::read(inbox.join("facture.pdf")).unwrap(), b"facture");
    let dates = [&file, &inbox.join("facture.pdf")].map(|p| fs::metadata(p).unwrap().modified().unwrap());
    let gap = dates[0].duration_since(dates[1]).unwrap_or_else(|e| e.duration());
    assert!(gap < Duration::from_millis(2), "la date du fichier est gardée");
    assert!(hidden(&b).is_empty());

    // Le même nom n'écrase rien.
    fs::write(&file, "autre").unwrap();
    a.transfers.send(&id_of(&b), &[file]).unwrap();
    wait_for("second envoi", || all_in(&b, "done", 2));
    assert_eq!(fs::read(inbox.join("facture.pdf")).unwrap(), b"facture");
    assert_eq!(fs::read(inbox.join("facture (2).pdf")).unwrap(), b"autre");
}

/// B ne connaît aucune adresse de A : c'est A qui vient chercher.
#[test]
fn l_envoi_marche_meme_si_un_seul_pc_est_joignable() {
    let (a, b) = paired();
    let file = b.dir.path().join("depuis-windows.zip");
    fs::write(&file, noise(500_000)).unwrap();
    b.transfers.send(&id_of(&a), &[file.clone()]).unwrap();
    wait_for("arrivée", || all_in(&a, "done", 1) && all_in(&b, "done", 1));
    assert_eq!(fs::read(received(&a).join("depuis-windows.zip")).unwrap(), fs::read(file).unwrap());
}

#[test]
fn une_reception_interrompue_reprend_au_meme_octet() {
    use regie_lib::{
        application::transfers::Admission,
        domain::{
            peer::Device,
            transfer::{Entry, Offer, Reply},
        },
    };
    let b = common::pc("Windows");
    let peer_a = Device { id: "pc-linux".into(), name: "Linux".into() };
    let entry = Entry { path: "gros.bin".into(), size: 4_000_000, modified_ms: 1_000, folder: false };
    let offer = Offer { id: "0199a1b2-0000-7000-8000-000000000001".into(), entries: vec![entry], forced: false };
    let Admission::Accepted(first) = b.transfers.accept(&peer_a, offer.clone()).unwrap() else { panic!() };
    fs::write(&first.steps[0].path, noise(1_000_000)).unwrap();
    assert!(matches!(b.transfers.accept(&peer_a, offer.clone()).unwrap(), Admission::Answer(Reply::Busy)));
    drop(first);
    let Admission::Accepted(second) = b.transfers.accept(&peer_a, offer.clone()).unwrap() else { panic!() };
    assert_eq!(second.steps[0].offset, 1_000_000);
    drop(second);

    // Un fichier modifié entre-temps repart de zéro.
    let mut changed = offer;
    changed.entries[0].modified_ms += 1;
    let Admission::Accepted(third) = b.transfers.accept(&peer_a, changed).unwrap() else { panic!() };
    assert_eq!(third.steps[0].offset, 0);
}

#[test]
fn une_annulation_arrete_les_deux_pc_puis_l_envoi_peut_etre_relance() {
    let (a, b) = paired();
    let file = a.dir.path().join("film.mkv");
    // Fichier creux : 3 Go annoncés, presque rien sur le disque de l'expéditeur.
    fs::File::create(&file).unwrap().set_len(3_000_000_000).unwrap();
    a.transfers.send(&id_of(&b), &[file.clone()]).unwrap();
    wait_for("début", || list(&b).first().is_some_and(|t| t["active"] == true && t["done"].as_u64() > Some(0)));
    let id = list(&b)[0]["id"].as_str().unwrap().to_owned();
    b.transfers.cancel(&id).unwrap();
    wait_for("refus transmis", || all_in(&a, "failed", 1));
    assert_eq!(list(&b)[0]["state"], "cancelled");
    wait_for("nettoyage", || hidden(&b).is_empty());

    fs::write(&file, "court").unwrap();
    a.transfers.retry(&id).unwrap();
    wait_for("relance", || all_in(&a, "done", 1) && all_in(&b, "done", 1));
    assert_eq!(fs::read(received(&b).join("film.mkv")).unwrap(), b"court");
    b.transfers.clear_finished().unwrap();
    assert!(list(&b).is_empty() && received(&b).join("film.mkv").exists());
}

#[test]
fn un_fichier_disparu_est_signale() {
    let (a, b) = paired();
    assert!(a.transfers.send(&id_of(&b), &[a.dir.path().join("absent.txt")]).is_err());
    assert!(a.transfers.send("inconnu", &[a.dir.path().to_owned()]).is_err());
    assert!(list(&a).is_empty());
}

#[test]
fn chaque_envoi_va_au_pc_choisi_meme_sans_partage() {
    let (a, b, c) = (pc("Bureau"), pc("Portable"), pc("Ami"));
    link(&a, &b, true);
    link(&a, &c, false);
    let [for_b, for_c] = ["pour-b.txt", "pour-c.txt"].map(|n| a.dir.path().join(n));
    fs::write(&for_b, "b").unwrap();
    fs::write(&for_c, "c").unwrap();
    a.transfers.send(&id_of(&b), &[for_b]).unwrap();
    a.transfers.send(&id_of(&c), &[for_c]).unwrap();
    wait_for("deux arrivées", || all_in(&a, "done", 2));
    assert!(received(&b).join("pour-b.txt").exists() && !received(&b).join("pour-c.txt").exists());
    assert!(received(&c).join("pour-c.txt").exists() && !received(&c).join("pour-b.txt").exists());
}

#[test]
fn le_dossier_de_reception_se_change() {
    let (a, b) = paired();
    let elsewhere = b.dir.path().join("Ailleurs");
    let mut settings = b.preferences.get();
    settings.received_dir = Some(elsewhere.clone());
    b.transfers.leave_inbox().unwrap();
    b.preferences.save(settings.clone()).unwrap();
    let file = a.dir.path().join("note.txt");
    fs::write(&file, "note").unwrap();
    a.transfers.send(&id_of(&b), &[file]).unwrap();
    wait_for("arrivée", || all_in(&b, "done", 1));
    assert_eq!(fs::read(elsewhere.join("note.txt")).unwrap(), b"note");

    settings.received_dir = Some("relatif".into());
    assert!(b.preferences.save(settings).is_err());
    assert_eq!(b.preferences.received_dir(), elsewhere, "un réglage refusé ne change rien");
}
