//! Un téléphone relié au PC, joué par un petit client HTTP.
mod common;
use std::{
    fs,
    io::{Read, Write},
    net::TcpStream,
    path::Path,
    sync::Arc,
    time::Duration,
};

use chrono::Utc;
use common::{Pc, make, pc, wait_for};
use regie_lib::{
    application::{
        news::{self, News},
        phones::{Phones, STREAM, digest, sign},
        remote::Remote,
        speech::Speech,
    },
    domain::entity::Kind,
    infrastructure::{model::WhisperModel, phone_server::PhoneServer, whisper::Whisper},
};
use serde_json::{Value, json};
use uuid::Uuid;

struct Phone {
    port: u16,
    id: String,
    key: String,
}

struct Reply {
    code: u16,
    head: String,
    body: Vec<u8>,
}

impl Reply {
    fn json(&self) -> Value {
        assert_eq!(self.code, 200, "{}", self.text());
        serde_json::from_slice(&self.body).unwrap()
    }
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }
}

fn send(port: u16, method: &str, target: &str, headers: &[(&str, &str)], body: &[u8]) -> Reply {
    let mut link = TcpStream::connect(("127.0.0.1", port)).unwrap();
    link.set_read_timeout(Some(Duration::from_secs(40))).unwrap();
    let extra: String = headers.iter().map(|(n, v)| format!("{n}: {v}\r\n")).collect();
    let head = format!(
        "{method} {target} HTTP/1.1\r\nHost: pc\r\nConnection: close\r\nContent-Length: {}\r\n{extra}\r\n",
        body.len()
    );
    link.write_all(head.as_bytes()).unwrap();
    // Le PC peut refuser avant d'avoir tout lu.
    let _ = link.write_all(body);
    let mut all = Vec::new();
    let _ = link.read_to_end(&mut all);
    let cut = all.windows(4).position(|w| w == b"\r\n\r\n").expect("une réponse");
    let head = String::from_utf8_lossy(&all[..cut]).into_owned();
    Reply { code: head[9..12].parse().unwrap(), head, body: all[cut + 4..].to_vec() }
}

impl Phone {
    fn pair(port: u16, secret: &str, name: &str) -> Self {
        let body = json!({"name": name, "proof": sign(secret, &format!("lier\n{name}"))}).to_string();
        let id = send(port, "POST", "/lier", &[], body.as_bytes()).json().as_str().unwrap().to_owned();
        Self { port, key: sign(secret, &format!("cle\n{id}")), id }
    }

    fn signed(&self, method: &str, target: &str, digest: &str) -> [(&'static str, String); 4] {
        let (moment, nonce) = (Utc::now().timestamp_millis().to_string(), Uuid::now_v7().to_string());
        let signature = sign(&self.key, &[method, target, &moment, &nonce, digest].join("\n"));
        [("X-Telephone", self.id.clone()), ("X-Moment", moment), ("X-Numero", nonce), ("X-Signature", signature)]
    }

    fn ask(&self, method: &str, target: &str, digest: &str, body: &[u8]) -> Reply {
        let headers = self.signed(method, target, digest);
        let headers: Vec<(&str, &str)> = headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
        send(self.port, method, target, &headers, body)
    }

    fn call(&self, command: &str, args: Value) -> Reply {
        let body = args.to_string();
        self.ask("POST", &format!("/action/{command}"), &digest(body.as_bytes()), body.as_bytes())
    }

    fn upload(&self, content: &str, name: &str, file: &Path) -> Reply {
        self.ask("POST", &format!("/envoyer/{content}?nom={name}"), STREAM, &fs::read(file).unwrap())
    }

    fn media(&self, rest: &str) -> Reply {
        send(self.port, "GET", &format!("/media/{}/{rest}", sign(&self.key, "media")), &[], b"")
    }
}

fn phone_server(pc: &Pc) -> (PhoneServer, Arc<News>, Arc<Phones>) {
    let news = Arc::new(News::default());
    let bell = news.clone();
    let speech = Speech::new(
        pc.studio.clone(),
        pc.preferences.clone(),
        Arc::new(Whisper),
        Arc::new(WhisperModel),
        pc.dir.path().join("absent"),
        |_| {},
    );
    let remote = Remote::new(pc.workspace.clone(), pc.studio.clone(), pc.preferences.clone(), speech, move || {
        bell.changed(news::RECORDS)
    });
    let phones = Arc::new(Phones::open(pc.dir.path().join("telephones.json"), || {}));
    let pages = |path: &str| (path == "telephone.html").then(|| (b"<title>R</title>".to_vec(), "text/html".to_owned()));
    let server = PhoneServer::new(phones.clone(), remote, news.clone(), pc.files.clone(), Box::new(pages), 0).unwrap();
    (server, news, phones)
}

fn open(server: &PhoneServer) -> (u16, String) {
    let invitation = server.invite(false).unwrap();
    let (address, secret) = invitation.url.split_once("/#").unwrap();
    assert_eq!(address, invitation.address, "le secret ne s'affiche pas à côté du code");
    (address.rsplit(':').next().unwrap().parse().unwrap(), secret.to_owned())
}

fn content(pc: &Pc) -> String {
    let patch = json!({"title": "Essai", "script": "Un.\n\nDeux."});
    let made = pc.workspace.save(Kind::Content, None, patch.as_object().unwrap().clone()).unwrap();
    made["id"].as_str().unwrap().to_owned()
}

#[test]
fn seul_un_telephone_accepte_peut_entrer() {
    let pc = pc("Linux");
    let (server, _, phones) = phone_server(&pc);
    let (port, secret) = open(&server);
    let list = json!({"kind": "content"});

    // La page s'ouvre, rien d'autre.
    let page = send(port, "GET", "/", &[], b"");
    assert!(page.code == 200 && page.head.contains("Content-Security-Policy"));
    assert_eq!(send(port, "GET", "/index.html", &[], b"").code, 404);
    assert_eq!(send(port, "GET", "/assets/../regie.db", &[], b"").code, 404);
    assert_eq!(send(port, "POST", "/action/list_records", &[], list.to_string().as_bytes()).code, 401);
    assert_eq!(send(port, "GET", "/media/faux/film/x", &[], b"").code, 403);

    let wrong = json!({"name": "Intrus", "proof": sign("autre", "lier\nIntrus")}).to_string();
    assert_eq!(send(port, "POST", "/lier", &[], wrong.as_bytes()).code, 422);
    let phone = Phone::pair(port, &secret, "Galaxy");
    let again = json!({"name": "Galaxy", "proof": sign(&secret, "lier\nGalaxy")}).to_string();
    assert_eq!(send(port, "POST", "/lier", &[], again.as_bytes()).code, 422, "un code sert une fois");
    assert_eq!(phone.call("list_records", list.clone()).json(), json!([]));

    // Une demande copiée ou retouchée ne passe pas.
    let body = list.to_string();
    let headers = phone.signed("POST", "/action/list_records", &digest(body.as_bytes()));
    let headers: Vec<(&str, &str)> = headers.iter().map(|(n, v)| (*n, v.as_str())).collect();
    assert_eq!(send(port, "POST", "/action/list_records", &headers, body.as_bytes()).code, 200);
    assert_eq!(send(port, "POST", "/action/list_records", &headers, body.as_bytes()).code, 401);
    assert_eq!(phone.ask("POST", "/action/list_records", &digest(b"autre"), body.as_bytes()).code, 401);

    // Il peut aussi partir de lui-même.
    let (_, secret) = open(&server);
    let guest = Phone::pair(port, &secret, "Tablette");
    assert_eq!(guest.call("quitter", json!({})).code, 200);
    assert_eq!(guest.call("list_jobs", json!({})).code, 401);

    // Oublié, il n'entre plus, et la porte se referme.
    server.forget(&phones.list()[0].id).unwrap();
    wait_for("la fermeture", || TcpStream::connect(("127.0.0.1", port)).is_err());
}

#[test]
fn la_porte_reste_fermee_sans_telephone() {
    let pc = pc("Linux");
    let (server, _, _) = phone_server(&pc);
    let (port, _) = open(&server);
    server.close_invitation();
    wait_for("la fermeture", || TcpStream::connect(("127.0.0.1", port)).is_err());
    // Un téléphone accepté se retrouve au prochain démarrage.
    let (port, secret) = open(&server);
    let phone = Phone::pair(port, &secret, "Galaxy");
    server.close_invitation();
    assert_eq!(phone.call("list_jobs", json!({})).code, 200);
}

#[test]
fn le_code_donne_l_adresse_tailscale_quand_elle_existe() {
    let pc = pc("Linux");
    let (server, _, _) = phone_server(&pc);
    let home = server.invite(false).unwrap();
    // Sans Tailscale, comme sur GitHub, le choix n'est pas proposé.
    let Ok(away) = server.invite(true) else {
        return assert!(!home.tailscale);
    };
    assert!(home.tailscale && away.tailscale);
    assert_ne!(home.address, away.address);
    assert!(away.firewall.is_none(), "Tailscale passe sans toucher au pare-feu");
    let address = away.address.strip_prefix("http://").unwrap();
    assert!(address.starts_with("100."));
    assert!(TcpStream::connect(address).is_ok(), "Régie répond à cette adresse");
}

#[test]
fn le_telephone_monte_mais_ne_touche_pas_au_reste() {
    let pc = pc("Linux");
    let id = content(&pc);
    let (server, news, _) = phone_server(&pc);
    let (port, secret) = open(&server);
    let phone = Phone::pair(port, &secret, "Galaxy");

    let before = news.wait(0, Duration::ZERO).revision;
    let patch = json!({"kind": "content", "id": id, "patch": {"script": "Un.\n\nDeux.\n\nTrois."}});
    assert_eq!(phone.call("save_record", patch).json()["script"], "Un.\n\nDeux.\n\nTrois.");
    let news = phone.ask("GET", &format!("/nouvelles/{before}"), &digest(b""), b"").json();
    assert_eq!(news["topics"], json!(["records-changed"]));

    phone.call("split_script", json!({"contentId": id})).json();
    let scenes = phone.call("list_records", json!({"kind": "scene"})).json();
    assert_eq!(scenes.as_array().unwrap().len(), 3);
    let first = &scenes[0]["id"];
    phone.call("remove_record", json!({"kind": "scene", "id": first})).json();
    phone.call("restore_record", json!({"kind": "scene", "id": first})).json();

    let settings = phone.call("settings", json!({})).json();
    assert_eq!(settings.as_object().unwrap().len(), 2, "ni dossiers ni clés : {settings}");
    for (command, args) in [
        ("remove_record", json!({"kind": "content", "id": id})),
        ("remove_record", json!({"kind": "asset", "id": id})),
        ("save_record", json!({"kind": "asset", "id": id, "patch": {"hash": "00"}})),
        ("save_record", json!({"kind": "asset", "id": null, "patch": {"captions": []}})),
        ("save_record", json!({"kind": "routine", "id": null, "patch": {}})),
        ("list_records", json!({"kind": "resource"})),
        ("waveform", json!({"hash": "../../regie"})),
        ("save_settings", json!({})),
        ("open_pairing", json!({"shares": true})),
        ("save_copy", json!({})),
        ("list_phones", json!({})),
    ] {
        assert_eq!(phone.call(command, args).code, 422, "{command}");
    }
    assert_eq!(phone.media("fichier/..%2F..%2Fregie.db").code, 404);
}

#[test]
fn envoie_une_video_puis_recupere_l_export() {
    let pc = pc("Linux");
    let id = content(&pc);
    let (server, _, _) = phone_server(&pc);
    let (port, secret) = open(&server);
    let phone = Phone::pair(port, &secret, "Galaxy");
    let clip = |name: &str, color: &str| {
        let input = format!("color={color}:s=180x320:d=1");
        make(pc.dir.path(), name, &["-f", "lavfi", "-i", &input, "-pix_fmt", "yuv420p"])
    };
    // Un iPhone nomme toutes ses vidéos pareil.
    let first = phone.upload(&id, "video.mp4", &clip("a.mp4", "red")).json();
    let second = phone.upload(&id, "video.mp4", &clip("b.mp4", "blue")).json();
    assert_eq!((&first["title"], &second["title"]), (&json!("video.mp4"), &json!("video 2.mp4")));
    assert_eq!(phone.upload(&id, "virus.exe", &pc.dir.path().join("a.mp4")).code, 422);
    assert_eq!(phone.upload("inconnu", "c.mp4", &pc.dir.path().join("a.mp4")).code, 422);

    let scene = json!({"kind": "scene", "id": null, "patch": {
        "title": "Plan 1", "contentId": id, "position": 1.0, "durationMs": 1000, "assetId": first["id"]}});
    phone.call("save_record", scene).json();
    // Le dossier demandé par le téléphone est ignoré : la vidéo va dans celui du PC.
    let elsewhere = pc.dir.path().join("ailleurs");
    let export = json!({"contentId": id, "export": {"aspects": [], "draft": true, "folder": elsewhere}});
    phone.call("export", export).json();
    let render = || {
        let assets = phone.call("list_records", json!({"kind": "asset"})).json();
        assets.as_array().unwrap().iter().find(|a| a["origin"] == "render").cloned()
    };
    wait_for("l'export", || render().is_some());
    assert!(!elsewhere.exists());
    let made = phone.media(&format!("telecharger/{}", render().unwrap()["id"].as_str().unwrap()));
    assert!(made.code == 200 && made.head.contains("attachment") && made.body.len() > 1000);
    assert_eq!(&made.body[4..8], b"ftyp");
}
