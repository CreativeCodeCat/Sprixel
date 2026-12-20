//! Files dropped on a window under Wayland.
//!
//! winit 0.30 has no drag and drop on Wayland, so this listens for it itself, on winit's own Wayland
//! connection: each seat's data device offers dropped files as a `text/uri-list`, which is read on a
//! background thread and turned into paths. If anything here fails, drag and drop is simply off.

use std::collections::HashMap;
use std::ffi::OsString;
use std::io::Read;
use std::os::fd::AsFd;
use std::os::unix::ffi::OsStringExt;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use wayland_client::backend::Backend;
use wayland_client::protocol::wl_data_device::{self, WlDataDevice};
use wayland_client::protocol::wl_data_device_manager::{DndAction, WlDataDeviceManager};
use wayland_client::protocol::wl_data_offer::{self, WlDataOffer};
use wayland_client::protocol::wl_registry::{self, WlRegistry};
use wayland_client::protocol::wl_seat::WlSeat;
use wayland_client::{event_created_child, Connection, Dispatch, EventQueue, Proxy, QueueHandle};

const URI_LIST: &str = "text/uri-list";

/// Files dropped on one surface, at surface-local logical coordinates.
pub struct Dropped {
    /// The `wl_surface` pointer of the window they were dropped on.
    pub surface: usize,
    pub x: f64,
    pub y: f64,
    pub paths: Vec<PathBuf>,
}

/// A drag over one of our surfaces.
struct Hover {
    offer: WlDataOffer,
    surface: usize,
    x: f64,
    y: f64,
    accepted: bool,
}

/// A drop whose file list is still being read.
struct Reading {
    offer: WlDataOffer,
    surface: usize,
    x: f64,
    y: f64,
    data: Receiver<String>,
}

#[derive(Default)]
struct State {
    manager: Option<WlDataDeviceManager>,
    seats: Vec<WlSeat>,
    devices: Vec<WlDataDevice>,
    /// The types each offer has announced, by the offer's protocol id. Entries go when their offer is
    /// destroyed, before the id can be used again.
    mimes: HashMap<u32, Vec<String>>,
    hover: Option<Hover>,
    reading: Vec<Reading>,
}

impl State {
    /// A data device for every seat, once the data device manager is known.
    fn make_devices(&mut self, qh: &QueueHandle<State>) {
        let Some(manager) = &self.manager else { return };
        while self.devices.len() < self.seats.len() {
            let seat = &self.seats[self.devices.len()];
            self.devices.push(manager.get_data_device(seat, qh, ()));
        }
    }

    fn end_hover(&mut self) {
        if let Some(h) = self.hover.take() {
            self.mimes.remove(&h.offer.id().protocol_id());
            h.offer.destroy();
        }
    }
}

/// Listens for files dropped on any window of the program.
pub struct DropTarget {
    conn: Connection,
    queue: EventQueue<State>,
    state: State,
}

impl DropTarget {
    /// Listens on the Wayland connection of `display`, or returns None if the compositor offers no
    /// drag and drop.
    ///
    /// # Safety
    /// `display` must be winit's live `wl_display`, and it must outlive the returned value.
    pub unsafe fn new(display: *mut std::ffi::c_void) -> Option<Self> {
        let backend = unsafe { Backend::from_foreign_display(display.cast()) };
        let conn = Connection::from_backend(backend);
        let mut queue = conn.new_event_queue();
        let qh = queue.handle();
        conn.display().get_registry(&qh, ());
        let mut state = State::default();
        queue.roundtrip(&mut state).ok()?;
        state.manager.is_some().then_some(Self { conn, queue, state })
    }

    /// The files dropped since the last call.
    pub fn poll(&mut self) -> Vec<Dropped> {
        if self.queue.dispatch_pending(&mut self.state).is_err() {
            return Vec::new();
        }
        let mut out = Vec::new();
        let mimes = &mut self.state.mimes;
        self.state.reading.retain(|r| {
            let text = match r.data.try_recv() {
                Err(TryRecvError::Empty) => return true,
                Ok(text) => Some(text),
                Err(TryRecvError::Disconnected) => None,
            };
            if r.offer.version() >= 3 {
                r.offer.finish();
            }
            mimes.remove(&r.offer.id().protocol_id());
            r.offer.destroy();
            if let Some(text) = text {
                out.push(Dropped { surface: r.surface, x: r.x, y: r.y, paths: parse_uri_list(&text) });
            }
            false
        });
        let _ = self.conn.flush();
        out
    }
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global { name, interface, version } = event {
            match interface.as_str() {
                "wl_data_device_manager" if state.manager.is_none() => {
                    state.manager = Some(registry.bind(name, version.min(3), qh, ()));
                }
                "wl_seat" => state.seats.push(registry.bind(name, 1, qh, ())),
                _ => return,
            }
            state.make_devices(qh);
        }
    }
}

impl Dispatch<WlSeat, ()> for State {
    fn event(_: &mut Self, _: &WlSeat, _: <WlSeat as Proxy>::Event, _: &(), _: &Connection, _: &QueueHandle<Self>) {}
}

impl Dispatch<WlDataDeviceManager, ()> for State {
    fn event(
        _: &mut Self,
        _: &WlDataDeviceManager,
        _: <WlDataDeviceManager as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

impl Dispatch<WlDataOffer, ()> for State {
    fn event(
        state: &mut Self,
        offer: &WlDataOffer,
        event: wl_data_offer::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
        if let wl_data_offer::Event::Offer { mime_type } = event {
            state.mimes.entry(offer.id().protocol_id()).or_default().push(mime_type);
        }
    }
}

impl Dispatch<WlDataDevice, ()> for State {
    fn event(
        state: &mut Self,
        _: &WlDataDevice,
        event: wl_data_device::Event,
        _: &(),
        conn: &Connection,
        _: &QueueHandle<Self>,
    ) {
        match event {
            wl_data_device::Event::Enter { serial, surface, x, y, id } => {
                state.end_hover();
                let Some(offer) = id else { return };
                let accepted =
                    state.mimes.get(&offer.id().protocol_id()).is_some_and(|m| m.iter().any(|t| t == URI_LIST));
                if accepted {
                    offer.accept(serial, Some(URI_LIST.into()));
                    if offer.version() >= 3 {
                        offer.set_actions(DndAction::Copy, DndAction::Copy);
                    }
                } else {
                    offer.accept(serial, None);
                }
                let surface = surface.id().as_ptr() as usize;
                state.hover = Some(Hover { offer, surface, x, y, accepted });
            }
            wl_data_device::Event::Motion { x, y, .. } => {
                if let Some(h) = &mut state.hover {
                    (h.x, h.y) = (x, y);
                }
            }
            wl_data_device::Event::Leave => state.end_hover(),
            wl_data_device::Event::Drop => {
                let Some(h) = state.hover.take() else { return };
                if !h.accepted {
                    state.mimes.remove(&h.offer.id().protocol_id());
                    h.offer.destroy();
                    return;
                }
                let Ok((mut reader, writer)) = std::io::pipe() else {
                    state.mimes.remove(&h.offer.id().protocol_id());
                    h.offer.destroy();
                    return;
                };
                h.offer.receive(URI_LIST.into(), writer.as_fd());
                drop(writer);
                let _ = conn.flush();
                // The sending program writes the list in its own time, so read it off the UI thread.
                let (tx, rx) = mpsc::channel();
                std::thread::spawn(move || {
                    let mut text = String::new();
                    if reader.read_to_string(&mut text).is_ok() {
                        let _ = tx.send(text);
                    }
                });
                state.reading.push(Reading { offer: h.offer, surface: h.surface, x: h.x, y: h.y, data: rx });
            }
            wl_data_device::Event::Selection { id: Some(offer) } => {
                // The clipboard isn't used here; let go of what it offers.
                state.mimes.remove(&offer.id().protocol_id());
                offer.destroy();
            }
            _ => {}
        }
    }

    event_created_child!(State, WlDataDevice, [
        wl_data_device::EVT_DATA_OFFER_OPCODE => (WlDataOffer, ()),
    ]);
}

/// The local files in a `text/uri-list`: one URI a line, `#` lines are comments, and paths are
/// percent-encoded.
pub fn parse_uri_list(text: &str) -> Vec<PathBuf> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| l.strip_prefix("file://"))
        .map(|rest| {
            // `file:///path`, or `file://host/path`.
            let path = if rest.starts_with('/') { rest } else { rest.find('/').map_or("", |i| &rest[i..]) };
            PathBuf::from(OsString::from_vec(percent_decode(path)))
        })
        .filter(|p| !p.as_os_str().is_empty())
        .collect()
}

fn percent_decode(s: &str) -> Vec<u8> {
    let b = s.as_bytes();
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push(h * 16 + l);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_uri_list_becomes_local_paths() {
        let list = "# from the file manager\r\nfile:///home/me/My%20Art/ghost.png\r\nfile://laptop/tmp/a%25b.sprixel\r\nhttps://example.com/x.png\r\n\r\n";
        assert_eq!(
            parse_uri_list(list),
            vec![PathBuf::from("/home/me/My Art/ghost.png"), PathBuf::from("/tmp/a%b.sprixel")]
        );
    }

    #[test]
    fn broken_escapes_are_kept_as_they_are() {
        assert_eq!(percent_decode("/a%2"), b"/a%2".to_vec());
        assert_eq!(percent_decode("/a%zz"), b"/a%zz".to_vec());
        assert_eq!(percent_decode("/%C3%A9"), "/é".as_bytes().to_vec());
    }
}
