//! Finding the sheet in a camera picture and drawing it straight takes a while for every picture,
//! so it is done on a thread of its own; the window only ever takes the latest result.

use cnc_vision::view::Finder;
use cnc_vision::{sheet, Gray};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::Arc;

/// Pixels to a millimetre the sheet is drawn straight at: a quarter of a millimetre, finer than
/// any webcam sees the sheet from half a metre, so nothing of the picture is lost.
pub(super) const PER_MM: f64 = 4.0;

// WHY the whole page and not only the inner area: the person should see the tags in the picture,
// to know the sheet lies whole in view. The outline is still traced on the inner area only
// ([`inner_of`]), so the tags never count as part of the tool.
/// The inner area ([`sheet::inner`]) of a picture of the whole page drawn at [`PER_MM`].
pub(super) fn inner_of(page: &Gray) -> Gray {
    let ((lo, hi), (o, _)) = (sheet::inner(), sheet::page());
    let px = |mm: f64| (mm * PER_MM).round() as usize;
    page.crop(px(lo[0] - o[0]), px(lo[1] - o[1]), px(hi[0] - lo[0]).max(1), px(hi[1] - lo[1]).max(1))
}

/// What the worker made of one camera picture.
pub(super) enum Seen {
    /// The sheet, drawn straight: the whole page with its tags ([`sheet::page`]).
    Sheet { flat: Arc<Gray>, tags: usize, mm_per_pixel: f64 },
    /// No sheet in the picture (too few markers, or all on one side).
    NoSheet,
}

/// The thread that finds the sheet in the camera's pictures and draws it straight.
pub(super) struct Worker {
    pictures: Sender<Arc<egui::ColorImage>>,
    seen: Receiver<Seen>,
    /// A picture was sent and its result has not come yet.
    busy: bool,
}

impl Worker {
    /// Start the thread; `ctx` is woken for every result. It ends when the worker is dropped.
    pub(super) fn start(ctx: egui::Context) -> Worker {
        let (pictures, inbox) = channel::<Arc<egui::ColorImage>>();
        let (outbox, seen) = channel();
        let _ = std::thread::Builder::new().name("scan".into()).spawn(move || {
            let mut finder: Option<Finder> = None;
            while let Ok(mut picture) = inbox.recv() {
                // only the latest counts
                while let Ok(newer) = inbox.try_recv() {
                    picture = newer;
                }
                let grey = gray_of(&picture);
                if finder.as_ref().is_none_or(|f| f.size() != (grey.width, grey.height)) {
                    finder = Some(Finder::new(grey.width, grey.height));
                }
                let Some(finder) = finder.as_mut() else { continue };
                let seen = match finder.find(&grey) {
                    Ok(view) => Seen::Sheet { flat: Arc::new(cnc_vision::view::rectify(&grey, &view, sheet::page(), PER_MM)), tags: view.tags, mm_per_pixel: view.mm_per_pixel() },
                    Err(_) => Seen::NoSheet,
                };
                if outbox.send(seen).is_err() {
                    break;
                }
                ctx.request_repaint();
            }
        });
        Worker { pictures, seen, busy: false }
    }

    /// Hand `picture` over, unless the last one is still being looked at. Returns whether it was taken.
    pub(super) fn offer(&mut self, picture: Arc<egui::ColorImage>) -> bool {
        if self.busy {
            return false;
        }
        self.busy = self.pictures.send(picture).is_ok();
        self.busy
    }

    /// What came back since the last call, oldest first.
    pub(super) fn results(&mut self) -> Vec<Seen> {
        let got: Vec<Seen> = self.seen.try_iter().collect();
        if !got.is_empty() {
            self.busy = false;
        }
        got
    }
}

/// A camera picture in grey (as the eye weighs the colours).
fn gray_of(picture: &egui::ColorImage) -> Gray {
    let pixels = picture.pixels.iter().map(|c| ((c.r() as u32 * 299 + c.g() as u32 * 587 + c.b() as u32 * 114) / 1000) as u8).collect();
    Gray { width: picture.size[0], height: picture.size[1], pixels }
}
