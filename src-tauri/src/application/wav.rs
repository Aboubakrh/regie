//! Écriture d'un fichier son sans perte, au fil de l'enregistrement.
use std::{
    fs::File,
    io::{BufWriter, Seek, SeekFrom, Write},
    path::Path,
};

use crate::domain::error::{Error, Result};

const HEADER: u32 = 44;

pub struct WavWriter {
    file: BufWriter<File>,
    bytes: u32,
}

fn failed(e: impl ToString) -> Error {
    Error::File(e.to_string())
}

impl WavWriter {
    pub fn create(path: &Path, channels: u16, rate: u32) -> Result<Self> {
        let mut file = BufWriter::new(File::create(path).map_err(failed)?);
        let block = channels * 2;
        let mut header = Vec::with_capacity(HEADER as usize);
        header.extend(b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0");
        header.extend(channels.to_le_bytes());
        header.extend(rate.to_le_bytes());
        header.extend((rate * u32::from(block)).to_le_bytes());
        header.extend(block.to_le_bytes());
        header.extend(b"\x10\0data\0\0\0\0");
        file.write_all(&header).map_err(failed)?;
        Ok(Self { file, bytes: 0 })
    }

    pub fn write(&mut self, samples: impl IntoIterator<Item = i16>) -> Result<()> {
        for sample in samples {
            self.file.write_all(&sample.to_le_bytes()).map_err(failed)?;
            self.bytes += 2;
        }
        Ok(())
    }

    /// Les tailles ne sont connues qu'à la fin.
    pub fn finish(mut self) -> Result<()> {
        for (at, size) in [(4, self.bytes + HEADER - 8), (HEADER - 4, self.bytes)] {
            self.file.seek(SeekFrom::Start(at.into())).map_err(failed)?;
            self.file.write_all(&size.to_le_bytes()).map_err(failed)?;
        }
        self.file.flush().map_err(failed)
    }
}
