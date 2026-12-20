//! Add names to a cooked UE 4.13 package and grow a top-level array of FNames inside a struct array element.
//! Used by the "full storage T3" mod: one storage passive gets the buff rows of the other two.
use crate::{clone::summary, R};

fn rd(d: &[u8], o: usize) -> i32 {
    i32::from_le_bytes(d[o..o + 4].try_into().unwrap())
}
fn wr(d: &mut [u8], o: usize, v: i32) {
    d[o..o + 4].copy_from_slice(&v.to_le_bytes());
}
fn fstr_len(d: &[u8], o: usize) -> usize {
    let n = rd(d, o);
    4 + if n < 0 { (-n) as usize * 2 } else { n as usize }
}

/// Name table: (entry start, entry bytes len, text) for every name.
pub fn name_entries(d: &[u8]) -> R<Vec<(usize, usize, String)>> {
    let s = summary(d)?;
    let (n, mut p) = (rd(d, s.name_count) as usize, rd(d, s.name_off) as usize);
    let mut v = vec![];
    for _ in 0..n {
        let l = fstr_len(d, p);
        let t = String::from_utf8_lossy(&d[p + 4..p + l])
            .trim_end_matches('\0')
            .to_string();
        v.push((p, l + 4, t)); // + 4 bytes of hashes
        p += l + 4;
    }
    Ok(v)
}

/// Raw name entry (string + the two hashes) for `name`, copied as is so the hashes stay right.
pub fn name_entry(d: &[u8], name: &str) -> R<Option<Vec<u8>>> {
    Ok(name_entries(d)?
        .into_iter()
        .find(|e| e.2 == name)
        .map(|e| d[e.0..e.0 + e.1].to_vec()))
}

/// Append raw name entries after the name table. Fixes the summary offsets, export serial offsets, generations
/// and BulkDataStartOffset. Returns the new package and the index of the first added name.
pub fn add_names(d: &[u8], add: &[Vec<u8>]) -> R<(Vec<u8>, usize)> {
    let s = summary(d)?;
    let ents = name_entries(d)?;
    let old_n = ents.len();
    let at = ents.last().map(|e| e.0 + e.1).ok_or("no names")?;
    let blob: Vec<u8> = add.iter().flatten().cloned().collect();
    let delta = blob.len() as i32;
    let mut o = d[..at].to_vec();
    o.extend(&blob);
    o.extend(&d[at..]);
    let shift = |o: &mut Vec<u8>, f: usize| {
        let v = rd(o, f);
        if v > 0 && v as usize >= at {
            wr(o, f, v + delta);
        }
    };
    wr(&mut o, s.name_count, (old_n + add.len()) as i32);
    for f in [
        s.total_header,
        s.export_off,
        s.import_off,
        s.depends_off,
        s.sar_off,
        s.thumb_off,
        s.asset_reg,
        s.world_tile,
        s.name_count + 12,
    ] {
        shift(&mut o, f);
    }
    let bulk = i64::from_le_bytes(o[s.bulk..s.bulk + 8].try_into()?);
    if bulk > 0 && bulk as usize >= at {
        o[s.bulk..s.bulk + 8].copy_from_slice(&(bulk + delta as i64).to_le_bytes());
    }
    let (ec, eo) = (
        rd(&o, s.export_count) as usize,
        rd(&o, s.export_off) as usize,
    );
    for i in 0..ec {
        shift(&mut o, eo + 72 * i + 28);
    }
    for g in 0..rd(&o, s.gen_count) as usize {
        let f = s.gens + g * 8 + 4;
        if rd(&o, f) as usize == old_n {
            wr(&mut o, f, (old_n + add.len()) as i32);
        }
    }
    Ok((o, old_n))
}

/// Find the property tag (Name, Type) by name indices; must be unique in the file. Returns the tag start.
fn find_tag(d: &[u8], name: i32, ty: i32) -> R<usize> {
    let mut pat = name.to_le_bytes().to_vec();
    pat.extend(0i32.to_le_bytes());
    pat.extend(ty.to_le_bytes());
    pat.extend(0i32.to_le_bytes());
    let hits: Vec<usize> = d
        .windows(16)
        .enumerate()
        .filter(|(_, w)| *w == &pat[..])
        .map(|(i, _)| i)
        .collect();
    if hits.len() != 1 {
        return Err(format!("tag found {} times", hits.len()).into());
    }
    Ok(hits[0])
}

/// Append FNames to the NameProperty array `arr` that sits inside the single StructProperty `outer`
/// (e.g. BaseCommunityBuffs.Buffs of a CharacterSkillDefinition). Fixes both tag sizes, export SerialSize,
/// later export offsets and BulkDataStartOffset.
pub fn grow_struct_name_array(d: &[u8], outer: &str, arr: &str, add: &[usize]) -> R<Vec<u8>> {
    let s = summary(d)?;
    let names: Vec<String> = name_entries(d)?.into_iter().map(|e| e.2).collect();
    let ni = |n: &str| {
        names
            .iter()
            .position(|x| x == n)
            .map(|i| i as i32)
            .ok_or(format!("name {n} missing"))
    };
    let ot = find_tag(d, ni(outer)?, ni("StructProperty")?)?;
    // the array tag is searched only inside the outer struct value (other structs may have an array of the same name)
    let (lo, hi) = (ot + 49, ot + 49 + rd(d, ot + 16) as usize);
    let mut pat = ni(arr)?.to_le_bytes().to_vec();
    pat.extend(0i32.to_le_bytes());
    pat.extend(ni("ArrayProperty")?.to_le_bytes());
    pat.extend(0i32.to_le_bytes());
    let hits: Vec<usize> = d[lo..hi]
        .windows(16)
        .enumerate()
        .filter(|(_, w)| *w == &pat[..])
        .map(|(i, _)| lo + i)
        .collect();
    if hits.len() != 1 {
        return Err(format!("{arr} found {} times inside {outer}", hits.len()).into());
    }
    let at_ = hits[0];
    if ni("NameProperty")? != rd(d, at_ + 24) {
        return Err(format!("{arr} is not an array of names").into());
    }
    if d[at_ + 32] != 0 {
        return Err("array has a guid".into());
    }
    let avs = at_ + 33;
    let n = rd(d, avs) as usize;
    let ins = avs + 4 + 8 * n;
    let mut blob = vec![];
    for &i in add {
        blob.extend((i as i32).to_le_bytes());
        blob.extend(0i32.to_le_bytes());
    }
    let delta = blob.len() as i32;
    let mut o = d[..ins].to_vec();
    o.extend(&blob);
    o.extend(&d[ins..]);
    wr(&mut o, avs, (n + add.len()) as i32);
    for f in [at_ + 16, ot + 16] {
        let v = rd(&o, f);
        wr(&mut o, f, v + delta);
    }
    let (ec, eo) = (
        rd(&o, s.export_count) as usize,
        rd(&o, s.export_off) as usize,
    );
    let mut hit = false;
    for i in 0..ec {
        let e = eo + 72 * i;
        let (sz, off) = (rd(&o, e + 24) as usize, rd(&o, e + 28) as usize);
        if off <= ins && ins <= off + sz {
            wr(&mut o, e + 24, sz as i32 + delta);
            hit = true;
        } else if off > ins {
            wr(&mut o, e + 28, off as i32 + delta);
        }
    }
    if !hit {
        return Err("no export holds the array".into());
    }
    let bulk = i64::from_le_bytes(o[s.bulk..s.bulk + 8].try_into()?);
    if bulk as usize >= ins {
        o[s.bulk..s.bulk + 8].copy_from_slice(&(bulk + delta as i64).to_le_bytes());
    }
    Ok(o)
}

/// Set the knowledges of a skill definition: BaseCommunityBuffs.Buffs keeps its non-"Knowledge*" rows and gets
/// `knowledges` instead of its old Knowledge rows. Missing names are copied from `src` (e.g. CommunityStatBuffsData).
pub fn set_knowledges(def: &[u8], src: &[u8], knowledges: &[&str]) -> R<Vec<u8>> {
    let mut d = def.to_vec();
    let mut add = vec![];
    let have: Vec<String> = name_entries(&d)?.into_iter().map(|e| e.2).collect();
    for k in knowledges {
        if !have.iter().any(|h| h == k) {
            add.push(name_entry(src, k)?.ok_or(format!("name {k} not in source"))?);
        }
    }
    if !add.is_empty() {
        d = add_names(&d, &add)?.0;
    }
    let s = summary(&d)?;
    let names: Vec<String> = name_entries(&d)?.into_iter().map(|e| e.2).collect();
    let ni = |n: &str| {
        names
            .iter()
            .position(|x| x == n)
            .map(|i| i as i32)
            .ok_or(format!("name {n} missing"))
    };
    let ot = find_tag(&d, ni("BaseCommunityBuffs")?, ni("StructProperty")?)?;
    let (lo, hi) = (ot + 49, ot + 49 + rd(&d, ot + 16) as usize);
    let mut pat = ni("Buffs")?.to_le_bytes().to_vec();
    pat.extend(0i32.to_le_bytes());
    pat.extend(ni("ArrayProperty")?.to_le_bytes());
    pat.extend(0i32.to_le_bytes());
    let hits: Vec<usize> = d[lo..hi]
        .windows(16)
        .enumerate()
        .filter(|(_, w)| *w == &pat[..])
        .map(|(i, _)| lo + i)
        .collect();
    if hits.len() != 1 {
        return Err(format!("Buffs found {} times", hits.len()).into());
    }
    let at_ = hits[0];
    if ni("NameProperty")? != rd(&d, at_ + 24) || d[at_ + 32] != 0 {
        return Err("Buffs is not a plain name array".into());
    }
    let avs = at_ + 33;
    let n = rd(&d, avs) as usize;
    let old_end = avs + 4 + 8 * n;
    let mut rows: Vec<(i32, i32)> = (0..n)
        .map(|i| (rd(&d, avs + 4 + 8 * i), rd(&d, avs + 8 + 8 * i)))
        .filter(|(ix, _)| !names[*ix as usize].starts_with("Knowledge"))
        .collect();
    for k in knowledges {
        rows.push((ni(k)?, 0));
    }
    let mut blob = (rows.len() as i32).to_le_bytes().to_vec();
    for (a, b) in &rows {
        blob.extend(a.to_le_bytes());
        blob.extend(b.to_le_bytes());
    }
    let delta = blob.len() as i32 - (old_end - avs) as i32;
    let mut o = d[..avs].to_vec();
    o.extend(&blob);
    o.extend(&d[old_end..]);
    for f in [at_ + 16, ot + 16] {
        let v = rd(&o, f);
        wr(&mut o, f, v + delta);
    }
    let (ec, eo) = (
        rd(&o, s.export_count) as usize,
        rd(&o, s.export_off) as usize,
    );
    let mut hit = false;
    for i in 0..ec {
        let e = eo + 72 * i;
        let (sz, off) = (rd(&o, e + 24) as usize, rd(&o, e + 28) as usize);
        if off <= avs && avs < off + sz {
            wr(&mut o, e + 24, sz as i32 + delta);
            hit = true;
        } else if off > avs {
            wr(&mut o, e + 28, off as i32 + delta);
        }
    }
    if !hit {
        return Err("no export holds the array".into());
    }
    let bulk = i64::from_le_bytes(o[s.bulk..s.bulk + 8].try_into()?);
    if bulk as usize > avs {
        o[s.bulk..s.bulk + 8].copy_from_slice(&(bulk + delta as i64).to_le_bytes());
    }
    Ok(o)
}

/// Skill definition gets one more knowledge (name row, e.g. "KnowledgeEngineering") taken from `src` (a definition
/// that has it), appended to BaseCommunityBuffs.Buffs.
pub fn add_knowledge(def: &[u8], src: &[u8], knowledge: &str) -> R<Vec<u8>> {
    let have = name_entries(def)?
        .into_iter()
        .position(|e| e.2 == knowledge);
    let (d, idx) = match have {
        Some(i) => (def.to_vec(), i),
        None => add_names(
            def,
            &[name_entry(src, knowledge)?.ok_or(format!("name {knowledge} not in source"))?],
        )?,
    };
    grow_struct_name_array(&d, "BaseCommunityBuffs", "Buffs", &[idx])
}

/// Append FNames (name indices, number 0) to the NameProperty array `arr`, which sits inside the struct array
/// `outer` (one element). Fixes both tag sizes, the inner struct tag size, the export SerialSize, later export
/// offsets and BulkDataStartOffset.
pub fn grow_name_array(d: &[u8], outer: &str, arr: &str, add: &[usize]) -> R<Vec<u8>> {
    let s = summary(d)?;
    let names: Vec<String> = name_entries(d)?.into_iter().map(|e| e.2).collect();
    let ni = |n: &str| {
        names
            .iter()
            .position(|x| x == n)
            .map(|i| i as i32)
            .ok_or(format!("name {n} missing"))
    };
    let ap = ni("ArrayProperty")?;
    let ot = find_tag(d, ni(outer)?, ap)?;
    let at_ = find_tag(d, ni(arr)?, ap)?;
    if d[ot + 32] != 0 || d[at_ + 32] != 0 {
        return Err("outer array has a guid".into());
    }
    let ovs = ot + 33; // value start: tag 24 + inner type 8 + guid flag 1
    if rd(d, ovs) != 1 {
        return Err(format!("{outer} has {} elements, want 1", rd(d, ovs)).into());
    }
    let itag = ovs + 4; // inner struct tag
    let avs = at_ + 33;
    let n = rd(d, avs) as usize;
    let ins = avs + 4 + 8 * n;
    let mut blob = vec![];
    for &i in add {
        blob.extend((i as i32).to_le_bytes());
        blob.extend(0i32.to_le_bytes());
    }
    let delta = blob.len() as i32;
    let mut o = d[..ins].to_vec();
    o.extend(&blob);
    o.extend(&d[ins..]);
    wr(&mut o, avs, (n + add.len()) as i32);
    for f in [at_ + 16, ot + 16, itag + 16] {
        let v = rd(&o, f);
        wr(&mut o, f, v + delta);
    }
    let (ec, eo) = (
        rd(&o, s.export_count) as usize,
        rd(&o, s.export_off) as usize,
    );
    let mut hit = false;
    for i in 0..ec {
        let e = eo + 72 * i;
        let (sz, off) = (rd(&o, e + 24) as usize, rd(&o, e + 28) as usize);
        if off <= ins && ins <= off + sz {
            wr(&mut o, e + 24, sz as i32 + delta);
            hit = true;
        } else if off > ins {
            wr(&mut o, e + 28, off as i32 + delta);
        }
    }
    if !hit {
        return Err("no export holds the array".into());
    }
    let bulk = i64::from_le_bytes(o[s.bulk..s.bulk + 8].try_into()?);
    if bulk as usize >= ins {
        o[s.bulk..s.bulk + 8].copy_from_slice(&(bulk + delta as i64).to_le_bytes());
    }
    Ok(o)
}
