//! The dialogue box's glossary hint (the triangle button's label) in Chinese.
//!
//! The Chinese translation patch (1.7 and 1.8) leaves it in Japanese (字引き): it is a picture in
//! 2d_cf_menu.dds, inside bin/csepar/cse.par, that the patch ships as it is on the disc. The label's
//! own texture blocks (cn_menu_label.bin, drawn by tools/make_menu_label.py) are written over that
//! picture in translation-cn/, the player's own copy, before the game starts. Only the expected
//! picture is changed: a later patch that translates it is left alone.

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;

const LABEL: &[u8] = include_bytes!("cn_menu_label.bin");
const PICTURE: &str = "2d_cf_menu.dds";

#[derive(PartialEq, Debug)]
pub enum Done {
    /// written now
    Applied,
    /// it was written before
    Already,
    /// another picture (a patch with its own): left as it is
    NotNeeded,
}

fn u32le(d: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_le_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize)
}
fn u32be(d: &[u8], o: usize) -> Option<usize> {
    Some(u32::from_be_bytes(d.get(o..o + 4)?.try_into().ok()?) as usize)
}

/// The picture's SHA-1 before the change, and the (offset, bytes) to write.
fn label() -> Option<(String, Vec<(usize, &'static [u8])>)> {
    if LABEL.get(..6)? != b"KZLB1\0" {
        return None;
    }
    let n = u16::from_le_bytes(LABEL.get(6..8)?.try_into().ok()?);
    let sha = LABEL.get(8..28)?.iter().map(|b| format!("{b:02x}")).collect();
    let (mut o, mut runs) = (28, vec![]);
    for _ in 0..n {
        let (at, len) = (u32le(LABEL, o)?, u32le(LABEL, o + 4)?);
        runs.push((at, LABEL.get(o + 8..o + 8 + len)?));
        o += 8 + len;
    }
    Some((sha, runs))
}

/// SLLZ (version 1), the archive's compression.
fn unpack(d: &[u8]) -> Option<Vec<u8>> {
    if d.get(..4)? != b"SLLZ" || *d.get(5)? != 1 {
        return None;
    }
    // byte 4: 1 = big endian; the disc's archives hold little-endian ones too
    let be = *d.get(4)? == 1;
    let size = if be { u32be(d, 8)? } else { u32le(d, 8)? };
    if size > 64 << 20 {
        return None;
    }
    let start = [*d.get(6)?, *d.get(7)?];
    let mut p = (if be { u16::from_be_bytes(start) } else { u16::from_le_bytes(start) }) as usize;
    let mut out = Vec::with_capacity(size);
    let (mut flags, mut left) = (*d.get(p)?, 8);
    p += 1;
    while out.len() < size {
        let copy = flags & 0x80 != 0;
        flags <<= 1;
        left -= 1;
        if left == 0 {
            flags = *d.get(p)?;
            p += 1;
            left = 8;
        }
        if copy {
            let v = u16::from_le_bytes([*d.get(p)?, *d.get(p + 1)?]) as usize;
            p += 2;
            let from = out.len().checked_sub(1 + (v >> 4))?;
            for k in 0..3 + (v & 15) {
                out.push(out[from + k]);
            }
        } else {
            out.push(*d.get(p)?);
            p += 1;
        }
    }
    out.truncate(size);
    Some(out)
}

fn sha1(d: &[u8]) -> String {
    sha1_smol::Sha1::from(d).digest().to_string()
}

/// `cn`: the translation-cn folder.
pub fn apply(cn: &Path) -> Result<Done, String> {
    let par = cn.join("USRDIR/bin/csepar/cse.par");
    let err = |e: std::io::Error| format!("{}: {e}", par.display());
    let bad = || format!("{}: not the expected archive", par.display());
    if !par.is_file() {
        return Ok(Done::NotNeeded);
    }
    let mut f = fs::File::open(&par).map_err(err)?;
    let mut head = vec![0u8; 32];
    f.read_exact(&mut head).map_err(err)?;
    if &head[..4] != b"PARC" || head[5] != 1 {
        return Err(bad());
    }
    let (dirs, files, table) =
        (u32be(&head, 16).ok_or_else(bad)?, u32be(&head, 24).ok_or_else(bad)?, u32be(&head, 28).ok_or_else(bad)?);
    if dirs > 65536 || files > 65536 || table > 64 << 20 {
        return Err(bad());
    }
    let mut index = vec![0u8; table + files * 32];
    f.seek(SeekFrom::Start(0)).map_err(err)?;
    f.read_exact(&mut index).map_err(err)?;
    let name = |i: usize| index.get(32 + (dirs + i) * 64..32 + (dirs + i + 1) * 64);
    let Some(i) = (0..files).find(|&i| {
        name(i).is_some_and(|n| n.split(|&b| b == 0).next() == Some(PICTURE.as_bytes()))
    }) else {
        return Ok(Done::NotNeeded);
    };
    let e = table + i * 32;
    let packed = index[e] & 0x80 != 0;
    let (len, at) = (u32be(&index, e + 8).ok_or_else(bad)?, u32be(&index, e + 12).ok_or_else(bad)?);
    if len > 64 << 20 {
        return Err(bad());
    }
    let mut pic = vec![0u8; len];
    f.seek(SeekFrom::Start(at as u64)).map_err(err)?;
    f.read_exact(&mut pic).map_err(err)?;
    drop(f);
    if packed {
        pic = unpack(&pic).ok_or_else(bad)?;
    }
    let (want, runs) = label().ok_or("the Chinese label in this launcher is damaged")?;
    if sha1(&pic) != want {
        let ours = runs.iter().all(|(o, b)| pic.get(*o..*o + b.len()) == Some(*b));
        return Ok(if ours { Done::Already } else { Done::NotNeeded });
    }
    for (o, b) in &runs {
        pic.get_mut(*o..*o + b.len()).ok_or_else(bad)?.copy_from_slice(b);
    }
    // a new file put in the old one's place: the old may be a hard link to the player's own patch folder
    let tmp = par.with_extension("par.new");
    let r = (|| -> std::io::Result<()> {
        fs::copy(&par, &tmp)?;
        let mut o = fs::OpenOptions::new().write(true).open(&tmp)?;
        let end = o.seek(SeekFrom::End(0))?;
        let new_at = end.div_ceil(2048) * 2048;
        o.write_all(&vec![0u8; (new_at - end) as usize])?;
        o.write_all(&pic)?;
        let pad = pic.len().div_ceil(2048) * 2048 - pic.len();
        o.write_all(&vec![0u8; pad])?;
        // its entry: not compressed, the size twice, the new place
        let mut entry = vec![];
        for v in [0u32, pic.len() as u32, pic.len() as u32, new_at as u32] {
            entry.extend_from_slice(&v.to_be_bytes());
        }
        o.seek(SeekFrom::Start(e as u64))?;
        o.write_all(&entry)?;
        // the archive's own length, in its header (where the last file's data ends)
        o.seek(SeekFrom::Start(12))?;
        o.write_all(&((new_at + pic.len() as u64) as u32).to_be_bytes())?;
        o.sync_all()?;
        drop(o);
        fs::rename(&tmp, &par)
    })();
    if let Err(e) = r {
        let _ = fs::remove_file(&tmp);
        return Err(err(e));
    }
    Ok(Done::Applied)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_file_is_whole() {
        let (sha, runs) = label().unwrap();
        assert_eq!(sha.len(), 40);
        assert!(!runs.is_empty());
        assert_eq!(28 + runs.iter().map(|(_, b)| 8 + b.len()).sum::<usize>(), LABEL.len());
    }

    /// KZ_TEST_CSE=<the Chinese patch's cse.par> KZ_TEST_DIR=<scratch dir>
    #[test]
    fn applied_once_and_not_through_a_link() {
        let (Ok(src), Ok(t)) = (std::env::var("KZ_TEST_CSE"), std::env::var("KZ_TEST_DIR")) else { return };
        let t = Path::new(&t).join("label");
        let _ = fs::remove_dir_all(&t);
        let d = t.join("USRDIR/bin/csepar");
        fs::create_dir_all(&d).unwrap();
        fs::copy(&src, t.join("mine.par")).unwrap();
        fs::hard_link(t.join("mine.par"), d.join("cse.par")).unwrap();
        assert_eq!(apply(&t).unwrap(), Done::Applied);
        let once = fs::read(d.join("cse.par")).unwrap();
        assert_eq!(apply(&t).unwrap(), Done::Already);
        assert!(fs::read(d.join("cse.par")).unwrap() == once);
        assert!(fs::read(t.join("mine.par")).unwrap() == fs::read(&src).unwrap(), "written through the link");
        assert_eq!(apply(&t.join("none")).unwrap(), Done::NotNeeded);
        fs::remove_file(t.join("mine.par")).unwrap();
    }
}
