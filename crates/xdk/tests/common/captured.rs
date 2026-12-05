//! A `tracing` writer that keeps what a subscriber formats, so a test can read
//! the events the code under test emits.

use std::io::Write;
use std::sync::{Arc, Mutex, Once};

use tracing::subscriber::{Interest, Subscriber};
use tracing::{Event, Metadata, span};

#[derive(Clone)]
pub struct Captured(Arc<Mutex<Vec<u8>>>);

impl Default for Captured {
    fn default() -> Self {
        ask_at_every_event();
        Self(Arc::default())
    }
}

impl Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Captured {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

/// While a process holds one subscriber, `tracing` asks the thread that first
/// reaches a log call whether anything wants it, and keeps the answer. Under
/// `cargo test` that thread can belong to a test with no subscriber, which
/// turns the call off for a capturing test beside it. A global default that
/// answers "sometimes" has each event ask the subscriber of its own thread.
fn ask_at_every_event() {
    static INSTALL: Once = Once::new();
    INSTALL.call_once(|| {
        tracing::subscriber::set_global_default(RecordsNothing)
            .expect("no other global subscriber in this test binary");
    });
}

struct RecordsNothing;

impl Subscriber for RecordsNothing {
    fn register_callsite(&self, _: &'static Metadata<'static>) -> Interest {
        Interest::sometimes()
    }

    fn enabled(&self, _: &Metadata<'_>) -> bool {
        false
    }

    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }

    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}

    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}

    fn event(&self, _: &Event<'_>) {}

    fn enter(&self, _: &span::Id) {}

    fn exit(&self, _: &span::Id) {}
}
