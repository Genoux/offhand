//! The transcript on the clipboard, served by Offhand itself.
//!
//! wl-clipboard-rs serves a copy on a background thread and reports nothing
//! about who read it or when, so the only way to hand the user's clipboard back
//! was a timer guessing how long the focused app takes to ask. Serving it here
//! sees every read, which lets the restore wait for the one the paste caused.

use anyhow::{Context, Result, bail};
use std::fs::File;
use std::io::Write;
use std::os::fd::{AsRawFd, OwnedFd};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use wayland_client::protocol::{wl_registry, wl_seat};
use wayland_client::{Connection, Dispatch, QueueHandle, delegate_noop, event_created_child};
use wayland_protocols::ext::data_control::v1::client::{
    ext_data_control_device_v1::{self, ExtDataControlDeviceV1},
    ext_data_control_manager_v1::ExtDataControlManagerV1,
    ext_data_control_offer_v1::ExtDataControlOfferV1,
    ext_data_control_source_v1::{self, ExtDataControlSourceV1},
};
use wayland_protocols_wlr::data_control::v1::client::{
    zwlr_data_control_device_v1::{self, ZwlrDataControlDeviceV1},
    zwlr_data_control_manager_v1::ZwlrDataControlManagerV1,
    zwlr_data_control_offer_v1::ZwlrDataControlOfferV1,
    zwlr_data_control_source_v1::{self, ZwlrDataControlSourceV1},
};

/// The types wl-clipboard-rs offers for text, so a terminal asking for
/// `UTF8_STRING` and a browser asking for `text/plain;charset=utf-8` both get it.
const TEXT_TYPES: [&str; 5] = [
    "text/plain;charset=utf-8",
    "text/plain",
    "UTF8_STRING",
    "STRING",
    "TEXT",
];

#[derive(Default)]
struct Clipboard {
    seat: Option<wl_seat::WlSeat>,
    ext: Option<ExtDataControlManagerV1>,
    wlr: Option<ZwlrDataControlManagerV1>,
    text: Box<[u8]>,
    reads: Option<Sender<Instant>>,
    replaced: bool,
}

/// Put `text` on the clipboard, returning once the compositor has made it the
/// selection.
///
/// The receiver gets, for every read served in full, the moment it was asked
/// for. It disconnects once anything else takes the clipboard over.
pub fn stage(text: &str) -> Result<Receiver<Instant>> {
    let connection = Connection::connect_to_env().context("no wayland display")?;
    let mut queue = connection.new_event_queue();
    let handle = queue.handle();
    connection.display().get_registry(&handle, ());

    let (reads, read) = channel();
    let mut clipboard = Clipboard {
        text: text.as_bytes().into(),
        reads: Some(reads),
        ..Clipboard::default()
    };
    queue
        .roundtrip(&mut clipboard)
        .context("wayland registry roundtrip")?;

    let seat = clipboard
        .seat
        .clone()
        .context("compositor offers no wl_seat")?;
    if let Some(manager) = clipboard.ext.clone() {
        let source = manager.create_data_source(&handle, ());
        TEXT_TYPES
            .iter()
            .for_each(|kind| source.offer(kind.to_string()));
        manager
            .get_data_device(&seat, &handle, ())
            .set_selection(Some(&source));
    } else if let Some(manager) = clipboard.wlr.clone() {
        let source = manager.create_data_source(&handle, ());
        TEXT_TYPES
            .iter()
            .for_each(|kind| source.offer(kind.to_string()));
        manager
            .get_data_device(&seat, &handle, ())
            .set_selection(Some(&source));
    } else {
        bail!("compositor implements neither ext nor wlr data-control");
    }

    // The paste chord is sent the moment this returns, and the app it reaches
    // must find the transcript rather than whatever was there before.
    queue
        .roundtrip(&mut clipboard)
        .context("setting the selection")?;

    std::thread::spawn(move || {
        while !clipboard.replaced && queue.blocking_dispatch(&mut clipboard).is_ok() {}
    });
    Ok(read)
}

impl Clipboard {
    fn serve(&self, fd: OwnedFd) {
        let asked = Instant::now();
        if write_all(fd, &self.text).is_ok()
            && let Some(reads) = &self.reads
        {
            let _ = reads.send(asked);
        }
    }
}

/// The reader made this pipe and may have made it non-blocking, and a write
/// that stops at `EAGAIN` hands the app half a transcript.
fn write_all(fd: OwnedFd, bytes: &[u8]) -> std::io::Result<()> {
    let raw = fd.as_raw_fd();
    // SAFETY: `raw` is a descriptor `fd` owns for the length of both calls.
    unsafe {
        let flags = libc::fcntl(raw, libc::F_GETFL);
        if flags >= 0 {
            libc::fcntl(raw, libc::F_SETFL, flags & !libc::O_NONBLOCK);
        }
    }
    File::from(fd).write_all(bytes)
}

impl Dispatch<wl_registry::WlRegistry, ()> for Clipboard {
    fn event(
        state: &mut Self,
        registry: &wl_registry::WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        queue: &QueueHandle<Self>,
    ) {
        let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
        else {
            return;
        };
        match &interface[..] {
            "wl_seat" if state.seat.is_none() => {
                state.seat = Some(registry.bind(name, version.min(7), queue, ()));
            }
            "ext_data_control_manager_v1" => state.ext = Some(registry.bind(name, 1, queue, ())),
            "zwlr_data_control_manager_v1" => state.wlr = Some(registry.bind(name, 1, queue, ())),
            _ => {}
        }
    }
}

delegate_noop!(Clipboard: ignore wl_seat::WlSeat);

/// The two protocols are the same interface under two names: ext is the
/// standardised one, wlr the one older compositors still only speak.
macro_rules! data_control {
    ($manager:ty, $offer:ty, $device:ty, $device_events:ident, $source:ty, $source_events:ident) => {
        delegate_noop!(Clipboard: ignore $manager);
        delegate_noop!(Clipboard: ignore $offer);

        impl Dispatch<$device, ()> for Clipboard {
            fn event(
                _: &mut Self,
                _: &$device,
                _: $device_events::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
            }

            event_created_child!(Clipboard, $device, [
                $device_events::EVT_DATA_OFFER_OPCODE => ($offer, ()),
            ]);
        }

        impl Dispatch<$source, ()> for Clipboard {
            fn event(
                state: &mut Self,
                source: &$source,
                event: $source_events::Event,
                _: &(),
                _: &Connection,
                _: &QueueHandle<Self>,
            ) {
                match event {
                    $source_events::Event::Send { fd, .. } => state.serve(fd),
                    $source_events::Event::Cancelled => {
                        source.destroy();
                        state.replaced = true;
                    }
                    _ => {}
                }
            }
        }
    };
}

data_control!(
    ExtDataControlManagerV1,
    ExtDataControlOfferV1,
    ExtDataControlDeviceV1,
    ext_data_control_device_v1,
    ExtDataControlSourceV1,
    ext_data_control_source_v1
);
data_control!(
    ZwlrDataControlManagerV1,
    ZwlrDataControlOfferV1,
    ZwlrDataControlDeviceV1,
    zwlr_data_control_device_v1,
    ZwlrDataControlSourceV1,
    zwlr_data_control_source_v1
);
