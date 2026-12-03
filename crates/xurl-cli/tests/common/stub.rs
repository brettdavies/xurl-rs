//! A one-connection server for a test whose subject is how `xr` reads an
//! answer that breaks off, which a mock server cannot send.
//!
//! The thread accepts without blocking and gives up when [`Stub::finish`]
//! says the run is over, so a request that never comes fails the test where a
//! blocking `accept` and `join` would hold it until the runner kills it.

use std::io::{ErrorKind, Read, Write};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::bounded::PATIENCE;

const POLL: Duration = Duration::from_millis(5);

pub struct Stub {
    port: u16,
    over: Arc<AtomicBool>,
    thread: JoinHandle<bool>,
}

impl Stub {
    /// Binds a loopback port and answers the first request that arrives with
    /// `answer`, bytes as given, then closes the connection.
    pub fn answering(answer: impl Into<Vec<u8>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a loopback port");
        listener.set_nonblocking(true).expect("a non-blocking stub");
        let port = listener.local_addr().expect("its address").port();
        let over = Arc::new(AtomicBool::new(false));
        let answer = answer.into();
        let thread = thread::spawn({
            let over = Arc::clone(&over);
            move || serve(&listener, &over, &answer)
        });
        Self { port, over, thread }
    }

    /// The origin the stub listens on.
    pub fn base(&self) -> String {
        format!("http://127.0.0.1:{}", self.port)
    }

    /// Ends the stub, and fails the test when no request reached it.
    pub fn finish(self) {
        self.over.store(true, Ordering::SeqCst);
        let served = self.thread.join().expect("the stub ends");
        assert!(served, "no request reached the stub on port {}", self.port);
    }
}

fn serve(listener: &TcpListener, over: &AtomicBool, answer: &[u8]) -> bool {
    loop {
        match listener.accept() {
            Ok((mut stream, _)) => {
                stream.set_nonblocking(false).expect("a blocking stream");
                stream
                    .set_read_timeout(Some(PATIENCE))
                    .expect("a read timeout");
                let mut request = Vec::new();
                let mut buf = [0u8; 4096];
                while !has_head(&request) {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => request.extend_from_slice(&buf[..n]),
                    }
                }
                stream.write_all(answer).expect("answer in part");
                return has_head(&request);
            }
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if over.load(Ordering::SeqCst) {
                    return false;
                }
                thread::sleep(POLL);
            }
            Err(e) => panic!("the stub could not accept: {e}"),
        }
    }
}

fn has_head(request: &[u8]) -> bool {
    request.windows(4).any(|w| w == b"\r\n\r\n")
}
