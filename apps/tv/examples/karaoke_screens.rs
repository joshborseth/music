//! Renders the karaoke stage to PNG files, from a real song's real chart.
//!
//! `MUSIC_SERVER_URL=http://127.0.0.1:4310 cargo run -p music-tv --features screenshots --example karaoke_screens -- <out-dir>`
//!
//! It asks the server to make the karaoke track of a song with timed
//! lyrics (a few minutes the first time), then draws the stage at a few
//! moments of it.

use std::time::Duration;

use music_tv::catalog::Client;
use music_tv::karaoke::{KaraokeTrack, TrackState};
use music_tv::screenshots::{Step, run, sample_view};

fn main() {
    let server =
        std::env::var("MUSIC_SERVER_URL").unwrap_or_else(|_| "http://127.0.0.1:4310".into());
    let out = std::path::PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "screens".into()));
    std::fs::create_dir_all(&out).expect("create the output folder");
    let runtime = tokio::runtime::Runtime::new().unwrap();
    let client = Client::new(server.clone());
    let query = std::env::var("KARAOKE_QUERY").unwrap_or_else(|_| "and i love her beatles".into());
    let shelves = runtime
        .block_on(client.search(&query))
        .expect("the server's /tv/search answers");
    let tracks: Vec<_> = shelves
        .iter()
        .flat_map(|shelf| shelf.cards.iter().filter_map(|card| card.track.clone()))
        .take(8)
        .collect();
    let current = tracks
        .iter()
        .position(|track| {
            runtime
                .block_on(client.lyrics(&track.video_id))
                .ok()
                .flatten()
                .is_some_and(|lyrics| !lyrics.lines.is_empty())
        })
        .expect("a song with timed lyrics");
    let video_id = tracks[current].video_id.clone();
    eprintln!(
        "making the karaoke track of {} ({video_id})",
        tracks[current].title
    );
    let chart = runtime.block_on(async {
        for _ in 0..240 {
            let answer = client
                .karaoke_prepare(vec![video_id.clone()])
                .await
                .expect("the server's /tv/karaoke/prepare answers");
            let track = &answer.tracks[0];
            match track.state {
                TrackState::Ready => {
                    return client.karaoke_chart(&video_id).await.expect("the chart");
                }
                TrackState::Failed | TrackState::Unavailable => {
                    panic!("no karaoke track: {:?}", track.message)
                }
                _ => eprintln!("{:?} {:.0}%", track.state, track.progress * 100.0),
            }
            tokio::time::sleep(Duration::from_secs(5)).await;
        }
        panic!("the karaoke track took too long");
    });
    drop(runtime);

    let ready = vec![KaraokeTrack {
        video_id: video_id.clone(),
        state: TrackState::Ready,
        progress: 1.0,
        message: None,
    }];
    let at = |seconds: f64| {
        let mut view = sample_view(tracks.clone(), current, true);
        // Paused, so the stage stays at this moment while it is drawn.
        view.playing = false;
        view.position_seconds = seconds;
        Step::Session(view)
    };
    let wait = |ms| Step::Wait(Duration::from_millis(ms));
    let first = &chart.lines[0];
    let mid_first = (first.start_seconds + first.end_seconds) / 2.0;
    let second = chart.lines.get(1).unwrap_or(first);
    let before_first = (first.start_seconds - 2.5).max(0.0);
    run(
        &server,
        &out,
        vec![
            at(1.0),
            wait(3000),
            Step::Rest,
            Step::Karaoke(
                vec![KaraokeTrack {
                    video_id: video_id.clone(),
                    state: TrackState::Separating,
                    progress: 0.42,
                    message: None,
                }],
                None,
                0,
            ),
            Step::Shot("k1-getting-ready"),
            Step::Karaoke(ready.clone(), Some(chart.clone()), 0),
            at(before_first),
            Step::Shot("k2-count-in"),
            at(mid_first),
            Step::Shot("k3-singing"),
            Step::Singer("Josh", 0.4, false),
            Step::Shot("k3b-singer"),
            at(second.start_seconds + 0.3),
            Step::Shot("k4-next-line"),
            Step::Key("\n"),
            Step::Shot("k5-controls"),
            Step::Hold,
            Step::Shot("k6-song-menu"),
            Step::Key("\u{1b}"),
            Step::Karaoke(
                vec![KaraokeTrack {
                    video_id: video_id.clone(),
                    state: TrackState::Failed,
                    progress: 0.0,
                    message: Some("The song took too long to download".into()),
                }],
                None,
                0,
            ),
            Step::Shot("k7-failed"),
            Step::Karaoke(ready.clone(), Some(chart.clone()), 0),
            at(second.end_seconds + 0.35),
            Step::Singer("Josh", 0.2, false),
            Step::Shot("k8-rating"),
            Step::Singer("Josh", 0.2, true),
            Step::Shot("k9-results"),
        ],
    );
}
