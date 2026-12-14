use super::{Chord, Event, PttState, feed_ptt, is_keyboard};
use anyhow::{Result, anyhow};
use evdev::{Device, EventType, KeyCode};
use std::collections::{HashMap, HashSet};
use std::io;
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

pub fn spawn(events: Sender<Event>, chord: Arc<Mutex<Chord>>) -> Result<()> {
    let (tx, rx) = channel();
    let mut inputs = Inputs::default();
    inputs.scan(&tx);
    if inputs.readers.is_empty() {
        return Err(anyhow!(
            "no readable keyboard found - open Offhand and choose Allow"
        ));
    }
    eprintln!("push-to-talk: {}", chord.lock().expect("chord"));

    thread::spawn(move || {
        loop {
            thread::sleep(Duration::from_secs(1));
            inputs.scan(&tx);
        }
    });
    let mut keys = Keys::default();
    feed_ptt(rx, events, chord, move |state, input| {
        keys.apply(state, input)
    });
    Ok(())
}

// udev can grant access after creating the node. An ACL change updates
// ctime, and a replacement at the same path gets a new inode.
type Stamp = (u64, i64, i64);

#[derive(Default)]
struct Inputs {
    readers: HashMap<PathBuf, JoinHandle<()>>,
    skipped: HashMap<PathBuf, Stamp>,
}

impl Inputs {
    fn scan(&mut self, tx: &Sender<Input>) {
        let Ok(entries) = std::fs::read_dir("/dev/input") else {
            return;
        };

        let nodes = entries.flatten().filter_map(|entry| {
            if !entry.file_name().as_encoded_bytes().starts_with(b"event") {
                return None;
            }
            let metadata = entry.metadata().ok()?;
            Some((
                entry.path(),
                (metadata.ino(), metadata.ctime(), metadata.ctime_nsec()),
            ))
        });
        self.refresh(nodes, |path| {
            let device = Device::open(path)?;
            if !is_keyboard(&device) {
                return Ok(None);
            }
            crate::verbose!(
                "watching {} ({})",
                path.display(),
                device.name().unwrap_or("?")
            );
            let tx = tx.clone();
            Ok(Some(thread::spawn(move || read(device, tx))))
        });
    }

    fn refresh(
        &mut self,
        nodes: impl IntoIterator<Item = (PathBuf, Stamp)>,
        mut open: impl FnMut(&Path) -> io::Result<Option<JoinHandle<()>>>,
    ) {
        self.readers.retain(|_, reader| !reader.is_finished());
        let mut skipped = HashMap::new();
        for (path, stamp) in nodes {
            if self.readers.contains_key(&path) {
                continue;
            }
            if self.skipped.get(&path) != Some(&stamp) {
                match open(&path) {
                    Ok(Some(reader)) => {
                        self.readers.insert(path, reader);
                        continue;
                    }
                    Err(error) if error.kind() != io::ErrorKind::PermissionDenied => continue,
                    _ => {}
                }
            }
            skipped.insert(path, stamp);
        }
        self.skipped = skipped;
    }
}

enum Input {
    Key(RawFd, KeyCode, bool),
    Lost(RawFd),
}

fn read(mut device: Device, tx: Sender<Input>) {
    // Lost is queued before the fd is closed, so even a reused descriptor
    // starts with an empty set of keys.
    let source = device.as_raw_fd();
    loop {
        let batch = match device.fetch_events() {
            Ok(batch) => batch,
            Err(error) if error.kind() == io::ErrorKind::Interrupted => continue,
            Err(_) => {
                let _ = tx.send(Input::Lost(source));
                return;
            }
        };
        for event in batch {
            if event.event_type() != EventType::KEY || !matches!(event.value(), 0 | 1) {
                continue;
            }
            let edge = Input::Key(source, KeyCode(event.code()), event.value() == 1);
            if tx.send(edge).is_err() {
                return;
            }
        }
    }
}

#[derive(Default)]
struct Keys {
    by_device: HashMap<RawFd, HashSet<KeyCode>>,
}

impl Keys {
    fn apply(&mut self, state: &mut PttState, input: Input) -> Option<Event> {
        match input {
            Input::Key(source, key, true) => {
                self.by_device.entry(source).or_default().insert(key);
                state.apply(key, true)
            }
            Input::Key(_, key, false) => {
                // keyd can echo a press without both devices reporting its
                // release. A real release still ends the first shared press.
                for held in self.by_device.values_mut() {
                    held.remove(&key);
                }
                state.apply(key, false)
            }
            Input::Lost(source) => {
                let lost = self.by_device.remove(&source)?;
                state.held.retain(|key| {
                    !lost.contains(key) || self.by_device.values().any(|held| held.contains(key))
                });
                if state.down_at.is_some() && !state.chord.fully_held(&state.held) {
                    state.down_at = None;
                    return (!state.cancelled).then_some(Event::Cancelled);
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Input::{Key, Lost};
    use KeyCode as K;

    #[test]
    fn discovery_retries_after_udev_and_skips_a_live_reader() {
        let mut inputs = Inputs::default();
        let path = PathBuf::from("event4");
        let before = [(path.clone(), (1, 0, 0))];
        let after = [(path.clone(), (1, 1, 0))];
        inputs.refresh(before.clone(), |_| {
            Err(io::ErrorKind::PermissionDenied.into())
        });
        inputs.refresh(before, |_| {
            panic!("reprobed an unchanged inaccessible node")
        });

        let (unplug, attached) = channel::<()>();
        let mut gate = Some(attached);
        inputs.refresh(after.clone(), |_| {
            let gate = gate.take().unwrap();
            Ok(Some(thread::spawn(move || {
                let _ = gate.recv();
            })))
        });
        inputs.refresh(after.clone(), |_| panic!("duplicate reader"));

        drop(unplug);
        inputs.readers.remove(&path).unwrap().join().unwrap();
        inputs.refresh(after, |_| Ok(Some(thread::spawn(|| {}))));
        assert!(inputs.readers.contains_key(&path));
    }

    #[test]
    fn a_remapper_echo_still_ends_on_the_first_release() {
        let mut keys = Keys::default();
        let mut state = PttState::new(Chord::parse("ctrl").unwrap());
        let mut send = |input| keys.apply(&mut state, input);
        assert_eq!(send(Key(1, K::KEY_LEFTCTRL, true)), Some(Event::Pressed));
        assert_eq!(send(Key(2, K::KEY_LEFTCTRL, true)), None);
        assert!(matches!(
            send(Key(1, K::KEY_LEFTCTRL, false)),
            Some(Event::Released { .. })
        ));
        assert_eq!(send(Lost(2)), None);
        assert!(state.held.is_empty());
    }

    #[test]
    fn disconnect_cancels_a_hold_and_replug_can_reuse_the_descriptor() {
        let mut keys = Keys::default();
        let mut state = PttState::new(Chord::parse("ctrl+d").unwrap());
        let mut send = |input| keys.apply(&mut state, input);

        assert_eq!(send(Key(1, K::KEY_LEFTCTRL, true)), None);
        assert_eq!(send(Key(1, K::KEY_D, true)), Some(Event::Pressed));
        assert_eq!(send(Lost(1)), Some(Event::Cancelled));
        assert_eq!(send(Lost(1)), None);
        assert_eq!(send(Key(1, K::KEY_D, true)), None);
        assert_eq!(send(Key(1, K::KEY_LEFTCTRL, true)), Some(Event::Pressed));
        assert!(matches!(
            send(Key(1, K::KEY_D, false)),
            Some(Event::Released { .. })
        ));
    }

    #[test]
    fn a_split_chord_loses_only_the_disconnected_boards_keys() {
        let mut keys = Keys::default();
        let mut state = PttState::new(Chord::parse("ctrl+d").unwrap());
        keys.apply(&mut state, Key(1, K::KEY_LEFTCTRL, true));
        assert_eq!(
            keys.apply(&mut state, Key(2, K::KEY_D, true)),
            Some(Event::Pressed)
        );
        assert_eq!(keys.apply(&mut state, Lost(1)), Some(Event::Cancelled));
        assert_eq!(state.held, HashSet::from([K::KEY_D]));
        assert_eq!(keys.apply(&mut state, Key(2, K::KEY_D, false)), None);
        assert!(state.retune(&Chord::parse("shift").unwrap()));
    }

    #[test]
    fn losing_an_unrelated_device_or_duplicate_does_not_end_the_hold() {
        let mut keys = Keys::default();
        let mut state = PttState::new(Chord::parse("ctrl+d").unwrap());
        keys.apply(&mut state, Key(1, K::KEY_LEFTCTRL, true));
        assert_eq!(
            keys.apply(&mut state, Key(1, K::KEY_D, true)),
            Some(Event::Pressed)
        );
        assert_eq!(keys.apply(&mut state, Key(2, K::KEY_LEFTCTRL, true)), None);
        assert_eq!(keys.apply(&mut state, Key(2, K::KEY_D, true)), None);
        keys.apply(&mut state, Key(3, K::KEY_LEFTALT, true));
        assert_eq!(keys.apply(&mut state, Lost(3)), None);
        assert_eq!(keys.apply(&mut state, Lost(1)), None);
        assert_eq!(state.held, HashSet::from([K::KEY_LEFTCTRL, K::KEY_D]));
        assert!(matches!(
            keys.apply(&mut state, Key(2, K::KEY_D, false)),
            Some(Event::Released { .. })
        ));
    }

    #[test]
    fn a_cancelled_shortcut_cannot_cancel_twice_on_loss() {
        let mut keys = Keys::default();
        let mut state = PttState::new(Chord::parse("ctrl").unwrap());
        assert_eq!(
            keys.apply(&mut state, Key(1, K::KEY_LEFTCTRL, true)),
            Some(Event::Pressed)
        );
        assert_eq!(
            keys.apply(&mut state, Key(1, K::KEY_C, true)),
            Some(Event::Cancelled)
        );
        assert_eq!(keys.apply(&mut state, Lost(1)), None);
        assert!(state.held.is_empty());
        assert!(state.retune(&Chord::parse("shift").unwrap()));
    }
}
