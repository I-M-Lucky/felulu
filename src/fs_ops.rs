use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};
use walkdir::WalkDir;

pub struct Entry {
    pub path: PathBuf,
    pub name: String,
    pub dir: bool,
    pub hidden: bool,
    pub size: u64,
    pub time: Option<SystemTime>,
    pub created: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
}

pub fn entry(path: PathBuf) -> Entry {
    let m = fs::metadata(&path).ok();
    build(path, m)
}

fn build(path: PathBuf, m: Option<fs::Metadata>) -> Entry {
    #[cfg(windows)]
    let marked = m.as_ref().is_some_and(|m| std::os::windows::fs::MetadataExt::file_attributes(m) & 2 != 0);
    #[cfg(not(windows))]
    let marked = false;
    Entry {
        // Drive roots carry the hidden flag, so never hide those.
        hidden: path.file_name().is_some_and(|n| marked || n.to_string_lossy().starts_with('.')),
        name: path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
        dir: m.as_ref().is_some_and(|m| m.is_dir()),
        size: m.as_ref().map_or(0, |m| m.len()),
        time: m.as_ref().and_then(|m| m.modified().ok()),
        created: m.as_ref().and_then(|m| m.created().ok()),
        accessed: m.and_then(|m| m.accessed().ok()),
        path,
    }
}

pub fn list(dir: &Path) -> io::Result<Vec<Entry>> {
    Ok(fs::read_dir(dir)?
        .flatten()
        .map(|e| {
            // The listing already carries these details on Windows; only links need a second look.
            let m = match e.metadata() {
                Ok(m) if !m.is_symlink() => Some(m),
                _ => fs::metadata(e.path()).ok(),
            };
            build(e.path(), m)
        })
        .collect())
}

/// A name that does not exist yet, so nothing is ever overwritten.
pub fn unique(p: PathBuf) -> PathBuf {
    if fs::symlink_metadata(&p).is_err() {
        return p;
    }
    let stem = p
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let ext = p
        .extension()
        .map(|e| format!(".{}", e.to_string_lossy()))
        .unwrap_or_default();
    (2..)
        .map(|n| p.with_file_name(format!("{stem} ({n}){ext}")))
        .find(|c| fs::symlink_metadata(c).is_err())
        .unwrap()
}

pub fn count(p: &Path) -> usize {
    WalkDir::new(p).into_iter().flatten().count()
}

fn copy_tree(src: &Path, dst: &Path, done: &AtomicUsize, cancel: &AtomicBool) -> io::Result<()> {
    for item in WalkDir::new(src) {
        if cancel.load(Relaxed) {
            return Err(io::Error::other("cancelled"));
        }
        let item = item?;
        let rel = item.path().strip_prefix(src).map_err(io::Error::other)?;
        let to = if rel.as_os_str().is_empty() {
            dst.to_path_buf()
        } else {
            dst.join(rel)
        };
        if item.file_type().is_dir() {
            fs::create_dir(&to)?;
        } else {
            fs::copy(item.path(), &to)?;
        }
        done.fetch_add(1, Relaxed);
    }
    Ok(())
}

pub fn remove(p: &Path) -> io::Result<()> {
    if fs::symlink_metadata(p)?.is_dir() {
        fs::remove_dir_all(p)
    } else {
        fs::remove_file(p)
    }
}

/// Copies or moves `src` into `dir` and returns the new path.
pub fn transfer(
    src: &Path,
    dir: &Path,
    cut: bool,
    done: &AtomicUsize,
    cancel: &AtomicBool,
) -> io::Result<PathBuf> {
    if fs::canonicalize(dir)?.starts_with(fs::canonicalize(src)?) {
        return Err(io::Error::other("cannot put a folder inside itself"));
    }
    let dst = unique(
        dir.join(
            src.file_name()
                .ok_or_else(|| io::Error::other("no file name"))?,
        ),
    );
    if cut {
        // A move is a rename. Only another drive needs copying; anything else must not leave a duplicate.
        let mut tries = 0;
        loop {
            match fs::rename(src, &dst) {
                Ok(()) => return Ok(dst),
                Err(e) if e.kind() == io::ErrorKind::CrossesDevices => break,
                Err(_) if tries < 8 => {
                    tries += 1;
                    std::thread::sleep(std::time::Duration::from_millis(150));
                }
                Err(e) => {
                    return Err(io::Error::other(format!("not moved, it may be open in another program ({e})")))
                }
            }
        }
    }
    if let Err(e) = copy_tree(src, &dst, done, cancel) {
        let _ = remove(&dst); // only the partial copy we just made
        return Err(e);
    }
    if cut {
        remove(src).map_err(|e| io::Error::other(format!("copied, but the original could not be removed ({e})")))?;
    }
    Ok(dst)
}

pub fn compress(items: &[PathBuf], out: &Path) -> zip::result::ZipResult<()> {
    let mut z = zip::ZipWriter::new(fs::File::create_new(out)?);
    let opt = zip::write::SimpleFileOptions::default().large_file(true);
    for src in items {
        let base = src.parent().unwrap_or(src);
        for item in WalkDir::new(src) {
            let item = item.map_err(io::Error::other)?;
            if item.path() == out {
                continue;
            }
            let name = item
                .path()
                .strip_prefix(base)
                .map_err(io::Error::other)?
                .to_string_lossy()
                .replace('\\', "/");
            if item.file_type().is_dir() {
                z.add_directory(name, opt)?;
            } else {
                z.start_file(name, opt)?;
                io::copy(&mut fs::File::open(item.path())?, &mut z)?;
            }
        }
    }
    z.finish()?;
    Ok(())
}

pub fn extract(file: &Path) -> zip::result::ZipResult<PathBuf> {
    let out = unique(file.with_extension(""));
    zip::ZipArchive::new(fs::File::open(file)?)?.extract(&out)?;
    Ok(out)
}
