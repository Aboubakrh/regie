//! Canal chiffré entre deux PC.
//!
//! Association : SPAKE2 transforme le code à 6 chiffres en clé forte, sans que
//! quelqu'un qui écoute le réseau puisse tester les codes hors ligne.
//! Ensuite : Noise NNpsk0 avec cette clé, renouvelée à chaque connexion.
use std::{
    io::{self, Read, Write},
    net::TcpStream,
};

use hkdf::Hkdf;
use serde::{Serialize, de::DeserializeOwned};
use sha2::Sha256;
use snow::{Builder, HandshakeState, TransportState};
use spake2::{Ed25519Group, Identity, Password, Spake2};

use crate::domain::peer::SharedKey;

const PATTERN: &str = "Noise_NNpsk0_25519_ChaChaPoly_BLAKE2s";
const MAX_FRAME: usize = 65_535;
pub const MAX_CHUNK: usize = MAX_FRAME - 16;
const MAX_MESSAGE: usize = 64 * 1024 * 1024;
const SPAKE_MESSAGE: usize = 33;

fn invalid(e: impl ToString) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, e.to_string())
}

#[derive(Clone, Copy, PartialEq)]
pub enum Role {
    Client,
    Server,
}

/// Échange SPAKE2. Un mauvais code donne une clé différente : c'est la
/// poignée de main Noise qui suit qui échoue.
pub fn agree_on_key(stream: &mut TcpStream, code: &str, role: Role) -> io::Result<SharedKey> {
    let (password, a, b) = (Password::new(code), Identity::new(b"regie-client"), Identity::new(b"regie-server"));
    let (state, ours) = match role {
        Role::Client => Spake2::<Ed25519Group>::start_a(&password, &a, &b),
        Role::Server => Spake2::<Ed25519Group>::start_b(&password, &a, &b),
    };
    stream.write_all(&ours)?;
    let mut theirs = [0u8; SPAKE_MESSAGE];
    stream.read_exact(&mut theirs)?;
    let secret = state.finish(&theirs).map_err(|e| invalid(format!("{e:?}")))?;
    let mut key = SharedKey::default();
    Hkdf::<Sha256>::new(None, &secret).expand(b"regie pairing v1", &mut key).map_err(invalid)?;
    Ok(key)
}

pub struct SecureChannel {
    stream: TcpStream,
    noise: TransportState,
}

impl SecureChannel {
    pub fn establish(mut stream: TcpStream, key: &SharedKey, role: Role) -> io::Result<Self> {
        let builder = Builder::new(PATTERN.parse().map_err(invalid)?).psk(0, key).map_err(invalid)?;
        let mut hs = match role {
            Role::Client => builder.build_initiator(),
            Role::Server => builder.build_responder(),
        }
        .map_err(invalid)?;
        if role == Role::Client {
            send_handshake(&mut stream, &mut hs)?;
            receive_handshake(&mut stream, &mut hs)?;
        } else {
            receive_handshake(&mut stream, &mut hs)?;
            send_handshake(&mut stream, &mut hs)?;
        }
        Ok(Self { stream, noise: hs.into_transport_mode().map_err(invalid)? })
    }

    pub fn send<T: Serialize>(&mut self, message: &T) -> io::Result<()> {
        let bytes = serde_json::to_vec(message)?;
        if bytes.len() > MAX_MESSAGE {
            return Err(invalid("message trop volumineux"));
        }
        self.send_chunk(&(bytes.len() as u32).to_be_bytes())?;
        bytes.chunks(MAX_CHUNK).try_for_each(|chunk| self.send_chunk(chunk))
    }

    pub fn receive<T: DeserializeOwned>(&mut self) -> io::Result<T> {
        let header: [u8; 4] = self.receive_chunk()?.try_into().map_err(|_| invalid("en-tête invalide"))?;
        let length = u32::from_be_bytes(header) as usize;
        if length > MAX_MESSAGE {
            return Err(invalid("message trop volumineux"));
        }
        let mut bytes = Vec::new();
        while bytes.len() < length {
            let chunk = self.receive_chunk()?;
            if chunk.is_empty() || bytes.len() + chunk.len() > length {
                return Err(invalid("message mal découpé"));
            }
            bytes.extend(chunk);
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    /// Morceau brut, d'au plus `MAX_CHUNK` octets.
    pub fn send_chunk(&mut self, data: &[u8]) -> io::Result<()> {
        let mut out = vec![0; data.len() + 16];
        let n = self.noise.write_message(data, &mut out).map_err(invalid)?;
        write_frame(&mut self.stream, &out[..n])
    }

    pub fn receive_chunk(&mut self) -> io::Result<Vec<u8>> {
        let frame = read_frame(&mut self.stream)?;
        let mut out = vec![0; frame.len()];
        let n = self.noise.read_message(&frame, &mut out).map_err(invalid)?;
        out.truncate(n);
        Ok(out)
    }
}

fn send_handshake(stream: &mut TcpStream, hs: &mut HandshakeState) -> io::Result<()> {
    let mut out = [0; 128];
    let n = hs.write_message(&[], &mut out).map_err(invalid)?;
    write_frame(stream, &out[..n])
}

fn receive_handshake(stream: &mut TcpStream, hs: &mut HandshakeState) -> io::Result<()> {
    let frame = read_frame(stream)?;
    hs.read_message(&frame, &mut vec![0; frame.len()]).map_err(invalid)?;
    Ok(())
}

fn write_frame(stream: &mut TcpStream, data: &[u8]) -> io::Result<()> {
    let mut frame = (data.len() as u16).to_be_bytes().to_vec();
    frame.extend_from_slice(data);
    stream.write_all(&frame)
}

fn read_frame(stream: &mut TcpStream) -> io::Result<Vec<u8>> {
    let mut length = [0; 2];
    stream.read_exact(&mut length)?;
    let mut data = vec![0; u16::from_be_bytes(length) as usize];
    stream.read_exact(&mut data)?;
    Ok(data)
}
