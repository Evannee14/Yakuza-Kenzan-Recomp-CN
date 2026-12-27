//! Game installer: the player's own disc dump (an ISO or an extracted folder) becomes `game/`, as
//! on the disc, and the community English translation (optional: without it the game is the
//! Japanese original) becomes `translation/` beside it -- a layer the engine reads over the game
//! (lang.rs). The translation's executable is checked against the one the port was recompiled from.
//!
//! Steps: free-space check -> the disc's PS3_GAME (7-Zip reads the ISO's UDF tree: right names,
//! multi-extent files whole) -> the patch's USRDIR and PARAM.SFO into translation/ -> "EBOOT RPCS3.BIN"
//! (a fake-signed SELF: plain or zlib segments, no keys) unwrapped to EBOOT.elf -> SHA-1 check
//! -> only then the old game/ (and translation/) are moved aside (renamed, never deleted) and the
//! new ones put in place.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};

pub const EN_EBOOT_SHA1: &str = "61669b3de79f71dfcf6ff3e6c4441b3df3d9da43";
const NEED_BYTES: u64 = 23 * 1024 * 1024 * 1024; // the disc's 21 GB plus room for the patch

#[derive(Default)]
pub struct Progress {
    pub step: String,
    pub frac: f32,
    pub log: Vec<String>,
    pub done: bool,
    pub error: Option<String>,
}

pub type Shared = Arc<Mutex<Progress>>;

fn set(p: &Shared, step: &str, frac: f32) {
    if let Ok(mut g) = p.lock() {
        g.step = step.to_string();
        g.frac = frac;
        g.log.push(step.to_string());
    }
}

fn note(p: &Shared, line: String) {
    if let Ok(mut g) = p.lock() {
        g.log.push(line);
    }
}

fn frac(p: &Shared, f: f32) {
    if let Ok(mut g) = p.lock() {
        g.frac = f;
    }
}

/// 7-Zip's command-line program, from PATH.
pub fn seven_zip() -> Result<String, String> {
    // Windows: the 7-Zip shipped in engine/ (7z.exe + 7z.dll), then an installed one
    #[cfg(windows)]
    {
        let mut c = vec![];
        if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
            c.push(d.join("engine").join("7z.exe"));
        }
        for v in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
            if let Ok(pf) = std::env::var(v) {
                c.push(std::path::PathBuf::from(pf).join("7-Zip").join("7z.exe"));
            }
        }
        if let Some(f) = c.into_iter().find(|f| f.is_file()) {
            return Ok(f.display().to_string());
        }
    }
    for c in ["7zz", "7z", "7za"] {
        if Command::new(c).arg("i").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok() {
            return Ok(c.to_string());
        }
    }
    Err(if cfg!(windows) { "7-Zip not found (engine\\7z.exe). Install 7-Zip from 7-zip.org.".into() }
        else { "7-Zip not found (7zz/7z). Start the launcher through launcher.sh.".into() })
}

/// Runs 7-Zip, mapping its percentage output onto [lo, hi] of the overall bar.
pub(crate) fn run_7z(p: &Shared, args: &[&std::ffi::OsStr], lo: f32, hi: f32) -> Result<(), String> {
    let exe = seven_zip()?;
    let mut child = Command::new(&exe)
        .args(args)
        .args(["-y", "-bsp1", "-bso0", "-bse1"])
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("could not run {exe}: {e}"))?;
    let out = child.stdout.take().ok_or("no output from 7-Zip")?;
    // -bsp1 redraws its progress with backspaces/CR: split on those as well
    let mut r = BufReader::new(out);
    let mut buf = Vec::new();
    let mut tail = String::new();
    loop {
        buf.clear();
        let n = r.read_until(b'\r', &mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        let s = String::from_utf8_lossy(&buf).replace('\u{8}', " ");
        for piece in s.split(['\r', '\n']) {
            let t = piece.trim();
            if let Some(pct) = t.split('%').next().and_then(|x| x.trim().parse::<f32>().ok()) {
                frac(p, lo + (hi - lo) * (pct / 100.0).clamp(0.0, 1.0));
            } else if t.contains("ERROR") || t.contains("Error") {
                tail = t.to_string();
            }
        }
    }
    let st = child.wait().map_err(|e| e.to_string())?;
    // A PS3 disc's UDF has headers 7-Zip calls "Headers Error" (exit 2) while it still
    // extracts every file whole (checked byte for byte against a working install). The
    // checks after the extraction (EBOOT.BIN, PARAM.SFO, the executable's SHA-1) judge it.
    let headers_only = st.code() == Some(2) && tail.contains("Headers Error");
    if headers_only {
        note(p, "7-Zip warning: \"Headers Error\" (normal for PS3 discs).".into());
    } else if !st.success() {
        return Err(format!("7-Zip failed ({st}). {tail}"));
    }
    frac(p, hi);
    Ok(())
}

/// Hard-links (same disk) or copies a tree; used for an already-extracted disc folder.
pub(crate) fn link_or_copy(src: &Path, dst: &Path) -> Result<(), String> {
    fs::create_dir_all(dst).map_err(|e| format!("{}: {e}", dst.display()))?;
    for e in fs::read_dir(src).map_err(|e| format!("{}: {e}", src.display()))? {
        let e = e.map_err(|e| e.to_string())?;
        let s = e.path();
        let d = dst.join(e.file_name());
        if s.is_dir() {
            link_or_copy(&s, &d)?;
        } else if fs::hard_link(&s, &d).is_err() {
            fs::copy(&s, &d).map_err(|e| format!("{}: {e}", s.display()))?;
        }
    }
    Ok(())
}

/// The folder holding the patch's USRDIR and PARAM.SFO (the archive may wrap them in a folder).
fn find_patch_root(dir: &Path, depth: u32) -> Option<PathBuf> {
    if dir.join("USRDIR").is_dir() && dir.join("PARAM.SFO").is_file() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    for e in fs::read_dir(dir).ok()?.flatten() {
        if e.path().is_dir() {
            if let Some(r) = find_patch_root(&e.path(), depth - 1) {
                return Some(r);
            }
        }
    }
    None
}

fn be32(d: &[u8], o: usize) -> Result<u32, String> {
    d.get(o..o + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]])).ok_or("truncated SELF".into())
}
fn be64(d: &[u8], o: usize) -> Result<u64, String> {
    d.get(o..o + 8)
        .map(|b| u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
        .ok_or("truncated SELF".into())
}
fn be16(d: &[u8], o: usize) -> Result<u16, String> {
    d.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]])).ok_or("truncated SELF".into())
}

/// A fake-signed SELF (key revision 0x8000: segments plain or zlib, nothing encrypted) back
/// to its ELF -- the same rebuild as engine/tools/unfself.py.
pub fn unfself(d: &[u8]) -> Result<Vec<u8>, String> {
    if be32(d, 0)? != 0x5343_4500 {
        return Err("the translation's EBOOT is not a SELF".into());
    }
    if be16(d, 8)? != 0x8000 {
        return Err("the translation's EBOOT is encrypted (expected \"EBOOT RPCS3.BIN\")".into());
    }
    let elf_filesize = be64(d, 0x18)? as usize;
    let elf_off = be64(d, 0x30)? as usize;
    let phdr_off = be64(d, 0x38)? as usize;
    let shdr_off = be64(d, 0x40)? as usize;
    let seginfo_off = be64(d, 0x48)? as usize;
    if d.get(elf_off..elf_off + 4) != Some(b"\x7fELF".as_slice()) {
        return Err("SELF without an ELF header".into());
    }
    let e_phoff = be64(d, elf_off + 0x20)? as usize;
    let e_shoff = be64(d, elf_off + 0x28)? as usize;
    let e_phentsize = be16(d, elf_off + 0x36)? as usize;
    let e_phnum = be16(d, elf_off + 0x38)? as usize;
    let e_shentsize = be16(d, elf_off + 0x3A)? as usize;
    let e_shnum = be16(d, elf_off + 0x3C)? as usize;
    let mut out = vec![0u8; elf_filesize];
    let put = |out: &mut Vec<u8>, at: usize, src: &[u8]| -> Result<(), String> {
        out.get_mut(at..at + src.len()).ok_or("ELF out of bounds")?.copy_from_slice(src);
        Ok(())
    };
    put(&mut out, 0, d.get(elf_off..elf_off + 64).ok_or("truncated SELF")?)?;
    let phsz = e_phnum * e_phentsize;
    put(&mut out, e_phoff, d.get(phdr_off..phdr_off + phsz).ok_or("truncated SELF")?)?;
    for i in 0..e_phnum {
        let o = seginfo_off + i * 0x20;
        let f_off = be64(d, o)? as usize;
        let f_size = be64(d, o + 8)? as usize;
        let comp = be32(d, o + 16)?;
        let po = phdr_off + i * 0x38;
        let p_offset = be64(d, po + 8)? as usize;
        let p_filesz = be64(d, po + 32)? as usize;
        if f_off == 0 || f_size == 0 {
            continue;
        }
        let blob = d.get(f_off..f_off + f_size).ok_or("segment outside the SELF")?;
        let seg = if comp == 2 {
            let mut z = flate2::read::ZlibDecoder::new(blob);
            let mut v = Vec::with_capacity(p_filesz);
            z.read_to_end(&mut v).map_err(|e| format!("segment {i} failed to decompress: {e}"))?;
            v
        } else {
            blob.to_vec()
        };
        if seg.len() != p_filesz {
            return Err(format!("segment {i}: {} bytes, expected {p_filesz}", seg.len()));
        }
        put(&mut out, p_offset, &seg)?;
    }
    // non-alloc sections (symbols etc.) are stored verbatim at a constant delta
    let delta = shdr_off as i64 - e_shoff as i64;
    for i in 0..e_shnum {
        let o = shdr_off + i * e_shentsize;
        let typ = be32(d, o + 4)?;
        let flags = be64(d, o + 8)?;
        let off = be64(d, o + 24)? as i64;
        let size = be64(d, o + 32)? as usize;
        if typ == 8 || size == 0 || flags & 2 != 0 {
            continue;
        }
        let src = off + delta;
        if src < 0 || src as usize + size > d.len() || off as usize + size > out.len() {
            continue;
        }
        let (src, off) = (src as usize, off as usize);
        out[off..off + size].copy_from_slice(&d[src..src + size]);
    }
    if e_shnum > 0 {
        let shsz = e_shnum * e_shentsize;
        if let Some(s) = d.get(shdr_off..shdr_off + shsz) {
            if e_shoff + shsz <= out.len() {
                out[e_shoff..e_shoff + shsz].copy_from_slice(s);
            }
        }
    }
    Ok(out)
}

pub(crate) fn sha1_file(p: &Path) -> Option<String> {
    let mut f = fs::File::open(p).ok()?;
    let mut h = sha1_smol::Sha1::new();
    let mut buf = vec![0u8; 1 << 20];
    loop {
        let n = f.read(&mut buf).ok()?;
        if n == 0 {
            break;
        }
        h.update(&buf[..n]);
    }
    Some(h.digest().to_string())
}

fn sha1_hex(d: &[u8]) -> String {
    let mut h = sha1_smol::Sha1::new();
    h.update(d);
    h.digest().to_string()
}

/// The translation an install sets up beside the game (None: the Japanese original).
#[derive(Clone, Debug)]
pub enum Tr {
    /// the English patch (archive or folder) -> translation/
    En(PathBuf),
    /// the Chinese patch (archive or folder) -> translation-cn/
    Cn(PathBuf),
}

/// The whole install, on its own thread; `p` carries the progress back to the window.
/// `tr` None: the Japanese original, no translation.
/// `dest`: the folder chosen for the game (game/ and translation/ go in it), or the port's own folder.
pub fn run(root: PathBuf, dest: PathBuf, disc: PathBuf, tr: Option<Tr>, p: Shared) {
    let r = install(&root, &dest, &disc, tr.as_ref(), &p);
    save_log(&root, &p, r.as_ref().err());
    if let Ok(mut g) = p.lock() {
        g.done = true;
        match r {
            Ok(()) => {
                g.step = "Installation complete and verified.".into();
                g.frac = 1.0;
                let st = g.step.clone();
                g.log.push(st);
            }
            Err(e) => {
                g.log.push(format!("ERROR: {e}"));
                g.error = Some(e);
            }
        }
    }
}

/// The install's progress lines, kept in work/logs/install.txt for a bug report (the window
/// is gone once the launcher closes). Also used by the language jobs (lang.rs).
pub(crate) fn save_log(root: &Path, p: &Shared, err: Option<&String>) {
    let dir = root.join("work").join("logs");
    let _ = fs::create_dir_all(&dir);
    if let Ok(g) = p.lock() {
        let mut t = format!("Kenzan launcher v{}\n", env!("CARGO_PKG_VERSION"));
        for l in &g.log {
            t.push_str(l);
            t.push('\n');
        }
        if let Some(e) = err {
            t.push_str(&format!("ERROR: {e}\n"));
        }
        let _ = fs::write(dir.join("install.txt"), t);
    }
}

/// The translation (an archive, or its extracted folder) -> `tr_new` (USRDIR/<files>, PARAM.SFO,
/// USRDIR/EBOOT.elf checked); `tmp` is where an archive is unpacked (removed after).
pub(crate) fn make_translation(patch: &Path, tmp: &Path, tr_new: &Path, p: &Shared) -> Result<usize, String> {
    for d in [tmp, tr_new] {
        if d.exists() {
            fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    if !patch.exists() {
        return Err("the translation file does not exist".into());
    }
    let proot = if patch.is_dir() {
        find_patch_root(patch, 2).ok_or("the translation folder has no USRDIR and PARAM.SFO")?
    } else {
        set(p, "Extracting the translation…", 0.76);
        let mut out = std::ffi::OsString::from("-o");
        out.push(tmp.as_os_str());
        run_7z(p, &["x".as_ref(), patch.as_os_str(), out.as_os_str()], 0.76, 0.88)?;
        find_patch_root(tmp, 3).ok_or("the translation archive has no USRDIR and PARAM.SFO")?
    };
    set(p, "Preparing the translation…", 0.89);
    // The executable the port runs in English, found by its CONTENTS: the patch ships two
    // ("EBOOT.BIN" for a console, "EBOOT RPCS3.BIN" for the emulator), and its "Extra Steps
    // (RPCS3 Only)" rename them (EBOOT.BIN -> "EBOOT PS3.BIN", "EBOOT RPCS3.BIN" -> EBOOT.BIN), so
    // a folder prepared for RPCS3 has the right one under another name. Every EBOOT*.BIN is
    // unwrapped and the one with the expected SHA-1 is taken, the RPCS3-named ones first.
    let elf = pick_translation_eboot(&proot.join("USRDIR"), p)?;
    let usr = tr_new.join("USRDIR");
    link_or_copy(&proot.join("USRDIR"), &usr)?;
    fs::copy(proot.join("PARAM.SFO"), tr_new.join("PARAM.SFO")).map_err(|e| e.to_string())?;
    let mut n = 0usize;
    count_files(&usr, &mut n);
    note(p, format!("{n} translation files"));

    set(p, "Preparing the executable…", 0.93);
    // the translation's own EBOOT*.BIN are of no use to the port (the engine never reads them)
    for e in fs::read_dir(&usr).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.starts_with("eboot") && n.ends_with(".bin") {
            let _ = fs::remove_file(e.path());
        }
    }
    fs::write(usr.join("EBOOT.elf"), &elf).map_err(|e| e.to_string())?;
    if tmp.exists() {
        let _ = fs::remove_dir_all(tmp);
    }
    Ok(n)
}

/// The Chinese patches this port knows, by the SHA-1 prefix of their bin/fontpar/font.par (the
/// Chinese font: the file that must match the in-program text the engine writes from the
/// package's text patch for that version, lang::cn_patch_file).
const KNOWN_CN_FONTS: &[(&str, &str)] = &[("f878b5c64d076a1f", "1.7"), ("b82c3aff09bb5073", "1.8")];

/// The folder holding the Chinese patch's USRDIR (the archive has 补丁1.7/PS3_GAME/USRDIR).
fn find_cn_root(dir: &Path, depth: u32) -> Option<PathBuf> {
    if dir.join("USRDIR/bin/fontpar/font.par").is_file() {
        return Some(dir.to_path_buf());
    }
    if depth == 0 {
        return None;
    }
    for e in fs::read_dir(dir).ok()?.flatten() {
        if e.path().is_dir() {
            if let Some(r) = find_cn_root(&e.path(), depth - 1) {
                return Some(r);
            }
        }
    }
    None
}

/// The Chinese translation (its .rar/.7z/.zip, or the extracted folder) -> `stage`: USRDIR with
/// only the files it changes, then patch.txt. Left out: the files it ships as they are on the
/// disc (683, 1.7 GB, by game_files.txt), its executables (EBOOT.BIN and the .sprx, encrypted:
/// the engine takes their text from the text patch) and pause.par.unpack (a leftover the game
/// never reads). `tmp` is where an archive is unpacked (removed after).
pub(crate) fn make_chinese(patch: &Path, tmp: &Path, stage: &Path, p: &Shared) -> Result<usize, String> {
    for d in [tmp, stage] {
        if d.exists() {
            fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }
    if !patch.exists() {
        return Err("the Chinese translation file does not exist".into());
    }
    let from_archive = !patch.is_dir();
    let root = if from_archive {
        set(p, "Extracting the Chinese translation…", 0.76);
        let mut out = std::ffi::OsString::from("-o");
        out.push(tmp.as_os_str());
        run_7z(
            p,
            &["x".as_ref(), patch.as_os_str(), out.as_os_str(), "-xr!pause.par.unpack".as_ref(),
              "-xr!EBOOT.BIN".as_ref(), "-xr!*.sprx".as_ref()],
            0.76,
            0.88,
        )?;
        find_cn_root(tmp, 4).ok_or("the archive has no USRDIR with bin/fontpar/font.par: is it the Chinese translation patch?")?
    } else {
        find_cn_root(patch, 4).ok_or("the folder has no USRDIR with bin/fontpar/font.par: is it the Chinese translation patch?")?
    };
    let usr = root.join("USRDIR");
    let font = crate::verify::sha16(&usr.join("bin/fontpar/font.par"), &mut |_| {}).unwrap_or_default();
    let Some((_, version)) = KNOWN_CN_FONTS.iter().find(|(h, _)| *h == font) else {
        return Err(format!(
            "this is not a Chinese translation this port knows (its font is {font}): use the Chinese \
             translation patch {} (its .rar, or the extracted folder)", crate::lang::CN_LATEST
        ));
    };
    note(p, format!("Chinese translation patch {version} (font {font})"));

    set(p, "Preparing the Chinese translation…", 0.89);
    let disc = crate::verify::disc_index();
    let mut files = vec![];
    fn walk(d: &Path, rel: &str, out: &mut Vec<String>) {
        for e in fs::read_dir(d).into_iter().flatten().flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            let r = if rel.is_empty() { n.clone() } else { format!("{rel}/{n}") };
            if e.path().is_dir() {
                if n != "pause.par.unpack" {
                    walk(&e.path(), &r, out);
                }
            } else {
                out.push(r);
            }
        }
    }
    walk(&usr, "", &mut files);
    let (mut kept, mut same) = (0usize, 0usize);
    for (i, rel) in files.iter().enumerate() {
        let low = rel.to_lowercase();
        let name = low.rsplit('/').next().unwrap_or("");
        if name.ends_with(".sprx") || (name.starts_with("eboot") && name.ends_with(".bin")) {
            continue;
        }
        let src = usr.join(rel);
        if let Some((size, sha)) = disc.get(&low) {
            let len = fs::metadata(&src).map(|m| m.len()).unwrap_or(0);
            if len == *size && crate::verify::sha16(&src, &mut |_| {}).as_deref() == Some(*sha) {
                same += 1;
                continue;
            }
        }
        let dst = stage.join("USRDIR").join(rel);
        fs::create_dir_all(dst.parent().unwrap()).map_err(|e| e.to_string())?;
        // an unpacked archive: moved (same drive); the player's folder: linked or copied, never moved
        let moved = from_archive && fs::rename(&src, &dst).is_ok();
        if !moved && fs::hard_link(&src, &dst).is_err() {
            fs::copy(&src, &dst).map_err(|e| format!("{}: {e}", src.display()))?;
        }
        kept += 1;
        if i % 50 == 0 {
            frac(p, 0.89 + 0.07 * i as f32 / files.len().max(1) as f32);
        }
    }
    if kept == 0 {
        return Err("the Chinese translation changes no file of the game".into());
    }
    note(p, format!("{kept} Chinese translation files ({same} more are as on the disc and left out)"));
    fs::write(stage.join("patch.txt"), format!("Chinese translation patch {version}\nfont {font}\n{kept} files\n")).map_err(|e| e.to_string())?;
    if tmp.exists() {
        let _ = fs::remove_dir_all(tmp);
    }
    Ok(kept)
}

/// The translation's EBOOT*.BIN that unwraps to the executable the port was recompiled from.
fn pick_translation_eboot(usrdir: &Path, p: &Shared) -> Result<Vec<u8>, String> {
    let mut cands: Vec<PathBuf> = fs::read_dir(usrdir)
        .map_err(|e| format!("{}: {e}", usrdir.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|f| {
            let n = f.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
            f.is_file() && n.starts_with("eboot") && n.ends_with(".bin")
        })
        .collect();
    cands.sort_by_key(|f| !f.file_name().map(|n| n.to_string_lossy().to_lowercase().contains("rpcs3")).unwrap_or(false));
    if cands.is_empty() {
        return Err("the translation has no EBOOT file in its USRDIR (expected \"EBOOT RPCS3.BIN\")".into());
    }
    let mut seen = vec![];
    for f in &cands {
        let name = f.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
        let Ok(d) = fs::read(f) else { continue };
        match unfself(&d) {
            Ok(elf) => {
                let h = sha1_hex(&elf);
                if h == EN_EBOOT_SHA1 {
                    note(p, format!("English executable: \"{name}\" (EBOOT.elf SHA-1 {h})"));
                    return Ok(elf);
                }
                seen.push(format!("\"{name}\" is another executable ({}…)", &h[..12]));
            }
            Err(_) => seen.push(format!("\"{name}\" is encrypted")),
        }
    }
    Err(format!(
        "none of the translation's executables is the one this port runs: {}. Use the original patch \
         archive (Ryu ga Gotoku Kenzan! translation patch, version 15 or later)",
        seen.join(", ")
    ))
}

fn count_files(d: &Path, n: &mut usize) {
    for e in fs::read_dir(d).into_iter().flatten().flatten() {
        if e.path().is_dir() {
            count_files(&e.path(), n);
        } else {
            *n += 1;
        }
    }
}

/// `old` aside as `<name>.old-<secs>` (a symlink is removed): never deleted.
fn move_aside(old: &Path, p: &Shared) -> Result<(), String> {
    if let Ok(meta) = fs::symlink_metadata(old) {
        if meta.file_type().is_symlink() {
            fs::remove_file(old).map_err(|e| e.to_string())?;
        } else {
            let secs = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_secs())
                .unwrap_or(0);
            let name = old.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            // (2026-12-25) never onto an earlier copy (two reinstalls in the same second)
            let mut secs = secs;
            while old.with_file_name(format!("{name}.old-{secs}")).exists() {
                secs += 1;
            }
            let to = old.with_file_name(format!("{name}.old-{secs}"));
            fs::rename(old, &to).map_err(|e| e.to_string())?;
            note(p, format!("The previous {name} was kept at {}", to.display()));
        }
    }
    Ok(())
}

/// The folder the player chose for the game (install_dir.txt), else the port's own folder.
/// (2026-12-25) A Steam Deck player wanted the game on the SD card: on Linux the port's folder is
/// ~/.local/share/kenzan-port, on the internal drive, wherever the AppImage is.
pub fn install_dir(root: &Path) -> PathBuf {
    fs::read_to_string(root.join("install_dir.txt"))
        .ok()
        .map(|t| PathBuf::from(t.trim()))
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| root.to_path_buf())
}

/// Remembers the chosen folder (the port's own folder = no file).
pub fn set_install_dir(root: &Path, dir: &Path) {
    if fs::canonicalize(dir).ok() == fs::canonicalize(root).ok() {
        let _ = fs::remove_file(root.join("install_dir.txt"));
    } else {
        let _ = fs::write(root.join("install_dir.txt"), dir.display().to_string());
    }
}

fn install(root: &Path, dest: &Path, disc: &Path, tr: Option<&Tr>, p: &Shared) -> Result<(), String> {
    // the game goes to dest/game and the translation beside it (lang::translation_dir: the game's
    // folder's sibling); the port's folder keeps the saves, settings, logs and, when dest is elsewhere,
    // game_location.txt naming the game (import::game_dir, which every reader of the game goes through)
    fs::create_dir_all(dest).map_err(|e| format!("the install folder {}: {e}", dest.display()))?;
    let here = fs::canonicalize(dest).ok() == fs::canonicalize(root).ok();
    let stage = dest.join("game.installing");
    let patch_tmp = root.join("patch.installing");
    let tr_stage = dest.join("translation.installing");
    let cn_stage = dest.join("translation-cn.installing");
    let patch = match tr {
        Some(Tr::En(f)) | Some(Tr::Cn(f)) => Some(f.as_path()),
        None => None,
    };
    for d in [&stage, &patch_tmp, &tr_stage, &cn_stage] {
        if d.exists() {
            fs::remove_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
        }
    }

    set(p, "Checking the files and free space…", 0.01);
    let disc_is_dir = disc.is_dir();
    if !disc_is_dir && !disc.is_file() {
        return Err("the game ISO (or folder) does not exist".into());
    }
    if disc_is_dir && !disc.join("PS3_GAME").is_dir() {
        return Err("the game folder must contain PS3_GAME".into());
    }
    if let Some(patch) = patch {
        if !patch.exists() {
            return Err("the translation file does not exist".into());
        }
    }
    if !disc_is_dir {
        let free = fs4::available_space(dest).map_err(|e| e.to_string())?;
        note(p, format!("Free space: {:.1} GB", free as f64 / 1e9));
        if free < NEED_BYTES {
            return Err(format!(
                "not enough space: {:.1} GB free, about 23 GB needed",
                free as f64 / 1e9
            ));
        }
    }

    // 1. the disc
    if disc_is_dir {
        set(p, "Copying the game from the folder…", 0.05);
        link_or_copy(&disc.join("PS3_GAME"), &stage.join("PS3_GAME"))?;
        if disc.join("PS3_DISC.SFB").is_file() {
            let _ = fs::copy(disc.join("PS3_DISC.SFB"), stage.join("PS3_DISC.SFB"));
        }
        frac(p, 0.75);
    } else {
        set(p, "Extracting the ISO (this may take a few minutes)…", 0.03);
        let mut out = std::ffi::OsString::from("-o");
        out.push(stage.as_os_str());
        run_7z(
            p,
            &["x".as_ref(), disc.as_os_str(), out.as_os_str(), "PS3_GAME".as_ref(), "PS3_DISC.SFB".as_ref()],
            0.03,
            0.75,
        )?;
    }
    let usrdir = stage.join("PS3_GAME/USRDIR");
    if !usrdir.join("EBOOT.BIN").is_file() {
        return Err("PS3_GAME/USRDIR/EBOOT.BIN is not in the ISO: is this really Ryu ga Gotoku Kenzan!?".into());
    }
    let sfo = fs::read(stage.join("PS3_GAME/PARAM.SFO")).unwrap_or_default();
    if !sfo.windows(9).any(|w| w == b"BLJM60064") {
        return Err("the disc's PARAM.SFO is not from BLJM60064 (Ryu ga Gotoku Kenzan!)".into());
    }
    if usrdir.join("EBOOT RPCS3.BIN").exists() {
        return Err("this copy already has the translation in it: install from the original, untouched ISO".into());
    }
    note(p, "Disc: BLJM60064".into());

    // 2. the translation, beside the game
    match tr {
        Some(Tr::En(patch)) => {
            make_translation(patch, &patch_tmp, &tr_stage, p)?;
        }
        Some(Tr::Cn(patch)) => {
            make_chinese(patch, &patch_tmp, &cn_stage, p)?;
        }
        None => note(p, "No translation: the Japanese original.".into()),
    }

    // 3. into place
    set(p, "Finishing…", 0.97);
    // the game installed until now (here or where game_location.txt points) is kept as game.old-<secs>
    // beside itself (a rename, never a copy), listed for deletion (oldcopy.rs); so is a game already in
    // dest/game. Its translation goes with it when a new one comes.
    let before = crate::import::game_dir(root);
    let before_tr = crate::lang::translation_dir(root);
    let before_cn = crate::lang::chinese_dir(root);
    if before.join("PS3_GAME").is_dir() || fs::symlink_metadata(&before).map(|m| m.file_type().is_symlink()).unwrap_or(false) {
        move_aside(&before, p)?;
        if let Some(d) = before.parent() {
            crate::oldcopy::remember_dir(root, d);
        }
    }
    if before != dest.join("game") {
        move_aside(&dest.join("game"), p)?;
        crate::oldcopy::remember_dir(root, dest);
    }
    fs::rename(&stage, dest.join("game")).map_err(|e| e.to_string())?;
    if here {
        let _ = fs::remove_file(root.join("game_location.txt"));
    } else {
        fs::write(root.join("game_location.txt"), dest.join("game").display().to_string()).map_err(|e| e.to_string())?;
        note(p, format!("Game installed in {}", dest.join("game").display()));
    }
    // each translation: a new one takes the place of the one installed until now (kept aside); one that
    // is not being installed follows the game into another folder (a rename on the same drive; on another
    // one it stays, and Home offers to add it again)
    let layers = [
        ("translation", &before_tr, matches!(tr, Some(Tr::En(_))).then_some(&tr_stage)),
        ("translation-cn", &before_cn, matches!(tr, Some(Tr::Cn(_))).then_some(&cn_stage)),
    ];
    for (name, old, new) in layers {
        let to = dest.join(name);
        if let Some(new) = new {
            if *old != to {
                move_aside(old, p)?;
            }
            move_aside(&to, p)?;
            fs::rename(new, &to).map_err(|e| e.to_string())?;
        } else if old.is_dir() && *old != to && !to.exists() {
            let _ = fs::rename(old, &to);
        }
    }
    let lang = match tr {
        Some(Tr::En(_)) => crate::lang::Lang::En,
        Some(Tr::Cn(_)) => crate::lang::Lang::Cn,
        None => crate::lang::Lang::Jp,
    };
    let _ = crate::lang::set(root, lang);
    if patch_tmp.exists() {
        let _ = fs::remove_dir_all(&patch_tmp);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// KZ_TEST_PATCH=<the translation folder> KZ_TEST_DIR=<scratch, same drive>: the translation
    /// as its "Extra Steps (RPCS3 Only)" leave it (EBOOT.BIN -> "EBOOT PS3.BIN", "EBOOT RPCS3.BIN"
    /// -> EBOOT.BIN), and with only the console executable left: the first installs, the second
    /// says why not.
    #[test]
    fn translation_eboot_by_contents() {
        let (Ok(patch), Ok(t)) = (std::env::var("KZ_TEST_PATCH"), std::env::var("KZ_TEST_DIR")) else { return };
        let (patch, t) = (PathBuf::from(patch), PathBuf::from(t).join("eboot-by-contents"));   // its own folder
        let _ = fs::remove_dir_all(&t);
        let rp = t.join("rpcs3-ready");
        link_or_copy(&patch.join("USRDIR"), &rp.join("USRDIR")).unwrap();
        fs::copy(patch.join("PARAM.SFO"), rp.join("PARAM.SFO")).unwrap();
        let u = rp.join("USRDIR");
        fs::rename(u.join("EBOOT.BIN"), u.join("EBOOT PS3.BIN")).unwrap();
        fs::rename(u.join("EBOOT RPCS3.BIN"), u.join("EBOOT.BIN")).unwrap();
        let p: Shared = Arc::new(Mutex::new(Default::default()));
        let n = make_translation(&rp, &t.join("tmp"), &t.join("out"), &p).expect("RPCS3-prepared folder");
        assert!(n > 1000);
        assert_eq!(sha1_file(&t.join("out/USRDIR/EBOOT.elf")).as_deref(), Some(EN_EBOOT_SHA1));
        assert!(!t.join("out/USRDIR/EBOOT.BIN").exists() && !t.join("out/USRDIR/EBOOT PS3.BIN").exists());
        // only the console executable: refused, saying what each file is
        fs::remove_file(u.join("EBOOT.BIN")).unwrap();
        let e = make_translation(&rp, &t.join("tmp"), &t.join("out2"), &p).unwrap_err();
        println!("{e}");
        assert!(e.contains("EBOOT PS3.BIN") && e.contains("another executable"));
        fs::remove_dir_all(&t).unwrap();
    }
}
