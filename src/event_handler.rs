use std::time::Duration;

use crossterm::event::{Event, EventStream, MouseEvent, MouseEventKind};
use futures::{FutureExt, StreamExt};
use tokio::{sync::mpsc, task::JoinHandle};

#[derive(Debug, Clone)]
pub(crate) enum EventKind {
    Error(String),
    Tick,
    Interaction(Event),
}

#[derive(Debug)]
pub(crate) struct EventHandler {
    _tx: mpsc::UnboundedSender<EventKind>,
    rx: mpsc::UnboundedReceiver<EventKind>,
    task: JoinHandle<()>,
}

impl EventHandler {
    pub(crate) fn new(tick_rate: Duration) -> Self {
        let (tx, rx) = mpsc::unbounded_channel();
        let _tx = tx.clone();

        let task = tokio::spawn(async move {
            let mut reader = EventStream::new();
            let mut interval = tokio::time::interval(tick_rate);
            loop {
                let crossterm_event = reader.next().fuse();
                tokio::select! {
                  maybe_event = crossterm_event => {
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

        Self { _tx, rx, task }
    }

    pub(crate) async fn next(&mut self) -> Result<EventKind, std::io::Error> {
        self.rx.recv().await.ok_or(std::io::Error::new(
            std::io::ErrorKind::BrokenPipe,
            "Event channel closed",
        ))
    }
}
