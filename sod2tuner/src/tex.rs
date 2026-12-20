//! Texture2D uasset (UE 4.13, cooked) -> RGBA. Reads FTexturePlatformData after the "PF_..." pixel format string
//! and decodes the first mip that is stored inside the .uasset (UI icons are inline).

pub struct Img { pub w: usize, pub h: usize, pub rgba: Vec<u8> }

fn i32at(d: &[u8], o: usize) -> Option<i32> { Some(i32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?)) }

pub fn decode(d: &[u8]) -> Result<Img, String> {
    // pixel format FString "PF_xxx\0"; length i32 is right before it
    let pf = d.windows(3).rposition(|w| w == b"PF_").ok_or("no pixel format")?;
    let len = i32at(d, pf - 4).ok_or("eof")? as usize;
    let fmt = String::from_utf8_lossy(&d[pf..pf + len - 1]).into_owned();
    let mut p = pf + len;
    p += 4; // first mip
    let nmips = i32at(d, p).ok_or("eof")?;
    p += 4;
    for _ in 0..nmips {
        p += 4; // bCooked
        let flags = i32at(d, p).ok_or("eof")? as u32;
        let count = i32at(d, p + 4).ok_or("eof")? as usize;
        let size = i32at(d, p + 8).ok_or("eof")? as usize;
        let off = i32at(d, p + 12).ok_or("eof")? as usize;
        p += 20;
        let inline = flags & 0x100 == 0 && size > 0 && off + size <= d.len();
        let data_end = if flags & 0x100 == 0 { p + size } else { p };
        let w = i32at(d, data_end).ok_or("eof")? as usize;
        let h = i32at(d, data_end + 4).ok_or("eof")? as usize;
        if inline && count > 0 {
            let src = &d[off..off + size];
            return to_rgba(&fmt, src, w, h);
        }
        p = data_end + 8;
    }
    Err("no inline mip".into())
}

fn to_rgba(fmt: &str, src: &[u8], w: usize, h: usize) -> Result<Img, String> {
    let mut px = vec![0u32; w * h];
    use texture2ddecoder as t;
    let r = match fmt {
        "PF_DXT1" => t::decode_bc1(src, w, h, &mut px),
        "PF_DXT3" => t::decode_bc2(src, w, h, &mut px),
        "PF_DXT5" => t::decode_bc3(src, w, h, &mut px),
        "PF_BC4" => t::decode_bc4(src, w, h, &mut px),
        "PF_BC5" => t::decode_bc5(src, w, h, &mut px),
        "PF_BC7" => t::decode_bc7(src, w, h, &mut px),
        "PF_B8G8R8A8" => {
            for (i, c) in src.chunks_exact(4).take(w * h).enumerate() { px[i] = u32::from_le_bytes([c[0], c[1], c[2], c[3]]); }
            Ok(())
        }
        "PF_G8" => {
            for (i, &g) in src.iter().take(w * h).enumerate() { px[i] = u32::from_le_bytes([g, g, g, 255]); }
            Ok(())
        }
        _ => return Err(format!("format {fmt} not supported")),
    };
    r.map_err(|e| e.to_string())?;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for v in px { let [b, g, r, a] = v.to_le_bytes(); rgba.extend_from_slice(&[r, g, b, a]); }
    Ok(Img { w, h, rgba })
}
