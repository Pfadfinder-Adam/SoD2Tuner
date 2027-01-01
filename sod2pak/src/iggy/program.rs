//! Fixup programs of an Iggy file: small step codes that tell where the main block has pointers and numbers.
use crate::R;

/// Bytes of a field.
pub(super) fn kind_size(kind: u8) -> R<usize> {
    Ok(match kind {
        2 | 6 | 8..=11 => 8,
        3 | 12..=15 => 1,
        4 => 2,
        5 => 4,
        _ => return Err(format!("iggy: unknown field kind {kind}").into()),
    })
}

/// A structure of the fixup program: its size and its fields (offset, kind).
struct Layout {
    size: usize,
    fields: Vec<(u8, u8)>,
}

/// The fields a program names, in reading order, and the place where it ends. `limit` = size of the main block.
pub(super) fn fields_of(code: &[u8], limit: usize) -> R<(Vec<(i64, u8)>, usize)> {
    let mut p = Program {
        code,
        limit,
        cursor: 0,
        found: vec![],
    };
    let count = p.byte()?;
    let types = (0..count).map(|_| p.layout()).collect::<R<Vec<Layout>>>()?;
    while !p.code.is_empty() {
        p.step(&types)?;
    }
    Ok((p.found, p.cursor))
}

/// One fixup program while it runs: the cursor walks over the main block and leaves the fields behind it.
struct Program<'a> {
    code: &'a [u8],
    limit: usize,
    cursor: usize,
    found: Vec<(i64, u8)>,
}

impl Program<'_> {
    fn byte(&mut self) -> R<u8> {
        let (first, rest) = self
            .code
            .split_first()
            .ok_or("iggy: the fixup program is cut off")?;
        self.code = rest;
        Ok(*first)
    }

    fn long(&mut self) -> R<u32> {
        let b = [self.byte()?, self.byte()?, self.byte()?, self.byte()?];
        Ok(u32::from_le_bytes(b))
    }

    fn layout(&mut self) -> R<Layout> {
        let size = self.byte()? as usize;
        let count = self.byte()?;
        let fields = (0..count)
            .map(|_| Ok((self.byte()?, self.byte()?)))
            .collect::<R<_>>()?;
        Ok(Layout { size, fields })
    }

    fn step(&mut self, types: &[Layout]) -> R<()> {
        let step = self.byte()?;
        match step {
            0x00..=0x7F => self.object(types, step)?,
            0x80..=0xBF => {
                let kind = self.byte()?;
                for _ in 0..step - 0x7F {
                    self.object(types, kind)?;
                }
            }
            0xC0..=0xCF => self.skip(2 * (step as usize - 0xBF))?,
            0xD2 | 0xD4 | 0xD5 | 0xD6 => {
                for _ in 0..=self.byte()? {
                    self.field(0, step & 0x0F)?;
                    self.skip(kind_size(step & 0x0F)?)?;
                }
            }
            0xFC => {
                self.byte()?;
            }
            0xFD => {
                let once = self.layout()?;
                self.put_down(&once)?;
            }
            0xFE => {
                let n = self.byte()? as usize;
                self.skip(n + 1)?;
            }
            0xFF => {
                let n = self.long()? as usize;
                self.skip(n)?;
            }
            _ => return Err(format!("iggy: unknown fixup step {step:02X}").into()),
        }
        Ok(())
    }

    fn object(&mut self, types: &[Layout], kind: u8) -> R<()> {
        self.put_down(
            types
                .get(kind as usize)
                .ok_or("iggy: unknown type in the fixup program")?,
        )
    }

    /// One structure at the cursor; the cursor goes behind it.
    fn put_down(&mut self, layout: &Layout) -> R<()> {
        for (offset, kind) in &layout.fields {
            self.field(*offset as usize, *kind)?;
        }
        self.skip(layout.size)
    }

    fn field(&mut self, offset: usize, kind: u8) -> R<()> {
        let at = self.cursor + offset;
        if at + kind_size(kind)? > self.limit {
            return Err("iggy: a fixup field is outside the main block".into());
        }
        self.found.push((at as i64, kind));
        Ok(())
    }

    fn skip(&mut self, n: usize) -> R<()> {
        self.cursor += n;
        if self.cursor > self.limit {
            return Err("iggy: the fixup program leaves the main block".into());
        }
        Ok(())
    }
}

// ---- the steps for new fields

/// Program steps for `fields` (sorted) from the place `from` up to `end`.
pub(super) fn write_steps(fields: &[(i64, u8)], from: usize, end: usize) -> R<Vec<u8>> {
    let mut out = vec![];
    let mut cursor = from;
    for (at, kind) in fields {
        let (at, size) = (*at as usize, kind_size(*kind)?);
        if at < cursor || at + size > end {
            return Err(format!("iggy: new field at {at} does not fit").into());
        }
        write_skip(&mut out, at - cursor)?;
        out.extend([0xFD, size as u8, 1, 0, *kind]);
        cursor = at + size;
    }
    write_skip(&mut out, end - cursor)?;
    Ok(out)
}

fn write_skip(out: &mut Vec<u8>, n: usize) -> R<()> {
    match n {
        0 => {}
        2..=32 if n.is_multiple_of(2) => out.push(0xBF + (n / 2) as u8),
        1..=256 => out.extend([0xFE, (n - 1) as u8]),
        _ => {
            out.push(0xFF);
            out.extend(u32::try_from(n)?.to_le_bytes());
        }
    }
    Ok(())
}
