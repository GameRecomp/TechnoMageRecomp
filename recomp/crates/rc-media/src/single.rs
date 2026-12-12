// SPDX-License-Identifier: MIT
//! One file as it is, in the shape of the other readers: a document beside a game's medium, under
//! the name it gets in the install.

use crate::{create_output, Archive, Entry, ReadSeek, Result, Sink};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;

pub struct Single {
    entry: [Entry; 1],
    r: Box<dyn ReadSeek>,
}

impl Single {
    pub fn new(path: &str, mut r: Box<dyn ReadSeek>) -> Result<Single> {
        let size = r.seek(SeekFrom::End(0))?;
        Ok(Single {
            entry: [Entry {
                path: path.to_string(),
                size,
            }],
            r,
        })
    }
}

impl Archive for Single {
    fn entries(&self) -> &[Entry] {
        &self.entry
    }

    fn extract(&mut self, dest: &Path, select: &dyn Fn(&Entry) -> bool) -> Result<usize> {
        if !select(&self.entry[0]) {
            return Ok(0);
        }
        self.r.seek(SeekFrom::Start(0))?;
        std::io::copy(&mut self.r, &mut create_output(dest, &self.entry[0].path)?)?;
        Ok(1)
    }

    fn extract_to(
        &mut self,
        sink: &mut dyn Sink,
        select: &dyn Fn(&Entry) -> bool,
    ) -> Result<usize> {
        let [e] = &self.entry;
        if !select(e) {
            return Ok(0);
        }
        self.r.seek(SeekFrom::Start(0))?;
        sink.begin(&e.path, e.size)?;
        let mut part = vec![0u8; 1 << 20];
        loop {
            let n = self.r.read(&mut part)?;
            if n == 0 {
                break;
            }
            sink.write(&part[..n])?;
        }
        sink.end()?;
        Ok(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_under_its_name() {
        let data: Vec<u8> = (0..3_000_000u32).map(|i| i as u8).collect();
        let mut s =
            Single::new("Docs/a.pdf", Box::new(std::io::Cursor::new(data.clone()))).unwrap();
        assert_eq!(s.entries()[0].size, data.len() as u64);
        let dir = std::env::temp_dir().join(format!("rc-single-{}", std::process::id()));
        assert_eq!(s.extract(&dir, &|_| false).unwrap(), 0);
        for _ in 0..2 {
            assert_eq!(s.extract(&dir, &|e| e.path == "Docs/a.pdf").unwrap(), 1);
            assert_eq!(std::fs::read(dir.join("Docs/a.pdf")).unwrap(), data);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
