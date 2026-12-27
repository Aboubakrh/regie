//! Un transfert de fichiers sur un canal chiffré déjà ouvert.
use std::{
    fs::{self, File, OpenOptions},
    io::{Read, Seek, SeekFrom, Write},
    sync::Arc,
    time::{Duration, UNIX_EPOCH},
};

use super::secure_channel::{MAX_CHUNK, SecureChannel};
use crate::{
    application::transfers::{Admission, Dispatch, Reception, Step, Transfers},
    domain::{
        error::{Error, Result},
        peer::Device,
        transfer::{Entry, Offer, Reply, TransferState},
    },
};

/// Morceau vide : l'expéditeur renonce.
const GIVE_UP: &[u8] = &[];

fn on_disk(e: std::io::Error) -> Error {
    Error::File(match e.kind() {
        std::io::ErrorKind::StorageFull => "plus assez de place sur le PC qui reçoit".into(),
        _ => e.to_string(),
    })
}

pub fn send(channel: &mut SecureChannel, dispatch: &Dispatch) -> Result<()> {
    let lease = &dispatch.lease;
    channel.send(&Some(&dispatch.offer))?;
    let offsets = match channel.receive::<Reply>()? {
        Reply::Offsets(offsets) => offsets,
        Reply::AlreadyDone => return lease.settle(TransferState::Done, None),
        Reply::Refused(reason) => return lease.settle(TransferState::Failed, Some(reason)),
        Reply::Busy => return Err(Error::Unreachable("transfert déjà ouvert".into())),
    };
    let entries = &dispatch.offer.entries;
    if offsets.len() != entries.len() || offsets.iter().zip(entries).any(|(o, e)| *o > e.size) {
        return Err(Error::Rejected);
    }
    lease.started(offsets.iter().sum());
    for (entry, offset) in entries.iter().zip(offsets).filter(|(e, o)| !e.folder && *o < e.size) {
        match send_file(channel, dispatch, entry, offset) {
            Ok(()) => {}
            Err(e @ (Error::File(_) | Error::Cancelled)) => {
                let _ = channel.send_chunk(GIVE_UP);
                return lease.settle(TransferState::Failed, Some(e.to_string()));
            }
            Err(e) => return Err(e),
        }
    }
    channel.receive::<bool>()?;
    lease.settle(TransferState::Done, None)
}

fn send_file(channel: &mut SecureChannel, dispatch: &Dispatch, entry: &Entry, offset: u64) -> Result<()> {
    let mut file = dispatch.open(entry)?;
    file.seek(SeekFrom::Start(offset)).map_err(on_disk)?;
    let mut buffer = vec![0; MAX_CHUNK.min((entry.size - offset) as usize)];
    let mut left = entry.size - offset;
    while left > 0 {
        if dispatch.lease.cancelled() {
            return Err(Error::Cancelled);
        }
        let n = left.min(buffer.len() as u64) as usize;
        file.read_exact(&mut buffer[..n]).map_err(on_disk)?;
        left -= n as u64;
        // Vérifié avant le dernier morceau : l'autre PC ne garde pas un mélange.
        if left == 0 {
            Dispatch::check(&file, entry)?;
        }
        channel.send_chunk(&buffer[..n])?;
        dispatch.lease.advance(n as u64);
    }
    Ok(())
}

/// Reçoit au plus un transfert. Renvoie `false` s'il n'y avait rien à prendre.
pub fn receive(channel: &mut SecureChannel, transfers: &Arc<Transfers>, peer: &Device) -> Result<bool> {
    let Some(offer) = channel.receive::<Option<Offer>>()? else { return Ok(false) };
    let reception = match transfers.accept(peer, offer) {
        Ok(Admission::Accepted(reception)) => reception,
        Ok(Admission::Answer(reply)) => {
            channel.send(&reply)?;
            return Ok(!matches!(reply, Reply::Busy));
        }
        Err(e) => {
            channel.send(&Reply::Refused(e.to_string()))?;
            return Ok(true);
        }
    };
    channel.send(&Reply::Offsets(reception.steps.iter().map(|s| s.offset).collect()))?;
    match receive_all(channel, &reception) {
        Ok(()) => channel.send(&true)?,
        Err(Error::Cancelled) if reception.lease.cancelled() => reception.abandon(TransferState::Cancelled, None),
        Err(Error::Cancelled) => {
            reception.abandon(TransferState::Cancelled, Some("Arrêté par l'autre PC".into()));
        }
        Err(e @ Error::File(_)) => reception.abandon(TransferState::Failed, Some(e.to_string())),
        Err(e) => return Err(e),
    }
    Ok(true)
}

fn receive_all(channel: &mut SecureChannel, reception: &Reception) -> Result<()> {
    for step in &reception.steps {
        if step.entry.folder {
            fs::create_dir_all(&step.path).map_err(on_disk)?;
        } else {
            receive_file(channel, reception, step)?;
        }
    }
    reception.finish()
}

fn receive_file(channel: &mut SecureChannel, reception: &Reception, step: &Step) -> Result<()> {
    if let Some(parent) = step.path.parent() {
        fs::create_dir_all(parent).map_err(on_disk)?;
    }
    let mut file: File =
        OpenOptions::new().write(true).create(true).truncate(false).open(&step.path).map_err(on_disk)?;
    file.set_len(step.offset).map_err(on_disk)?;
    file.seek(SeekFrom::Start(step.offset)).map_err(on_disk)?;
    let mut done = step.offset;
    while done < step.entry.size {
        if reception.lease.cancelled() {
            return Err(Error::Cancelled);
        }
        let chunk = channel.receive_chunk()?;
        if chunk == GIVE_UP {
            return Err(Error::Cancelled);
        }
        done += chunk.len() as u64;
        if done > step.entry.size {
            return Err(Error::Rejected);
        }
        file.write_all(&chunk).map_err(on_disk)?;
        reception.lease.advance(chunk.len() as u64);
    }
    // La date aide à s'y retrouver, mais son absence n'est pas une erreur.
    let _ = file.set_modified(UNIX_EPOCH + Duration::from_millis(step.entry.modified_ms.max(0) as u64));
    Ok(())
}
