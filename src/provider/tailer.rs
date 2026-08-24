use std::collections::HashSet;
use std::fs::File;
use std::io::{BufRead, BufReader, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};

use crate::model::event::{Event, SessionId, SubagentState, now_ms};

use super::parse::{ParsedLine, parse_line};
use super::{Ingest, pid_alive, stamp_session};

#[allow(dead_code)]
#[derive(Debug, Clone, Default)]
pub struct TailMeta {
    pub session_id: Option<SessionId>,
    pub name: Option<String>,
    pub dir: Option<String>,
}

#[allow(dead_code)]
pub struct Tailer {
    pub stop: Arc<AtomicBool>,
    pub handle: JoinHandle<()>,
}

#[allow(dead_code)]
impl Tailer {
    pub fn start(
        path: PathBuf,
        out_dir: PathBuf,
        meta: TailMeta,
        tx: Sender<Ingest>,
        stop: Arc<AtomicBool>,
    ) -> Tailer {
        // Open + seek synchronously so callers (and tests) know the tailer is
        // positioned before any line is written after `start` returns.
        let mut reader = match File::open(&path) {
            Ok(f) => BufReader::new(f),
            Err(_) => {
                return Tailer {
                    stop,
                    handle: thread::spawn(|| {}),
                };
            }
        };
        // For an existing session (attach after restart, or a follow-up) the
        // whole history is already persisted in the store; stream only NEW
        // lines so we never re-append duplicates.
        if meta.session_id.is_some() {
            let _ = reader.seek(SeekFrom::End(0));
        }
        let thread_stop = stop.clone();
        let handle = thread::spawn(move || {
            let _ = tail_loop(&thread_stop, &mut reader, &path, &out_dir, &meta, &tx);
        });
        Tailer { stop, handle }
    }

    pub fn signal_stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

#[allow(dead_code)]
fn tail_loop(
    stop: &AtomicBool,
    reader: &mut BufReader<File>,
    path: &std::path::Path,
    out_dir: &std::path::Path,
    meta: &TailMeta,
    tx: &Sender<Ingest>,
) -> std::io::Result<()> {
    let mut carry = String::new();
    let mut spawned: HashSet<String> = HashSet::new();
    let mut session_id = meta.session_id.clone();
    let mut idle_since: Option<u128> = None;

    loop {
        if stop.load(Ordering::Relaxed) {
            return Ok(());
        }
        let mut buf = String::new();
        let n = reader.read_line(&mut buf)?;
        if n == 0 {
            let now = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis())
                .unwrap_or(0);
            let pid = pid_file_pid(path);
            let process_dead = match pid {
                // No pid file: nothing observable is running; stop polling so
                // a follow-up can start a fresh tailer.
                None => true,
                Some(p) => !pid_alive(p),
            };
            let deadline = idle_since.unwrap_or(now);
            if process_dead && now.saturating_sub(deadline) > 2000 {
                return Ok(());
            }
            if idle_since.is_none() {
                idle_since = Some(now);
            }
            thread::sleep(std::time::Duration::from_millis(100));
            continue;
        }
        idle_since = None;
        if !buf.ends_with('\n') {
            carry.push_str(&buf);
            continue;
        }
        let mut line = std::mem::take(&mut carry);
        line.push_str(buf.trim_end_matches('\n'));
        let line = line.trim().to_string();
        if line.is_empty() {
            continue;
        }
        match parse_line(&line, now_ms(), &spawned) {
            Ok(ParsedLine::Init {
                session_id: sid,
                cwd,
            }) => {
                if session_id.is_none() {
                    let named = out_dir.join(format!("{sid}.ndjson"));
                    let _ = std::fs::rename(path, &named);
                    // Keep liveness working after the rename: carry the pending
                    // pid over to <id>.pid so the tailer can still detect when
                    // the process exits.
                    if let Ok(pid) = std::fs::read_to_string(path.with_extension("pid")) {
                        let _ = std::fs::write(named.with_extension("pid"), pid);
                    }
                    // Send the ORIGINAL path: the app keys pending sessions,
                    // tailers, and spawn-dives by it. The tailer keeps reading
                    // via its open handle; the rename is transparent to it.
                    let _ = tx.send(Ingest::Attached {
                        session: sid.clone(),
                        file: path.to_path_buf(),
                    });
                    let mut events = Vec::new();
                    if let Some(name) = meta.name.clone() {
                        events.push(Event::SessionCreated {
                            session: sid.clone(),
                            name,
                            dir: if cwd.is_empty() {
                                meta.dir.clone().unwrap_or_default()
                            } else {
                                cwd
                            },
                            ts: now_ms(),
                        });
                    }
                    if !events.is_empty() {
                        let _ = tx.send(Ingest::Events {
                            session: sid.clone(),
                            events,
                        });
                    }
                    session_id = Some(sid);
                }
            }
            Ok(ParsedLine::Events(events)) => {
                let Some(sid) = session_id.clone() else {
                    continue;
                };
                let events: Vec<Event> = events
                    .into_iter()
                    .map(|e| {
                        if let Event::SubagentStart { subagent, .. } = &e {
                            spawned.insert(subagent.clone());
                        }
                        stamp_session(e, &sid)
                    })
                    .collect();
                if !events.is_empty() {
                    let _ = tx.send(Ingest::Events {
                        session: sid,
                        events,
                    });
                }
            }
            Ok(ParsedLine::ToolResult {
                id,
                summary,
                failed,
            }) => {
                let Some(sid) = session_id.clone() else {
                    continue;
                };
                let state = if failed {
                    SubagentState::Failed
                } else {
                    SubagentState::Merged
                };
                let event = Event::SubagentEnd {
                    session: sid.clone(),
                    subagent: id,
                    summary,
                    state,
                    ts: now_ms(),
                };
                let _ = tx.send(Ingest::Events {
                    session: sid,
                    events: vec![event],
                });
            }
            Ok(ParsedLine::Ignored) => {}
            Err(_) => {}
        }
    }
}

#[allow(dead_code)]
fn pid_file_pid(path: &std::path::Path) -> Option<u32> {
    std::fs::read_to_string(path.with_extension("pid"))
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tailer_forwards_lines() {
        let dir = std::env::temp_dir().join(format!("act-tail-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s1.ndjson");
        let _ = std::fs::remove_file(&file);
        std::fs::write(&file, "").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let tailer = Tailer::start(
            file.clone(),
            dir.clone(),
            TailMeta {
                session_id: Some("s1".into()),
                name: None,
                dir: None,
            },
            tx,
            stop.clone(),
        );
        let line = format!(
            "{{\"type\":\"assistant\",\"message\":{{\"id\":\"m1\",\"parent_tool_use_id\":null,\"content\":[{{\"type\":\"text\",\"text\":\"hello\"}}]}}}}\n"
        );
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        use std::io::Write;
        f.write_all(line.as_bytes()).unwrap();
        f.flush().unwrap();
        drop(f);
        let got = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        match got {
            Ingest::Events { session, events } => {
                assert_eq!(session, "s1");
                assert!(events.len() == 1);
            }
            other => panic!("expected events, got {other:?}"),
        }
        tailer.signal_stop();
        tailer.handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn pending_file_renames_and_reports_original_path() {
        let dir = std::env::temp_dir().join(format!("act-tail-pending-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("pending-1.ndjson");
        let _ = std::fs::remove_file(&file);
        std::fs::write(&file, "").unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let tailer = Tailer::start(
            file.clone(),
            dir.clone(),
            TailMeta {
                session_id: None,
                name: Some("my task".into()),
                dir: Some("/work".into()),
            },
            tx,
            stop.clone(),
        );
        let init = "{\"type\":\"system\",\"subtype\":\"init\",\"session_id\":\"abc-123\",\"cwd\":\"/work\",\"model\":\"fake\"}\n";
        let mut f = std::fs::OpenOptions::new()
            .append(true)
            .open(&file)
            .unwrap();
        use std::io::Write;
        f.write_all(init.as_bytes()).unwrap();
        f.flush().unwrap();
        drop(f);
        // First message: Attached carries the ORIGINAL pending path.
        let got = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        match got {
            Ingest::Attached {
                session,
                file: reported,
            } => {
                assert_eq!(session, "abc-123");
                assert_eq!(reported, file, "Attached must report the original path");
            }
            other => panic!("expected Attached, got {other:?}"),
        }
        assert!(dir.join("abc-123.ndjson").exists(), "file must be renamed");
        assert!(!file.exists(), "pending path must be gone");
        // Second message: SessionCreated for the pending session.
        let got = rx.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        match got {
            Ingest::Events { session, events } => {
                assert_eq!(session, "abc-123");
                assert!(
                    matches!(events[0], Event::SessionCreated { ref name, .. } if name == "my task")
                );
            }
            other => panic!("expected SessionCreated events, got {other:?}"),
        }
        tailer.signal_stop();
        tailer.handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }
}
