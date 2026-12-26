//! One end of the channel. An [`Endpoint`] reads frames as they arrive and keeps the current
//! [`Link`], one helper session, which SFTP uses as a byte stream through [`LinkStream`].
use crate::frame::{encode, Decoder, CLOSE, DATA, HELLO, MAGIC, MAX_PAYLOAD};
use std::collections::VecDeque;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use tokio::io::{AsyncRead, AsyncWrite, ReadBuf};

/// Hands one frame to the channel. It returns at once; the channel reports the frame's bytes as
/// sent later, through [`Endpoint::sent`] or [`Link::sent`]. False means the channel is gone.
pub type Sender = Arc<dyn Fn(Vec<u8>) -> bool + Send + Sync>;

/// Frame bytes handed to the channel and not yet reported sent, before writing waits.
pub const MOST_UNSENT: usize = 1024 * 1024;
/// SFTP bytes received and not yet read; more ends the session, since a reader has stopped.
pub const MOST_UNREAD: usize = 8 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Role {
    /// LinXTerm: waits for the helper's hello and answers it.
    Client,
    /// The helper: says hello when it starts.
    Helper,
}

struct State {
    incoming: VecDeque<u8>,
    reader: Option<Waker>,
    writer: Option<Waker>,
    unsent: usize,
    closed: bool,
    reason: Option<String>,
}

struct Shared {
    state: Mutex<State>,
    send: Sender,
    ended: tokio::sync::Notify,
}

/// One helper session over the channel.
#[derive(Clone)]
pub struct Link {
    shared: Arc<Shared>,
}

impl Link {
    fn new(send: Sender) -> Self {
        Self {
            shared: Arc::new(Shared {
                state: Mutex::new(State {
                    incoming: VecDeque::new(),
                    reader: None,
                    writer: None,
                    unsent: 0,
                    closed: false,
                    reason: None,
                }),
                send,
                ended: tokio::sync::Notify::new(),
            }),
        }
    }
    pub fn stream(&self) -> LinkStream {
        LinkStream { link: self.clone() }
    }
    /// The channel finished sending this many frame bytes.
    pub fn sent(&self, bytes: usize) {
        let waker = {
            let mut state = self.shared.state.lock().unwrap();
            state.unsent = state.unsent.saturating_sub(bytes);
            state.writer.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
    /// Tells the other side this session is over, then ends it here.
    pub fn close(&self) {
        if !self.is_closed() {
            (self.shared.send)(encode(CLOSE, &[]));
        }
        self.end("Closed.");
    }
    /// Ends this session here: reading returns end of file and writing fails.
    pub fn end(&self, reason: &str) {
        let (reader, writer) = {
            let mut state = self.shared.state.lock().unwrap();
            if !state.closed {
                state.closed = true;
                state.reason = Some(reason.to_string());
            }
            (state.reader.take(), state.writer.take())
        };
        reader.into_iter().chain(writer).for_each(Waker::wake);
        self.shared.ended.notify_waiters();
    }
    /// Frame bytes handed to the channel and not yet reported sent.
    pub fn unsent(&self) -> usize {
        self.shared.state.lock().unwrap().unsent
    }
    pub fn is_closed(&self) -> bool {
        self.shared.state.lock().unwrap().closed
    }
    /// Why the session ended, once it has.
    pub fn reason(&self) -> Option<String> {
        self.shared.state.lock().unwrap().reason.clone()
    }
    /// Waits until the session ends, from either side.
    pub async fn ended(&self) {
        loop {
            let notified = self.shared.ended.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            if self.is_closed() {
                return;
            }
            notified.await;
        }
    }
    fn deliver(&self, data: &[u8]) {
        let waker = {
            let mut state = self.shared.state.lock().unwrap();
            if state.closed {
                return;
            }
            if state.incoming.len() + data.len() > MOST_UNREAD {
                drop(state);
                self.end("The file helper sent more than LinXTerm read.");
                return;
            }
            state.incoming.extend(data);
            state.reader.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
    }
}

/// The frames of one channel, at one end.
pub struct Endpoint {
    role: Role,
    decoder: Decoder,
    current: Option<Link>,
    send: Sender,
}

impl Endpoint {
    pub fn new(role: Role, send: Sender) -> Self {
        Self {
            role,
            decoder: Decoder::default(),
            current: None,
            send,
        }
    }
    /// The helper starts a session by saying hello.
    pub fn start(&mut self) -> Link {
        if let Some(old) = self.current.take() {
            old.end("A new session started.");
        }
        (self.send)(encode(HELLO, MAGIC));
        let link = Link::new(self.send.clone());
        self.current = Some(link.clone());
        link
    }
    /// Bytes from the channel. For LinXTerm, a new [`Link`] when the helper has just said hello.
    pub fn received(&mut self, bytes: &[u8]) -> Option<Link> {
        let frames = match self.decoder.push(bytes) {
            Ok(frames) => frames,
            Err(error) => {
                self.ended(&error);
                return None;
            }
        };
        let mut started = None;
        for (kind, payload) in frames {
            match kind {
                HELLO if payload != MAGIC => {
                    self.ended("The file helper speaks a different version. Use the helper from this LinXTerm.");
                }
                HELLO if self.role == Role::Client => {
                    if let Some(old) = self.current.take() {
                        old.end("The file helper started again.");
                    }
                    (self.send)(encode(HELLO, MAGIC));
                    let link = Link::new(self.send.clone());
                    self.current = Some(link.clone());
                    started = Some(link);
                }
                HELLO => {}
                DATA => {
                    if let Some(link) = &self.current {
                        link.deliver(&payload);
                    }
                }
                _ => {
                    if let Some(link) = self.current.take() {
                        link.end("The other side closed the file session.");
                    }
                }
            }
        }
        started
    }
    /// The channel finished sending this many frame bytes.
    pub fn sent(&self, bytes: usize) {
        if let Some(link) = &self.current {
            link.sent(bytes);
        }
    }
    /// The channel itself ended, so the current session does too.
    pub fn ended(&mut self, reason: &str) {
        if let Some(link) = self.current.take() {
            link.end(reason);
        }
    }
    pub fn current(&self) -> Option<Link> {
        self.current.clone().filter(|link| !link.is_closed())
    }
}

/// A [`Link`] as a byte stream for SFTP.
pub struct LinkStream {
    link: Link,
}

impl LinkStream {
    pub fn link(&self) -> &Link {
        &self.link
    }
}

impl AsyncRead for LinkStream {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        let mut state = self.link.shared.state.lock().unwrap();
        if !state.incoming.is_empty() {
            let count = buf.remaining().min(state.incoming.len());
            let (front, back) = state.incoming.as_slices();
            let first = count.min(front.len());
            buf.put_slice(&front[..first]);
            buf.put_slice(&back[..count - first]);
            state.incoming.drain(..count);
            return Poll::Ready(Ok(()));
        }
        if state.closed {
            return Poll::Ready(Ok(()));
        }
        state.reader = Some(cx.waker().clone());
        Poll::Pending
    }
}

impl AsyncWrite for LinkStream {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let frame = {
            let mut state = self.link.shared.state.lock().unwrap();
            if state.closed {
                let reason = state.reason.clone().unwrap_or_default();
                return Poll::Ready(Err(std::io::Error::new(
                    std::io::ErrorKind::BrokenPipe,
                    reason,
                )));
            }
            if state.unsent >= MOST_UNSENT {
                state.writer = Some(cx.waker().clone());
                return Poll::Pending;
            }
            let frame = encode(DATA, &buf[..buf.len().min(MAX_PAYLOAD)]);
            state.unsent += frame.len();
            frame
        };
        let count = frame.len() - 5;
        if !(self.link.shared.send)(frame) {
            self.link.end("The RDP channel is closed.");
            return Poll::Ready(Err(std::io::Error::new(
                std::io::ErrorKind::BrokenPipe,
                "The RDP channel is closed.",
            )));
        }
        Poll::Ready(Ok(count))
    }
    fn poll_flush(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        Poll::Ready(Ok(()))
    }
    fn poll_shutdown(self: Pin<&mut Self>, _: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        self.link.close();
        Poll::Ready(Ok(()))
    }
}
