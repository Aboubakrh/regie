//! Association et synchronisation entre PC. Une session est un aller-retour
//! complet : il suffit qu'un seul des deux PC puisse joindre l'autre.
use std::{
    collections::{HashMap, HashSet},
    io::{self, Read, Seek, SeekFrom, Write},
    net::{SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket},
    sync::{
        Arc, Mutex, MutexGuard,
        atomic::{AtomicBool, Ordering},
        mpsc::{self, RecvTimeoutError, Sender},
    },
    thread,
    time::{Duration, Instant},
};

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

use super::{
    discovery::Discovery,
    secure_channel::{MAX_CHUNK, Role, SecureChannel, agree_on_key},
    transfer_link,
};
use crate::{
    application::{
        ports::{MediaExchange, Need, Store},
        transfers::Transfers,
    },
    domain::{
        error::{Error, Result},
        peer::{Device, Peer},
        record::Record,
        transfer::Offer,
    },
};

const DEFAULT_PORT: u16 = 47_615;
const CONNECT_TIMEOUT: Duration = Duration::from_millis(1_500);
const IO_TIMEOUT: Duration = Duration::from_secs(10);
const PERIOD: Duration = Duration::from_secs(20);
const DEBOUNCE: Duration = Duration::from_millis(400);
const CODE_LIFETIME: Duration = Duration::from_secs(180);
const CODE_ATTEMPTS: u8 = 5;
const MODE_PAIR: u8 = b'P';
const MODE_SYNC: u8 = b'S';
const MODE_MEDIA: u8 = b'M';
/// Envoi de fichiers : celui qui appelle donne, ou vient chercher. Un seul des
/// deux PC a besoin d'être joignable, même si le pare-feu de l'autre bloque.
const MODE_GIVE: u8 = b'E';
const MODE_FETCH: u8 = b'R';
const TRANSFER_TIMEOUT: Duration = Duration::from_secs(30);
/// Durée d'attente d'un nouvel envoi sur une connexion ouverte.
const TRANSFER_PATIENCE: Duration = Duration::from_secs(20);
const TRANSFER_RETRY: Duration = Duration::from_secs(3);
/// Vérifier un gros fichier peut prendre quelques secondes entre deux envois.
const MEDIA_TIMEOUT: Duration = Duration::from_secs(60);
const ID_LENGTH: usize = 36;

#[derive(Clone, Copy)]
pub enum Event {
    /// Des données venues d'un autre PC ont été enregistrées.
    Records,
    /// L'état des connexions a changé.
    Status,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PeerStatus {
    #[serde(flatten)]
    device: Device,
    online: bool,
    synced_at: Option<DateTime<Utc>>,
    shares: bool,
    /// Choix fait sur l'autre PC. `None` avant le premier échange.
    shared_back: Option<bool>,
    error: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatus {
    device: Device,
    address: Option<String>,
    discovery: bool,
    peers: Vec<PeerStatus>,
    nearby: Vec<Device>,
}

#[derive(Serialize, Deserialize)]
struct Hello {
    device: Device,
    since: i64,
    /// Absent des versions qui partageaient toujours tout.
    #[serde(default = "always")]
    contents: bool,
}

fn always() -> bool {
    true
}

#[derive(Serialize, Deserialize)]
struct Batch {
    head: i64,
    records: Vec<Record>,
}

/// Annonce d'un fichier, suivie de ses octets.
#[derive(Serialize, Deserialize)]
struct FileHeader {
    hash: String,
    size: u64,
}

struct PairingCode {
    code: String,
    expires: Instant,
    attempts: u8,
    shares: bool,
}

pub struct SyncEngine {
    store: Arc<dyn Store>,
    media: Arc<dyn MediaExchange>,
    transfers: Arc<Transfers>,
    /// PC déjà suivis, dans chaque sens.
    couriers: Mutex<HashSet<(String, u8)>>,
    /// Un seul échange de fichiers lancé d'ici à la fois.
    exchanging: AtomicBool,
    discovery: Option<Discovery>,
    port: u16,
    pairing: Mutex<Option<PairingCode>>,
    /// Résultat de la dernière tentative : `None` si elle a réussi.
    outcomes: Mutex<HashMap<String, Option<String>>>,
    shared_back: Mutex<HashMap<String, bool>>,
    wake: Sender<()>,
    notify: Box<dyn Fn(Event) + Send + Sync>,
}

impl From<io::Error> for Error {
    fn from(e: io::Error) -> Self {
        Error::Unreachable(match e.kind() {
            std::io::ErrorKind::ConnectionRefused => "Régie n'y est pas ouverte".into(),
            std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock => "il ne répond pas".into(),
            _ => e.to_string(),
        })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl SyncEngine {
    pub fn start(
        store: Arc<dyn Store>,
        media: Arc<dyn MediaExchange>,
        transfers: Arc<Transfers>,
        notify: impl Fn(Event) + Send + Sync + 'static,
    ) -> Result<Arc<Self>> {
        let listener = TcpListener::bind(("0.0.0.0", DEFAULT_PORT)).or_else(|_| TcpListener::bind(("0.0.0.0", 0)))?;
        let port = listener.local_addr()?.port();
        let (wake, woken) = mpsc::channel();
        let on_change = wake.clone();
        // Sans mDNS (réseau d'invités par exemple), l'adresse manuelle reste possible.
        let discovery = Discovery::start(&store.device()?, port, move || {
            let _ = on_change.send(());
        })
        .ok();

        let engine = Arc::new(Self {
            store,
            media,
            transfers,
            couriers: Mutex::default(),
            exchanging: AtomicBool::new(false),
            discovery,
            port,
            pairing: Mutex::default(),
            outcomes: Mutex::default(),
            shared_back: Mutex::default(),
            wake,
            notify: Box::new(notify),
        });

        let server = engine.clone();
        thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let engine = server.clone();
                thread::spawn(move || {
                    let _ = engine.serve(stream);
                });
            }
        });

        engine.dispatch_couriers();
        let worker = engine.clone();
        thread::spawn(move || {
            loop {
                match woken.recv_timeout(PERIOD) {
                    Ok(()) => {
                        thread::sleep(DEBOUNCE);
                        while woken.try_recv().is_ok() {}
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
                worker.dispatch_couriers();
                worker.sync_all();
                worker.exchange_files_in_background();
            }
        });
        Ok(engine)
    }

    /// Demande une synchronisation dès que possible, sans attendre.
    pub fn request_sync(&self) {
        let _ = self.wake.send(());
    }

    pub fn status(&self) -> Result<SyncStatus> {
        let nearby = self.discovery.as_ref().map(Discovery::nearby).unwrap_or_default();
        let outcomes = lock(&self.outcomes);
        let shared_back = lock(&self.shared_back);
        let peers: Vec<_> = self
            .store
            .peers()?
            .into_iter()
            .map(|p| {
                let outcome = outcomes.get(&p.device.id);
                PeerStatus {
                    online: outcome.is_some_and(Option::is_none),
                    error: outcome.cloned().flatten(),
                    synced_at: p.synced_at,
                    shares: p.shares,
                    shared_back: shared_back.get(&p.device.id).copied(),
                    device: p.device,
                }
            })
            .collect();
        Ok(SyncStatus {
            device: self.store.device()?,
            address: local_ip().map(|ip| format!("{ip}:{}", self.port)),
            discovery: self.discovery.is_some(),
            nearby: nearby
                .into_iter()
                .map(|n| n.device)
                .filter(|d| peers.iter().all(|p| p.device.id != d.id))
                .collect(),
            peers,
        })
    }

    pub fn rename(&self, name: &str) -> Result<()> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 40 {
            return Err(Error::Invalid("Le nom doit faire entre 1 et 40 caractères".into()));
        }
        self.store.rename_device(name)?;
        if let Some(d) = &self.discovery {
            let _ = d.announce(&self.store.device()?);
        }
        (self.notify)(Event::Status);
        Ok(())
    }

    /// Ouvre l'association et renvoie le code à saisir sur l'autre PC.
    pub fn open_pairing(&self, shares: bool) -> String {
        let code = format!("{:06}", rand::random_range(0..1_000_000));
        *lock(&self.pairing) = Some(PairingCode {
            code: code.clone(),
            expires: Instant::now() + CODE_LIFETIME,
            attempts: CODE_ATTEMPTS,
            shares,
        });
        code
    }

    pub fn close_pairing(&self) {
        *lock(&self.pairing) = None;
    }

    /// `target` est l'identifiant d'un PC détecté, ou une adresse `ip:port`.
    pub fn pair(&self, target: &str, code: &str, shares: bool) -> Result<Device> {
        let mut last = Error::Unreachable("aucune adresse".into());
        for address in self.addresses_of(target, None) {
            match self.pair_at(&address, code, shares) {
                Ok(device) => {
                    self.request_sync();
                    return Ok(device);
                }
                Err(Error::WrongCode) => return Err(Error::WrongCode),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    pub fn forget(&self, id: &str) -> Result<()> {
        self.store.remove_peer(id)?;
        self.transfers.forget_peer(id)?;
        lock(&self.outcomes).remove(id);
        (self.notify)(Event::Status);
        Ok(())
    }

    /// Coupé, plus rien de nouveau ne circule ; les copies déjà faites restent.
    pub fn set_shares(&self, id: &str, shares: bool) -> Result<()> {
        self.store.set_peer_shares(id, shares)?;
        (self.notify)(Event::Status);
        self.request_sync();
        Ok(())
    }

    pub fn sync_all(&self) {
        for peer in self.store.peers().unwrap_or_default() {
            let mut result = Err(Error::Unreachable("PC éteint ou sur un autre réseau".into()));
            for address in self.addresses_of(&peer.device.id, peer.address.as_deref()) {
                result = self.sync_at(&address, &peer);
                if result.is_ok() {
                    break;
                }
            }
            lock(&self.outcomes).insert(peer.device.id, result.err().map(|e| e.to_string()));
        }
        (self.notify)(Event::Status);
    }

    /// Les gros fichiers passent à part : les textes n'attendent jamais une vidéo.
    fn exchange_files_in_background(self: &Arc<Self>) {
        if self.exchanging.swap(true, Ordering::AcqRel) {
            return;
        }
        let engine = self.clone();
        thread::spawn(move || {
            engine.exchange_files();
            engine.exchanging.store(false, Ordering::Release);
        });
    }

    pub fn exchange_files(&self) {
        for peer in self.store.peers().unwrap_or_default().into_iter().filter(|p| p.shares) {
            for address in self.addresses_of(&peer.device.id, peer.address.as_deref()) {
                if self.exchange_files_at(&address, &peer).is_ok() {
                    break;
                }
            }
        }
    }

    /// Deux fils par PC associé : un qui donne, un qui va chercher.
    fn dispatch_couriers(self: &Arc<Self>) {
        for peer in self.store.peers().unwrap_or_default() {
            for mode in [MODE_GIVE, MODE_FETCH] {
                let key = (peer.device.id.clone(), mode);
                if lock(&self.couriers).insert(key.clone()) {
                    let engine = self.clone();
                    thread::spawn(move || engine.run_courier(key));
                }
            }
        }
    }

    fn run_courier(&self, key: (String, u8)) {
        let find = || self.store.peers().ok()?.into_iter().find(|p| p.device.id == key.0);
        while let Some(peer) = find() {
            let result = if key.1 == MODE_GIVE { self.give_to(&peer) } else { self.fetch_from(&peer) };
            if !result.unwrap_or(false) {
                thread::sleep(TRANSFER_RETRY);
            }
        }
        lock(&self.couriers).remove(&key);
    }

    fn give_to(&self, peer: &Peer) -> Result<bool> {
        let Some(dispatch) = self.transfers.claim_for(&peer.device.id, TRANSFER_PATIENCE)? else { return Ok(true) };
        let mut channel = self.open_transfer(peer, MODE_GIVE)?;
        transfer_link::send(&mut channel, &dispatch)?;
        Ok(true)
    }

    fn fetch_from(&self, peer: &Peer) -> Result<bool> {
        let mut channel = self.open_transfer(peer, MODE_FETCH)?;
        transfer_link::receive(&mut channel, &self.transfers, &peer.device)
    }

    fn open_transfer(&self, peer: &Peer, mode: u8) -> Result<SecureChannel> {
        let mut last = Error::Unreachable("aucune adresse".into());
        for address in self.addresses_of(&peer.device.id, peer.address.as_deref()) {
            match self.open_transfer_at(&address, peer, mode) {
                Ok(channel) => return Ok(channel),
                Err(e) => last = e,
            }
        }
        Err(last)
    }

    fn open_transfer_at(&self, address: &str, peer: &Peer, mode: u8) -> Result<SecureChannel> {
        let mut stream = connect(address)?;
        set_timeouts(&stream, TRANSFER_TIMEOUT)?;
        stream.write_all(&[mode])?;
        stream.write_all(self.store.device()?.id.as_bytes())?;
        SecureChannel::establish(stream, &peer.key, Role::Client).map_err(|_| Error::Rejected)
    }

    fn addresses_of(&self, target: &str, known: Option<&str>) -> Vec<String> {
        let mut addresses: Vec<String> = known.map(str::to_owned).into_iter().collect();
        let nearby = self.discovery.as_ref().map(Discovery::nearby).unwrap_or_default();
        match nearby.into_iter().find(|n| n.device.id == target) {
            Some(n) => addresses.extend(n.addresses.into_iter().filter(|a| Some(a.as_str()) != known)),
            None if target.contains(':') => addresses.push(target.to_owned()),
            None => {}
        }
        addresses
    }

    // Côté client

    fn pair_at(&self, address: &str, code: &str, shares: bool) -> Result<Device> {
        let mut stream = connect(address)?;
        stream.write_all(&[MODE_PAIR])?;
        let key = agree_on_key(&mut stream, code, Role::Client)?;
        // À partir d'ici le PC a répondu : un échec signifie un mauvais code.
        let mut channel = SecureChannel::establish(stream, &key, Role::Client).map_err(|_| Error::WrongCode)?;
        channel.send(&self.store.device()?)?;
        let device: Device = channel.receive()?;
        self.remember(device.clone(), key, Some(address.to_owned()), shares)?;
        Ok(device)
    }

    fn sync_at(&self, address: &str, peer: &Peer) -> Result<()> {
        let mut stream = connect(address)?;
        stream.write_all(&[MODE_SYNC])?;
        stream.write_all(self.store.device()?.id.as_bytes())?;
        let mut channel = SecureChannel::establish(stream, &peer.key, Role::Client).map_err(|_| Error::Rejected)?;

        channel.send(&self.hello(peer)?)?;
        let theirs: Hello = channel.receive()?;
        let share = self.agree(peer, &theirs);
        let incoming: Batch = channel.receive()?;
        self.absorb(peer, incoming, share, Some(address))?;
        self.send_changes(&mut channel, theirs.since, share)?;
        channel.receive::<bool>()?;
        Ok(())
    }

    fn exchange_files_at(&self, address: &str, peer: &Peer) -> Result<()> {
        let mut stream = connect(address)?;
        prepare_for_files(&stream)?;
        stream.write_all(&[MODE_MEDIA])?;
        stream.write_all(self.store.device()?.id.as_bytes())?;
        let mut channel = SecureChannel::establish(stream, &peer.key, Role::Client).map_err(|_| Error::Rejected)?;
        let ours = Claim::new(&*self.media);
        channel.send(&ours.needs)?;
        let theirs: Vec<Need> = channel.receive()?;
        self.receive_files(&mut channel, &ours.needs)?;
        self.send_files(&mut channel, &theirs)
    }

    // Côté serveur

    fn serve(&self, mut stream: TcpStream) -> Result<()> {
        prepare(&stream)?;
        let mut mode = [0];
        stream.read_exact(&mut mode)?;
        match mode[0] {
            MODE_PAIR => self.serve_pairing(stream),
            MODE_SYNC => self.serve_sync(stream),
            MODE_MEDIA => self.serve_media(stream),
            MODE_GIVE | MODE_FETCH => self.serve_transfer(stream, mode[0]),
            _ => Err(Error::Rejected),
        }
    }

    fn serve_pairing(&self, mut stream: TcpStream) -> Result<()> {
        let (code, shares) = self.take_attempt().ok_or(Error::WrongCode)?;
        let key = agree_on_key(&mut stream, &code, Role::Server)?;
        let mut channel = SecureChannel::establish(stream, &key, Role::Server).map_err(|_| Error::WrongCode)?;
        let device: Device = channel.receive()?;
        self.remember(device, key, None, shares)?;
        self.close_pairing();
        channel.send(&self.store.device()?)?;
        (self.notify)(Event::Status);
        Ok(())
    }

    /// Chaque connexion consomme un essai, même si elle est interrompue.
    fn take_attempt(&self) -> Option<(String, bool)> {
        let mut pairing = lock(&self.pairing);
        let current = pairing.as_mut().filter(|p| p.attempts > 0 && p.expires > Instant::now())?;
        current.attempts -= 1;
        Some((current.code.clone(), current.shares))
    }

    /// Reconnaît un PC déjà associé et ouvre le canal avec sa clé.
    fn welcome(&self, mut stream: TcpStream) -> Result<(Peer, SecureChannel)> {
        let mut id = [0; ID_LENGTH];
        stream.read_exact(&mut id)?;
        let peer = self.store.peers()?.into_iter().find(|p| p.device.id.as_bytes() == id).ok_or(Error::Rejected)?;
        let channel = SecureChannel::establish(stream, &peer.key, Role::Server).map_err(|_| Error::Rejected)?;
        Ok((peer, channel))
    }

    fn serve_media(&self, stream: TcpStream) -> Result<()> {
        prepare_for_files(&stream)?;
        let (peer, mut channel) = self.welcome(stream)?;
        if !peer.shares {
            return Err(Error::Rejected);
        }
        let theirs: Vec<Need> = channel.receive()?;
        let ours = Claim::new(&*self.media);
        channel.send(&ours.needs)?;
        self.send_files(&mut channel, &theirs)?;
        self.receive_files(&mut channel, &ours.needs)
    }

    fn serve_transfer(&self, stream: TcpStream, mode: u8) -> Result<()> {
        set_timeouts(&stream, TRANSFER_TIMEOUT)?;
        let (peer, mut channel) = self.welcome(stream)?;
        if mode == MODE_GIVE {
            transfer_link::receive(&mut channel, &self.transfers, &peer.device)?;
            return Ok(());
        }
        match self.transfers.claim_for(&peer.device.id, TRANSFER_PATIENCE)? {
            Some(dispatch) => transfer_link::send(&mut channel, &dispatch),
            None => Ok(channel.send(&None::<Offer>)?),
        }
    }

    fn serve_sync(&self, stream: TcpStream) -> Result<()> {
        let (peer, mut channel) = self.welcome(stream)?;

        let theirs: Hello = channel.receive()?;
        channel.send(&self.hello(&peer)?)?;
        let share = self.agree(&peer, &theirs);
        self.send_changes(&mut channel, theirs.since, share)?;
        let incoming: Batch = channel.receive()?;
        self.absorb(&peer, incoming, share, None)?;
        channel.send(&true)?;
        lock(&self.outcomes).insert(peer.device.id, None);
        (self.notify)(Event::Status);
        Ok(())
    }

    // Commun

    fn send_files(&self, channel: &mut SecureChannel, needs: &[Need]) -> Result<()> {
        let mut buffer = vec![0; MAX_CHUNK];
        for need in needs {
            let Some(mut file) = self.media.open(&need.hash) else { continue };
            let size = file.metadata()?.len();
            if need.offset > size {
                continue;
            }
            channel.send(&Some(FileHeader { hash: need.hash.clone(), size }))?;
            file.seek(SeekFrom::Start(need.offset))?;
            let mut left = size - need.offset;
            while left > 0 {
                let n = left.min(MAX_CHUNK as u64) as usize;
                file.read_exact(&mut buffer[..n])?;
                channel.send_chunk(&buffer[..n])?;
                left -= n as u64;
            }
        }
        channel.send(&None::<FileHeader>)?;
        Ok(())
    }

    /// Une coupure ne perd rien : la prochaine session reprend au même octet.
    fn receive_files(&self, channel: &mut SecureChannel, needs: &[Need]) -> Result<()> {
        while let Some(header) = channel.receive::<Option<FileHeader>>()? {
            let need = needs.iter().find(|n| n.hash == header.hash).ok_or(Error::Rejected)?;
            let mut file = self.media.open_partial(&header.hash)?;
            let mut done = need.offset;
            while done < header.size {
                let chunk = channel.receive_chunk()?;
                if chunk.is_empty() || done + chunk.len() as u64 > header.size {
                    return Err(Error::Rejected);
                }
                file.write_all(&chunk)?;
                done += chunk.len() as u64;
                self.media.received(&header.hash, done as f64 / header.size as f64);
            }
            drop(file);
            // Un fichier abîmé sera redemandé ; les suivants restent bons à prendre.
            let _ = self.media.complete(&header.hash);
        }
        Ok(())
    }

    fn hello(&self, peer: &Peer) -> Result<Hello> {
        Ok(Hello { device: self.store.device()?, since: peer.cursor, contents: peer.shares })
    }

    /// Les contenus ne circulent que si les deux PC le veulent.
    fn agree(&self, peer: &Peer, theirs: &Hello) -> bool {
        lock(&self.shared_back).insert(peer.device.id.clone(), theirs.contents);
        peer.shares && theirs.contents
    }

    fn send_changes(&self, channel: &mut SecureChannel, since: i64, share: bool) -> Result<()> {
        if !share {
            // Position inchangée : rien ne manquera si le partage est rétabli.
            channel.send(&Batch { head: since, records: Vec::new() })?;
            return Ok(());
        }
        let changes = self.store.changes_since(since)?;
        channel.send(&Batch { head: changes.head, records: changes.records })?;
        Ok(())
    }

    fn absorb(&self, peer: &Peer, batch: Batch, share: bool, address: Option<&str>) -> Result<()> {
        if !share {
            return self.store.mark_synced(&peer.device.id, peer.cursor, address);
        }
        let changed = self.store.merge(batch.records)?;
        self.store.mark_synced(&peer.device.id, batch.head, address)?;
        if changed > 0 {
            (self.notify)(Event::Records);
        }
        Ok(())
    }

    fn remember(&self, device: Device, key: [u8; 32], address: Option<String>, shares: bool) -> Result<()> {
        if device.id.len() != ID_LENGTH || device.id == self.store.device()?.id {
            return Err(Error::Rejected);
        }
        self.store.save_peer(&Peer { device, key, address, cursor: 0, shares, synced_at: None })
    }
}

/// Réservation de fichiers à recevoir, rendue même en cas de coupure.
struct Claim<'a> {
    media: &'a dyn MediaExchange,
    needs: Vec<Need>,
}

impl<'a> Claim<'a> {
    fn new(media: &'a dyn MediaExchange) -> Self {
        Self { needs: media.claim_missing(), media }
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.media.release(&self.needs);
    }
}

fn prepare_for_files(stream: &TcpStream) -> io::Result<()> {
    set_timeouts(stream, MEDIA_TIMEOUT)
}

fn set_timeouts(stream: &TcpStream, limit: Duration) -> io::Result<()> {
    stream.set_read_timeout(Some(limit))?;
    stream.set_write_timeout(Some(limit))
}

fn connect(address: &str) -> Result<TcpStream> {
    let target: SocketAddr =
        address.to_socket_addrs()?.next().ok_or_else(|| Error::Unreachable("adresse invalide".into()))?;
    let stream = TcpStream::connect_timeout(&target, CONNECT_TIMEOUT)?;
    prepare(&stream)?;
    Ok(stream)
}

fn prepare(stream: &TcpStream) -> io::Result<()> {
    stream.set_nodelay(true)?;
    set_timeouts(stream, IO_TIMEOUT)
}

/// Adresse de l'interface principale. Aucun paquet n'est envoyé.
pub(super) fn local_ip() -> Option<std::net::IpAddr> {
    ip_towards("192.0.2.1:9")
}

/// Adresse de ce PC dans Tailscale, joignable de partout par les appareils du même compte.
pub(super) fn tailscale_ip() -> Option<std::net::IpAddr> {
    // 100.100.100.100 est le service de Tailscale : sans lui, la route passe par le réseau habituel.
    let ip = ip_towards("100.100.100.100:9")?;
    let std::net::IpAddr::V4(v4) = ip else { return None };
    let [a, b, ..] = v4.octets();
    (a == 100 && (64..128).contains(&b) && Some(ip) != local_ip()).then_some(ip)
}

/// Adresse que ce PC utiliserait pour joindre `target`. Rien n'est envoyé.
fn ip_towards(target: &str) -> Option<std::net::IpAddr> {
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(target).ok()?;
    Some(socket.local_addr().ok()?.ip())
}
