//! The files partytime2 touches, by the absolute paths the JS uses. Paths under `/opt/` and `/tmp/` are
//! resolved under `root` (`/` in a real run, a sandbox directory for cases).

use std::fs;
use std::io;
use std::path::PathBuf;

pub struct Fs {
    root: PathBuf,
}

impl Fs {
    pub fn new(root: impl Into<PathBuf>) -> Fs {
        Fs { root: root.into() }
    }

    pub fn map(&self, p: &str) -> PathBuf {
        if p.starts_with("/opt/") || p.starts_with("/tmp/") {
            self.root.join(&p[1..])
        } else {
            PathBuf::from(p)
        }
    }

    /// `fs.readdirSync(dir)`: libuv's scandir sorts names by their bytes; Node decodes them as UTF-8.
    pub fn read_dir(&self, dir: &str) -> io::Result<Vec<String>> {
        let mut names: Vec<Vec<u8>> = Vec::new();
        for entry in fs::read_dir(self.map(dir))? {
            names.push(entry?.file_name().into_encoded_bytes());
        }
        names.sort();
        Ok(names.iter().map(|n| String::from_utf8_lossy(n).into_owned()).collect())
    }

    /// `fs.statSync(p).size`.
    pub fn size(&self, p: &str) -> io::Result<u64> {
        Ok(fs::metadata(self.map(p))?.len())
    }

    pub fn read(&self, p: &str) -> io::Result<Vec<u8>> {
        fs::read(self.map(p))
    }

    pub fn unlink(&self, p: &str) -> io::Result<()> {
        fs::remove_file(self.map(p))
    }

    pub fn copy(&self, from: &str, to: &str) -> io::Result<()> {
        fs::copy(self.map(from), self.map(to)).map(|_| ())
    }

    pub fn write(&self, p: &str, bytes: &[u8]) -> io::Result<()> {
        fs::write(self.map(p), bytes)
    }
}

/// The process's resident set size in bytes (Linux /proc; 0 elsewhere), for the memory log line.
pub fn rss_bytes() -> f64 {
    std::fs::read_to_string("/proc/self/statm")
        .ok()
        .and_then(|s| s.split_whitespace().nth(1).and_then(|p| p.parse::<f64>().ok()))
        .map_or(0.0, |pages| pages * 4096.0)
}
