use std::{
    cell::{Cell, RefCell},
    rc::{Rc, Weak},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    time::Duration,
};

use gtk::prelude::*;

use crate::otp::Account;

mod capture;

use capture::{CameraFrame, ScanEvent, scan_camera};

struct ScanSession {
    cancelled: Arc<AtomicBool>,
    poll: Option<glib::SourceId>,
}

impl Drop for ScanSession {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
        if let Some(poll) = self.poll.take() {
            poll.remove();
        }
    }
}

#[derive(Clone)]
struct ScanUi {
    dialog: glib::WeakRef<gtk::Dialog>,
    picture: glib::WeakRef<gtk::Picture>,
    status: glib::WeakRef<gtk::Label>,
    restart: glib::WeakRef<gtk::Button>,
    saving: Rc<Cell<bool>>,
    on_saved: Rc<dyn Fn()>,
}

pub fn build_page(dialog: &gtk::Dialog, on_saved: impl Fn() + 'static) -> gtk::Box {
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let status = gtk::Label::new(Some("Point your camera at an authenticator QR code."));
    status.set_wrap(true);
    status.set_xalign(0.0);
    let picture = gtk::Picture::new();
    picture.set_can_shrink(true);
    picture.set_size_request(240, 180);
    let restart = gtk::Button::with_label("Restart camera");
    content.append(&status);
    content.append(&picture);
    content.append(&restart);
    let ui = ScanUi {
        dialog: dialog.downgrade(),
        picture: picture.downgrade(),
        status: status.downgrade(),
        restart: restart.downgrade(),
        saving: Rc::new(Cell::new(false)),
        on_saved: Rc::new(on_saved),
    };
    let session: Rc<RefCell<Option<ScanSession>>> = Rc::new(RefCell::new(None));
    let map_ui = ui.clone();
    let map_session = session.clone();
    content.connect_map(move |_| {
        if !map_ui.saving.get() {
            start_scan(&map_ui, &map_session);
        }
    });
    let unmap_ui = ui.clone();
    let unmap_session = session.clone();
    content.connect_unmap(move |_| {
        unmap_session.borrow_mut().take();
        if let Some(picture) = unmap_ui.picture.upgrade() {
            picture.set_paintable(gtk::gdk::Paintable::NONE);
        }
    });
    restart.connect_clicked(move |_| start_scan(&ui, &session));
    content
}

// A callback that returns Break must relinquish its SourceId before dropping the session.
fn finish_poll(session: &Weak<RefCell<Option<ScanSession>>>) {
    if let Some(session) = session.upgrade() {
        if let Some(active) = session.borrow_mut().as_mut() {
            active.poll.take();
        }
        session.borrow_mut().take();
    }
}

fn start_scan(ui: &ScanUi, session: &Rc<RefCell<Option<ScanSession>>>) {
    if ui.saving.get() {
        return;
    }
    session.borrow_mut().take();
    let (Some(picture), Some(status), Some(restart)) = (
        ui.picture.upgrade(),
        ui.status.upgrade(),
        ui.restart.upgrade(),
    ) else {
        return;
    };
    picture.set_paintable(gtk::gdk::Paintable::NONE);
    picture.set_visible(true);
    status.set_text("Starting camera…");
    restart.set_label("Restart camera");
    let cancelled = Arc::new(AtomicBool::new(false));
    let latest = Arc::new(Mutex::new(None::<CameraFrame>));
    let (sender, receiver) = mpsc::channel();
    let worker_cancelled = cancelled.clone();
    let worker_latest = latest.clone();
    let worker = std::thread::Builder::new()
        .name("qr-camera".into())
        .spawn(move || {
            if let Err(error) = scan_camera(&worker_cancelled, &worker_latest, &sender)
                && !worker_cancelled.load(Ordering::Relaxed)
            {
                let _ = sender.send(ScanEvent::Error(error));
            }
        });
    if worker.is_err() {
        status.set_text("Could not start the camera. Try again.");
        restart.set_label("Retry camera");
        return;
    }
    let ui = ui.clone();
    let weak_session = Rc::downgrade(session);
    let poll = glib::timeout_add_local(Duration::from_millis(50), move || {
        let result = poll_scan(&ui, &receiver, &latest);
        if result == glib::ControlFlow::Break {
            finish_poll(&weak_session);
        }
        result
    });
    *session.borrow_mut() = Some(ScanSession {
        cancelled,
        poll: Some(poll),
    });
}

fn poll_scan(
    ui: &ScanUi,
    receiver: &mpsc::Receiver<ScanEvent>,
    latest: &Mutex<Option<CameraFrame>>,
) -> glib::ControlFlow {
    let (Some(dialog), Some(picture), Some(status), Some(restart)) = (
        ui.dialog.upgrade(),
        ui.picture.upgrade(),
        ui.status.upgrade(),
        ui.restart.upgrade(),
    ) else {
        return glib::ControlFlow::Break;
    };
    while let Ok(event) = receiver.try_recv() {
        match event {
            ScanEvent::Found(account) => {
                picture.set_paintable(gtk::gdk::Paintable::NONE);
                picture.set_visible(false);
                save_scanned_account(ui, account, dialog, status, restart);
                return glib::ControlFlow::Break;
            }
            ScanEvent::Invalid(error) => status.set_text(error),
            ScanEvent::Error(error) => {
                picture.set_paintable(gtk::gdk::Paintable::NONE);
                status.set_text(&error);
                restart.set_label("Retry camera");
                return glib::ControlFlow::Break;
            }
        }
    }
    if let Some(frame) = latest.lock().ok().and_then(|mut latest| latest.take()) {
        show_preview(&picture, &status, frame);
    }
    glib::ControlFlow::Continue
}

fn save_scanned_account(
    ui: &ScanUi,
    account: Account,
    dialog: gtk::Dialog,
    status: gtk::Label,
    restart: gtk::Button,
) {
    status.set_text("QR code found. Saving account…");
    restart.set_sensitive(false);
    ui.saving.set(true);
    let on_saved = ui.on_saved.clone();
    let saving = ui.saving.clone();
    glib::spawn_future_local(async move {
        let result = crate::secret::write_account(&account).await;
        saving.set(false);
        match result {
            Ok(()) => {
                on_saved();
                dialog.close();
            }
            Err(error) => {
                status.set_text(&format!(
                    "Could not save account: {error}. Scan again to retry."
                ));
                restart.set_label("Scan again");
                restart.set_sensitive(true);
            }
        }
    });
}

fn show_preview(picture: &gtk::Picture, status: &gtk::Label, frame: CameraFrame) {
    if status.text() == "Starting camera…" {
        status.set_text("Point your camera at the QR code. Keep it steady and fully visible.");
    }
    let bytes = glib::Bytes::from_owned(frame.rgb);
    let texture = gtk::gdk::MemoryTexture::new(
        frame.width as i32,
        frame.height as i32,
        gtk::gdk::MemoryFormat::R8g8b8,
        &bytes,
        frame.width * 3,
    );
    picture.set_paintable(Some(&texture));
}
