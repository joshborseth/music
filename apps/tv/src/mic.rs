//! The singer's mic: while Karaoke mode is on, the TV keeps a WebSocket
//! open to the server's `/tv/karaoke/listen`, which passes on what a phone
//! on the Sing page hears (`packages/shared/src/karaoke.ts`): who holds the
//! mic, and their pitch about thirty times a second. The fixtures in
//! `fixtures/karaoke/` hold examples both sides decode.

use std::time::{Duration, Instant};

use futures_util::StreamExt;
use serde::Deserialize;
use tokio_tungstenite::tungstenite::Message;

/// One reading of the singer: how long before the message was sent it was
/// heard (ms), their pitch (fractional MIDI, `None` when unclear), and how
/// loud they were, 0 to 1.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
pub struct MicSample(pub f64, pub Option<f64>, pub f64);

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "_tag")]
pub enum MicMessage {
    /// Who holds the mic now; `None` when nobody does.
    Singer {
        name: Option<String>,
    },
    Pitch {
        samples: Vec<MicSample>,
    },
}

const MIN_BACKOFF: Duration = Duration::from_millis(500);
const MAX_BACKOFF: Duration = Duration::from_secs(5);

/// Listen at `url` until the task is aborted, reconnecting when the socket
/// drops; `deliver` hears each message with when it arrived, and `None`
/// each time the connection is lost (nobody sings until it is back).
pub fn listen(
    runtime: &tokio::runtime::Handle,
    url: String,
    deliver: impl Fn(Option<(MicMessage, Instant)>) + Send + 'static,
) -> tokio::task::JoinHandle<()> {
    runtime.spawn(async move {
        let mut backoff = MIN_BACKOFF;
        loop {
            match tokio_tungstenite::connect_async(&url).await {
                Ok((mut socket, _)) => {
                    backoff = MIN_BACKOFF;
                    while let Some(frame) = socket.next().await {
                        match frame {
                            Ok(Message::Text(text)) => {
                                match serde_json::from_str::<MicMessage>(&text) {
                                    Ok(message) => deliver(Some((message, Instant::now()))),
                                    Err(error) => log::warn!("unreadable mic message: {error}"),
                                }
                            }
                            Ok(Message::Close(_)) | Err(_) => break,
                            Ok(_) => {}
                        }
                    }
                    deliver(None);
                }
                Err(error) => log::info!("cannot reach the mic at {url}: {error}"),
            }
            tokio::time::sleep(backoff).await;
            backoff = (backoff * 2).min(MAX_BACKOFF);
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture(name: &str) -> String {
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures/karaoke");
        std::fs::read_to_string(format!("{dir}/{name}")).unwrap()
    }

    #[test]
    fn decodes_the_shared_fixtures() {
        assert_eq!(
            serde_json::from_str::<MicMessage>(&fixture("tv-singer.json")).unwrap(),
            MicMessage::Singer {
                name: Some("Josh".into())
            }
        );
        assert_eq!(
            serde_json::from_str::<MicMessage>(&fixture("tv-singer-none.json")).unwrap(),
            MicMessage::Singer { name: None }
        );
        let MicMessage::Pitch { samples } =
            serde_json::from_str::<MicMessage>(&fixture("tv-pitch.json")).unwrap()
        else {
            panic!("a pitch message");
        };
        assert_eq!(samples[0], MicSample(96.0, Some(64.31), 0.42));
        assert_eq!(samples[1].1, None);
    }
}
