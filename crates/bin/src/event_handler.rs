use std::time::Duration;

use crossterm::event::{Event, EventStream, MouseEvent, MouseEventKind};
use futures::{FutureExt, StreamExt};
use tokio::{sync::mpsc, task::JoinHandle};

use vestacp_lite_lib::self_update::CustomRelease;

#[derive(Debug, Clone)]
pub(crate) enum EventKind {
    Error(String),
    Tick,
    Interaction(Event),
    UpdateAvailable(CustomRelease),
}

#[derive(Debug)]
pub(crate) struct EventHandler {
    tx: mpsc::UnboundedSender<EventKind>,
    rx: mpsc::UnboundedReceiver<EventKind>,
    _task: JoinHandle<()>,
}

impl EventHandler {
    pub(crate) fn new(tick_rate: Duration) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let tx2 = tx.clone();

        let task = tokio::spawn(async move {
            let mut reader = EventStream::new();
            let mut interval = tokio::time::interval(tick_rate);
            loop {
                let crossterm_event = reader.next().fuse();
                tokio::select! {
                  maybe_event = crossterm_event => {
                    tracing::trace!(?maybe_event);
                    match maybe_event {
                      Some(Ok(event)) => {
                        match event {

                          Event::Mouse(MouseEvent {
                                kind: MouseEventKind::Moved | MouseEventKind::Drag(..),
                                ..
                            }) => {
                                // Ignore spammy mouse movement events
                            }
                          event => {
                              tx.send(EventKind::Interaction(event)).unwrap();
                        }}
                      }
                      Some(Err(err)) => {
                        tx.send(EventKind::Error(err.to_string())).unwrap();
                      }
                      None => {},
                    }
                  },
                  _ = interval.tick() => {
                      tx.send(EventKind::Tick).unwrap();
                  },
                }
            }
        });

        Self {
            tx: tx2,
            rx,
            _task: task,
        }
    }

    pub(crate) async fn next(&mut self) -> Result<EventKind, std::io::Error> {
        self.rx.recv().await.ok_or(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "Event channel closed",
        ))
    }

    /// Get a sender to send custom events to the event handler
    pub(crate) fn sender(&self) -> mpsc::UnboundedSender<EventKind> {
        self.tx.clone()
    }
}
