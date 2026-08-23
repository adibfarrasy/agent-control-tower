use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};

use super::event::{Event, StoredEvent};

#[allow(dead_code)]
pub struct Store {
    events: Vec<StoredEvent>,
    next_id: u64,
    path: PathBuf,
}

#[allow(dead_code)]
impl Store {
    pub fn open(path: &Path) -> io::Result<Store> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let mut events = Vec::new();
        if path.exists() {
            let file = File::open(path)?;
            for line in BufReader::new(file).lines() {
                let line = line?;
                if line.trim().is_empty() {
                    continue;
                }
                events.push(serde_json::from_str::<StoredEvent>(&line).map_err(|e| {
                    io::Error::new(io::ErrorKind::InvalidData, format!("corrupt log: {e}"))
                })?);
            }
        }
        let next_id = events.last().map_or(1, |e| e.id + 1);
        Ok(Store {
            events,
            next_id,
            path: path.to_path_buf(),
        })
    }

    pub fn append(&mut self, event: Event) -> io::Result<StoredEvent> {
        let stored = StoredEvent {
            id: self.next_id,
            event,
        };
        self.next_id += 1;
        let mut file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)?;
        let json = serde_json::to_string(&stored)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
        writeln!(file, "{json}")?;
        self.events.push(stored.clone());
        Ok(stored)
    }

    pub fn all(&self) -> &[StoredEvent] {
        &self.events
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::event::{Event, Timestamp};

    fn ev(ts: Timestamp) -> Event {
        Event::Agent {
            session: "s1".into(),
            text: "hi".into(),
            subagent: None,
            ts,
        }
    }

    #[test]
    fn append_persists_and_reloads() {
        let dir = std::env::temp_dir().join(format!("act-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("meta.jsonl");
        let _ = std::fs::remove_file(&path);
        {
            let mut store = Store::open(&path).unwrap();
            let stored = store.append(ev(1)).unwrap();
            assert_eq!(stored.id, 1);
            assert_eq!(store.all().len(), 1);
        }
        let reloaded = Store::open(&path).unwrap();
        assert_eq!(reloaded.all().len(), 1);
        assert_eq!(reloaded.all()[0].id, 1);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn ids_are_monotonic_across_events() {
        let path = std::env::temp_dir().join(format!("act-store-ids-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let mut store = Store::open(&path).unwrap();
        store.append(ev(1)).unwrap();
        store.append(ev(2)).unwrap();
        assert_eq!(
            store.all().iter().map(|s| s.id).collect::<Vec<_>>(),
            vec![1, 2]
        );
        let _ = std::fs::remove_file(&path);
    }
}
