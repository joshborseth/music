//! Renders a song's visuals ahead, as raw frames for a video, or PNGs at
//! chosen times for reviews. See `src/visuals/offline/mod.rs`.

fn main() {
    std::process::exit(music_tv::run_film(std::env::args().skip(1).collect()));
}
