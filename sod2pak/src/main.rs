//! sod2pak ls <pak>... | x <outdir> <sub1,sub2> <pak>... | dump <uasset>... | repack <pak> <out.pak> | pack <out.pak> <root>
use sod2pak::{index, read, uasset, R};
use std::{
    env,
    fs::{self, File},
    path::Path,
};
fn main() -> R<()> {
    let a: Vec<String> = env::args().skip(1).collect();
    match a[0].as_str() {
        "dump" => dump(&a),
        "roundtrip" => roundtrip(&a),
        "exports" => exports(&a),
        "clone" => clone(&a),
        "basemenu" => basemenu(&a),
        "iggyfind" => iggyfind(&a),
        "iggycx" => iggycx(&a),
        "storage3" => storage3(&a),
        "grow" => grow(&a),
        "repack" => repack(&a),
        "pack" => pack(&a),
        _ => list_or_extract(&a),
    }
}

fn dump(a: &[String]) -> R<()> {
    uasset::GUIDS.with(|k| k.set(std::env::var("SOD2_GUIDS").is_ok()));
    for p in &a[1..] {
        let d = fs::read(p)?;
        println!("== {}", Path::new(p).file_stem().unwrap().to_string_lossy());
        match uasset::parse(&d) {
            Ok(v) => {
                for x in v {
                    println!("  {x}");
                }
            }
            Err(e) => println!("  ERROR {e}"),
        }
    }
    Ok(())
}

/// roundtrip <uasset>...: every export with tagged props is read into a tree and written back; must be byte-equal
fn roundtrip(a: &[String]) -> R<()> {
    for p in &a[1..] {
        let d = fs::read(p)?;
        let mut k = sod2pak::props::Pkg::new(&d);
        let r = sod2pak::props::Reader::new(&d)?;
        let mut n = 0;
        for (_, _, off, _) in k.exports()? {
            if let Ok((t, end)) = r.props(off) {
                k.write_export(off, end, &t)?;
                n += 1;
            }
        }
        println!(
            "{} {} exports {}",
            if k.d == d { "OK  " } else { "DIFF" },
            n,
            p
        );
    }
    Ok(())
}

fn exports(a: &[String]) -> R<()> {
    let d = fs::read(&a[1])?;
    let p = sod2pak::clone::Pkg::read(&d)?;
    println!("{}", sod2pak::clone::info(&d)?);
    print!("{}", p.list());
    Ok(())
}

/// clone <in.umap> <out.umap> <ActorName> <newNum> <idNum> <dx> <dy> <dz>
fn clone(a: &[String]) -> R<()> {
    let d = fs::read(&a[1])?;
    let (_, l, _) = sod2pak::clone::actor_info(&d, &a[3])?;
    let dv: [f32; 3] = [a[6].parse()?, a[7].parse()?, a[8].parse()?];
    let o = sod2pak::clone::clone_actor(
        &d,
        &a[3],
        a[4].parse()?,
        a[5].parse()?,
        [l[0] + dv[0], l[1] + dv[1], l[2] + dv[2]],
        None,
    )?;
    fs::write(&a[2], o)?;
    Ok(())
}

/// basemenu <base_layouts.uasset> <out> <slots.txt: UIName S|L X Y> [new=src ...]
fn basemenu(a: &[String]) -> R<()> {
    let d = fs::read(&a[1])?;
    let slots = fs::read_to_string(&a[3])?
        .lines()
        .filter_map(|l| {
            let w: Vec<&str> = l.split_whitespace().collect();
            (w.len() == 4).then(|| {
                (
                    w[0].to_string(),
                    w[1] == "L",
                    w[2].parse().unwrap_or(0.0),
                    w[3].parse().unwrap_or(0.0),
                )
            })
        })
        .collect();
    let new = a[4..]
        .iter()
        .filter_map(|x| {
            x.split_once('=')
                .map(|(n, s)| (n.to_string(), s.to_string()))
        })
        .collect();
    let (o, log) = sod2pak::iggy::patch_base_layouts(
        &d,
        &[sod2pak::iggy::BaseMenu {
            slots,
            new,
            boxes: vec![],
        }],
    )?;
    eprint!("{log}");
    fs::write(&a[2], o)?;
    Ok(())
}

/// iggyfind <base_layouts.uasset> <a> : places whose matrix a is near the value
fn iggyfind(a: &[String]) -> R<()> {
    let d = fs::read(&a[1])?;
    let g = sod2pak::iggy::Iggy::load(
        d[631..631 + u32::from_le_bytes(d[615..619].try_into()?) as usize].to_vec(),
    )?;
    let v: f32 = a[2].parse()?;
    for c in g.all_places() {
        if (g.f32at(c + 16) - v).abs() < 1e-4 {
            println!(
                "{c} flags {:02x} depth {} char {:?} m {} {} {} {} {} {}",
                g.u8at(c + 9),
                g.u16at(c + 40),
                g.target(c + 48),
                g.f32at(c + 16),
                g.f32at(c + 20),
                g.f32at(c + 24),
                g.f32at(c + 28),
                g.f32at(c + 32),
                g.f32at(c + 36)
            );
        }
    }
    Ok(())
}

fn iggycx(a: &[String]) -> R<()> {
    let d = fs::read(&a[1])?;
    let g = sod2pak::iggy::Iggy::load(
        d[631..631 + u32::from_le_bytes(d[615..619].try_into()?) as usize].to_vec(),
    )?;
    let mut k = 0;
    for c in g.all_places() {
        if g.u8at(c + 9) & 2 != 0 && k < 6 {
            k += 1;
            println!(
                "{c} flags {:02x} char {:?}",
                g.u8at(c + 9),
                g.target(c + 48)
            );
            println!("  {}", g.hex(c, 88));
            if let Some(t) = g.target(c + 72) {
                println!("  cx: {}", g.hex(t, 48));
            }
        }
    }
    Ok(())
}

/// storage3 <heavy> <firesafe> <refrigerated> <out>
fn storage3(a: &[String]) -> R<()> {
    let o = sod2pak::storage_t3_all(&fs::read(&a[1])?, &fs::read(&a[2])?, &fs::read(&a[3])?)?;
    fs::write(&a[4], o)?;
    Ok(())
}

/// grow <in> <out> <ArrayProp> <srcIdx> <count>
fn grow(a: &[String]) -> R<()> {
    let d = fs::read(&a[1])?;
    let o = uasset::grow_array(&d, &a[3], a[4].parse()?, a[5].parse()?, 0xd1)?;
    fs::write(&a[2], o)?;
    Ok(())
}

/// round-trip test: read every entry, write a new pak
fn repack(a: &[String]) -> R<()> {
    let mut f = File::open(&a[1])?;
    let (_, es) = index(&mut f)?;
    let mut v = Vec::new();
    for e in &es {
        v.push((e.name.clone(), read(&mut f, e)?));
    }
    sod2pak::write_pak(Path::new(&a[2]), &v)?;
    Ok(())
}

/// pack <out.pak> <root>: every file under root, name = path relative to root
fn pack(a: &[String]) -> R<()> {
    fn walk(d: &Path, root: &Path, v: &mut Vec<(String, Vec<u8>)>) -> R<()> {
        for e in fs::read_dir(d)? {
            let p = e?.path();
            if p.is_dir() {
                walk(&p, root, v)?;
                continue;
            }
            let n = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            v.push((n, fs::read(&p)?));
        }
        Ok(())
    }
    let mut v = Vec::new();
    walk(Path::new(&a[2]), Path::new(&a[2]), &mut v)?;
    v.sort_by(|x, y| x.0.cmp(&y.0));
    for (n, d) in &v {
        println!("{n}\t{}", d.len());
    }
    sod2pak::write_pak(Path::new(&a[1]), &v)?;
    Ok(())
}

/// ls <pak>... | x <outdir> <sub1,sub2> <pak>...
fn list_or_extract(a: &[String]) -> R<()> {
    let extract = a[0] == "x";
    for p in if extract { &a[3..] } else { &a[1..] } {
        let mut f = File::open(p)?;
        let (ver, es) = match index(&mut f) {
            Ok(v) => v,
            Err(err) => {
                eprintln!("skip {p}: {err}");
                continue;
            }
        };
        if !extract {
            println!("== {p} V{ver}");
        }
        for e in es {
            if !extract {
                println!("{}\t{}\t{}", e.name, e.usize_, e.comp);
                continue;
            }
            if !a[2].split(',').any(|s| e.name.contains(s)) {
                continue;
            }
            let out = Path::new(&a[1]).join(&e.name);
            fs::create_dir_all(out.parent().unwrap())?;
            fs::write(out, read(&mut f, &e)?)?;
        }
    }
    Ok(())
}
