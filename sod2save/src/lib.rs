//! State of Decay 2 save (.sav) reader/writer.
//! File: GVAS header + "DaytonSaveGame" + u32 kind(3) + u32 csize + u32 usize + LZ4 block + zero tail.
//! Body: UE4 tagged properties (FString names). Unknown parts kept as raw bytes, so write == read.
pub mod prop;
use std::fmt;

pub type R<T> = Result<T, String>;

pub struct Save {
    /// bytes up to and including the class name
    pub header: Vec<u8>,
    pub kind: u32,
    /// bytes after the compressed block
    pub tail: Vec<u8>,
    pub props: Vec<prop::Prop>,
    /// trailing bytes of the body after the last "None"
    pub body_tail: Vec<u8>,
}

fn u32at(b: &[u8], o: usize) -> R<u32> {
    b.get(o..o + 4).map(|s| u32::from_le_bytes(s.try_into().unwrap())).ok_or_else(|| format!("eof at {o}"))
}

impl Save {
    pub fn body(file: &[u8]) -> R<(usize, u32, Vec<u8>, usize)> {
        // game saves: class DaytonSaveGame; the account file SaveUser.sav: DaytonSaveUser (same layout)
        let o = file.windows(15).position(|w| w == b"DaytonSaveGame\0" || w == b"DaytonSaveUser\0").ok_or("no DaytonSaveGame/DaytonSaveUser class")? + 15;
        let kind = u32at(file, o)?;
        let (csz, usz) = (u32at(file, o + 4)? as usize, u32at(file, o + 8)? as usize);
        let start = o + 12;
        let comp = file.get(start..start + csz).ok_or("compressed size past end")?;
        let body = lz4_flex::block::decompress(comp, usz).map_err(|e| e.to_string())?;
        Ok((o, kind, body, start + csz))
    }
    pub fn read(file: &[u8]) -> R<Save> {
        let (o, kind, body, end) = Self::body(file)?;
        let mut c = prop::Cur { b: &body, p: 0 };
        let props = c.props()?;
        let body_tail = body[c.p..].to_vec();
        Ok(Save { header: file[..o].to_vec(), kind, tail: file[end..].to_vec(), props, body_tail })
    }
    pub fn body_bytes(&self) -> Vec<u8> {
        let mut w = Vec::new();
        prop::write_props(&mut w, &self.props);
        w.extend_from_slice(&self.body_tail);
        w
    }
    pub fn write(&self) -> Vec<u8> {
        let body = self.body_bytes();
        let comp = lz4_flex::block::compress(&body);
        let mut w = self.header.clone();
        w.extend_from_slice(&self.kind.to_le_bytes());
        w.extend_from_slice(&(comp.len() as u32).to_le_bytes());
        w.extend_from_slice(&(body.len() as u32).to_le_bytes());
        w.extend_from_slice(&comp);
        w.extend_from_slice(&self.tail);
        w
    }
}

impl fmt::Display for Save {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        for p in &self.props { p.dump(f, 0)?; }
        Ok(())
    }
}
