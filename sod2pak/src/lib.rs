//! SoD2 pak reader + cooked uasset (UE 4.13, single file) property reader.
pub mod clone;
pub mod iggy;
pub mod names;
pub mod props;
pub mod uasset;
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom},
};
pub type R<T> = Result<T, Box<dyn std::error::Error>>;
fn u32r(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn u64r(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}
fn strr(r: &mut impl Read) -> R<String> {
    let n = u32r(r)? as i32;
    if n < 0 {
        let mut b = vec![0; (-n) as usize * 2];
        r.read_exact(&mut b)?;
        let w: Vec<u16> = b
            .chunks(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Ok(String::from_utf16_lossy(&w).trim_end_matches('\0').into());
    }
    let mut b = vec![0; n as usize];
    r.read_exact(&mut b)?;
    Ok(String::from_utf8_lossy(&b).trim_end_matches('\0').into())
}
#[derive(Clone)]
pub struct E {
    pub name: String,
    pub off: u64,
    pub size: u64,
    pub usize_: u64,
    pub comp: u32,
    pub blocks: Vec<(u64, u64)>,
    pub bsize: u32,
}
pub fn index(f: &mut File) -> R<(u32, Vec<E>)> {
    let len = f.seek(SeekFrom::End(0))?;
    f.seek(SeekFrom::Start(len - 44))?;
    if u32r(f)? != 0x5A6F12E1 {
        return Err("pak magic".into());
    }
    let ver = u32r(f)? & 0xffff;
    let (off, size) = (u64r(f)?, u64r(f)?);
    f.seek(SeekFrom::Start(off))?;
    let mut buf = vec![0; size as usize];
    f.read_exact(&mut buf)?;
    let r = &mut &buf[..];
    let mount = strr(r)?.replace("../../../", "");
    let n = u32r(r)?;
    let mut v = Vec::new();
    for _ in 0..n {
        let name = format!("{mount}{}", strr(r)?);
        let (off, size, usize_, comp) = (u64r(r)?, u64r(r)?, u64r(r)?, u32r(r)?);
        r.read_exact(&mut [0; 20])?;
        let mut blocks = Vec::new();
        if comp != 0 {
            for _ in 0..u32r(r)? {
                blocks.push((u64r(r)?, u64r(r)?));
            }
        }
        let mut enc = [0; 1];
        r.read_exact(&mut enc)?;
        let bsize = u32r(r)?;
        v.push(E {
            name,
            off,
            size,
            usize_,
            comp,
            blocks,
            bsize,
        });
    }
    Ok((ver, v))
}
/// Read one entry of an open pak.
pub fn read(f: &mut File, e: &E) -> R<Vec<u8>> {
    let data = read_head(f, e, u64::MAX)?;
    if data.len() as u64 != e.usize_ {
        return Err(format!("size mismatch: {}", e.name).into());
    }
    Ok(data)
}
/// Read the first bytes of one entry (at least `want`, whole blocks; all when the entry is shorter).
pub fn read_head(f: &mut File, e: &E, want: u64) -> R<Vec<u8>> {
    let mut data = Vec::new();
    if e.comp == 0 {
        // entry header repeats the index record before the data
        f.seek(SeekFrom::Start(e.off + 53))?;
        f.take(e.size.min(want)).read_to_end(&mut data)?;
    } else {
        for (i, &(s, t)) in e.blocks.iter().enumerate() {
            if data.len() as u64 >= want {
                break;
            }
            f.seek(SeekFrom::Start(s))?; // block offsets are absolute
            let mut c = vec![0; (t - s) as usize];
            f.read_exact(&mut c)?;
            if e.comp == 1 {
                flate2::read::ZlibDecoder::new(&c[..]).read_to_end(&mut data)?;
            } else {
                // comp 259 = LZ4 block
                let left = e.usize_ - i as u64 * e.bsize as u64;
                data.extend(lz4_flex::block::decompress(
                    &c,
                    left.min(e.bsize as u64) as usize,
                )?);
            }
        }
    }
    Ok(data)
}

/// Write a V3 pak like the community mods: mount "../../../", zlib, 64 KiB blocks.
/// `files`: (path like "StateOfDecay2/Content/x.uasset", bytes).
pub fn write_pak(out: &std::path::Path, files: &[(String, Vec<u8>)]) -> R<()> {
    use sha1::{Digest, Sha1};
    use std::io::Write;
    const BS: usize = 65536;
    fn fstr(v: &mut Vec<u8>, s: &str) {
        v.extend(((s.len() + 1) as i32).to_le_bytes());
        v.extend(s.as_bytes());
        v.push(0);
    }
    // record: offset, csize, usize, comp, sha1, blocks, enc, bsize
    fn record(
        off: u64,
        csize: u64,
        usize_: u64,
        hash: &[u8],
        blocks: &[(u64, u64)],
        bsize: u32,
    ) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend(off.to_le_bytes());
        v.extend(csize.to_le_bytes());
        v.extend(usize_.to_le_bytes());
        v.extend(1u32.to_le_bytes());
        v.extend(hash);
        v.extend((blocks.len() as u32).to_le_bytes());
        for (s, e) in blocks {
            v.extend(s.to_le_bytes());
            v.extend(e.to_le_bytes());
        }
        v.push(0);
        v.extend(bsize.to_le_bytes());
        v
    }
    let mut body = Vec::new();
    let mut index = Vec::new();
    fstr(&mut index, "../../../");
    index.extend((files.len() as u32).to_le_bytes());
    for (name, data) in files {
        let chunks: Vec<Vec<u8>> = data
            .chunks(BS.max(1))
            .map(|c| {
                let mut z =
                    flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                z.write_all(c).unwrap();
                z.finish().unwrap()
            })
            .collect();
        let chunks = if chunks.is_empty() {
            vec![Vec::new()]
        } else {
            chunks
        };
        let off = body.len() as u64;
        let head = 8 * 3 + 4 + 20 + 4 + 16 * chunks.len() as u64 + 1 + 4;
        let mut blocks = Vec::new();
        let mut pos = off + head;
        for c in &chunks {
            blocks.push((pos, pos + c.len() as u64));
            pos += c.len() as u64;
        }
        let comp: Vec<u8> = chunks.concat();
        let hash = Sha1::digest(&comp);
        let bsize = data.len().min(BS) as u32;
        body.extend(record(
            0,
            comp.len() as u64,
            data.len() as u64,
            &hash,
            &blocks,
            bsize,
        ));
        body.extend(&comp);
        fstr(&mut index, name.strip_prefix("../../../").unwrap_or(name));
        index.extend(record(
            off,
            comp.len() as u64,
            data.len() as u64,
            &hash,
            &blocks,
            bsize,
        ));
    }
    let mut f = std::fs::File::create(out)?;
    f.write_all(&body)?;
    f.write_all(&index)?;
    f.write_all(&0x5A6F12E1u32.to_le_bytes())?;
    f.write_all(&3u32.to_le_bytes())?;
    f.write_all(&(body.len() as u64).to_le_bytes())?;
    f.write_all(&(index.len() as u64).to_le_bytes())?;
    f.write_all(&Sha1::digest(&index))?;
    Ok(())
}

/// "Full storage T3": the Heavy Duty storage passive (materials + parts) also gets the T3 bonus rows of the
/// Firesafe (ammo + fuel) and Refrigerated (food + meds) passives. Inputs are the three cooked passive assets.
pub fn storage_t3_all(heavy: &[u8], fire: &[u8], refr: &[u8]) -> R<Vec<u8>> {
    let want = [
        (fire, "storagemax_ammo_t3_bonus"),
        (fire, "storagemax_fuel_t3_bonus"),
        (refr, "storagemax_food_t3_bonus"),
        (refr, "storagemax_meds_t3_bonus"),
    ];
    let mut ents = vec![];
    for (src, n) in want {
        ents.push(names::name_entry(src, n)?.ok_or(format!("name {n} not in source"))?);
    }
    let (d, first) = names::add_names(heavy, &ents)?;
    names::grow_name_array(
        &d,
        "CommunityBuffLevels",
        "CommunityBuffs",
        &(first..first + ents.len()).collect::<Vec<_>>(),
    )
}
