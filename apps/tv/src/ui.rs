//! The UI thread's half of the app: turns remote keys into [`Nav`] moves,
//! runs the effects they ask for, and draws the result into the Slint
//! window.
//!
//! Everything here lives on the UI thread in a thread-local, so Slint
//! callbacks, timers, and results from the async runtime (delivered with
//! `invoke_from_event_loop`) all reach it through [`with`]. Drawing diffs
//! into long-lived models, so moving the selection only touches the rows
//! that changed.

use std::cell::RefCell;
use std::collections::{HashMap, HashSet, VecDeque};
use std::future::Future;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use slint::platform::Key as SlintKey;
use slint::{
    Color, ComponentHandle, Image, Model, ModelRc, SharedString, Timer, TimerMode, VecModel,
};
use tokio::sync::mpsc::UnboundedSender;

use crate::catalog::{
    self, AddToPlaylistRequest, Analysis, Card, CardKind, CollectionKind, LIKED_PLAYLIST_ID,
    LikeRequest, SaveKind, SaveRequest,
};
use crate::controller::{KaraokePlan, UiAction};
use crate::images::Shape;
use crate::karaoke::{self, Karaoke, Lanes, TrackState};
use crate::local_time::LocalTime;
use crate::lyrics::{self, RowKind};
use crate::mic::{self, MicMessage};
use crate::nav::{
    self, CONTROLS, CollectionButton, Control, Effect, Focus, IDLE_BUTTONS, IdleButton,
    KEY_COLUMNS, KEYBOARD, Key, Listening, Load, Nav, Panel, PlayMode, RowRef, ShelfTip, Tab,
    WIDE_KEYS,
};
use crate::protocol::{Placement, RepeatMode};
use crate::scoring::{Scorer, Summary};
use crate::update::{self, UpdateStatus};
use crate::view::{PlayClock, View, clock, playing_from_line};
use crate::visuals::{Cover, Depth, MontageAtlas, Screenshot, Stage, Visuals};
use crate::voice::VoiceEvent;
use crate::{
    App, ButtonData, CardData, HintData, KaraokeNoteData, KaraokeWordData, KeyData, LyricRowData,
    MenuItemData, RowData, ShelfData, UpNextData,
};

/// Image sizes, in pixels, for each place artwork appears.
const CARD_PIXELS: u32 = 360;
const ROW_PIXELS: u32 = 160;
const COVER_PIXELS: u32 = 540;
const HERO_PIXELS: u32 = 720;
const IMAGE_CACHE: usize = 260;
/// A failed image is asked for again only after this long.
const IMAGE_RETRY: Duration = Duration::from_secs(30);

/// OK held this long opens the options menu.
const HOLD: Duration = Duration::from_millis(450);
const SEARCH_DELAY: Duration = Duration::from_millis(380);
/// The resting screens shift a little this often, so nothing burns in.
const DRIFT_EVERY: Duration = Duration::from_secs(40);
/// No key for this long with a song up returns to the now-playing screen.
const REST_AFTER: Duration = Duration::from_secs(60);
/// While the visuals show, the server is asked this often whether it wants
/// a picture of the screen (to check the visuals on a TV nobody can see).
const CAPTURE_POLL: Duration = Duration::from_secs(4);
/// A failed analysis is asked for again after this long, times the tries.
const ANALYSIS_RETRY: Duration = Duration::from_secs(8);
const ANALYSIS_TRIES: u32 = 6;
/// A cover's depth not ready yet is asked for again after this long, times
/// the tries, this many times.
const DEPTH_RETRY: Duration = Duration::from_secs(5);
const DEPTH_TRIES: u32 = 6;
/// A montage is asked for again this much later each time (the server may
/// still be making it), and at most this many times.
const MONTAGE_RETRY: Duration = Duration::from_secs(10);
const MONTAGE_TRIES: u32 = 6;
const TICK: Duration = Duration::from_millis(100);
const UP_NEXT: usize = 1;

thread_local! {
    static UI: RefCell<Option<Ui>> = const { RefCell::new(None) };
}

/// Run `f` with the UI state, if the window is up and nothing else has it.
pub fn with<R>(f: impl FnOnce(&mut Ui) -> R) -> Option<R> {
    UI.with(|cell| {
        let mut borrowed = cell.try_borrow_mut().ok()?;
        borrowed.as_mut().map(f)
    })
}

/// Hand a result from the async runtime to the UI thread.
fn deliver(done: impl FnOnce(&mut Ui) + Send + 'static) {
    let _ = slint::invoke_from_event_loop(move || {
        with(|ui| {
            done(ui);
            ui.render();
        });
    });
}

/// An image as one place shows it: its URL, size in pixels, and shape.
type ImageKey = (String, u32, Shape);

/// Artists are round; every other cover has rounded corners.
fn shape_of(kind: CardKind) -> Shape {
    if kind == CardKind::Artist {
        Shape::Round
    } else {
        Shape::Rounded
    }
}

struct Hero {
    url: String,
    image: Image,
    backdrop: Option<Image>,
    tint: Color,
    cover: Option<Arc<Cover>>,
}

struct Models {
    controls: Rc<VecModel<ButtonData>>,
    up_next: Rc<VecModel<UpNextData>>,
    queue_rows: Rc<VecModel<RowData>>,
    idle_buttons: Rc<VecModel<ButtonData>>,
    shelves: Rc<VecModel<ShelfData>>,
    shelf_cards: Vec<Rc<VecModel<CardData>>>,
    /// Each shelf's title and tip: the shelf models are rebuilt when these change.
    shelf_titles: Vec<(String, Option<ShelfTip>)>,
    offsets: Rc<VecModel<i32>>,
    keys: Rc<VecModel<KeyData>>,
    recent_searches: Rc<VecModel<RowData>>,
    col_buttons: Rc<VecModel<ButtonData>>,
    col_rows: Rc<VecModel<RowData>>,
    menu_items: Rc<VecModel<MenuItemData>>,
    hints: Rc<VecModel<HintData>>,
    lyric_rows: Rc<VecModel<LyricRowData>>,
    lyric_lines: Rc<VecModel<SharedString>>,
    karaoke_notes: Rc<VecModel<KaraokeNoteData>>,
    karaoke_words: Rc<VecModel<KaraokeWordData>>,
}

impl Models {
    fn new() -> Self {
        Self {
            controls: Rc::default(),
            up_next: Rc::default(),
            queue_rows: Rc::default(),
            idle_buttons: Rc::default(),
            shelves: Rc::default(),
            shelf_cards: Vec::new(),
            shelf_titles: Vec::new(),
            offsets: Rc::default(),
            keys: Rc::default(),
            recent_searches: Rc::default(),
            col_buttons: Rc::default(),
            col_rows: Rc::default(),
            menu_items: Rc::default(),
            hints: Rc::default(),
            lyric_rows: Rc::default(),
            lyric_lines: Rc::default(),
            karaoke_notes: Rc::default(),
            karaoke_words: Rc::default(),
        }
    }

    fn attach(&self, app: &App) {
        app.set_controls(ModelRc::from(self.controls.clone()));
        app.set_up_next(ModelRc::from(self.up_next.clone()));
        app.set_queue_rows(ModelRc::from(self.queue_rows.clone()));
        app.set_idle_buttons(ModelRc::from(self.idle_buttons.clone()));
        app.set_shelves(ModelRc::from(self.shelves.clone()));
        app.set_shelf_offsets(ModelRc::from(self.offsets.clone()));
        app.set_keys(ModelRc::from(self.keys.clone()));
        app.set_recent_searches(ModelRc::from(self.recent_searches.clone()));
        app.set_col_buttons(ModelRc::from(self.col_buttons.clone()));
        app.set_col_rows(ModelRc::from(self.col_rows.clone()));
        app.set_menu_items(ModelRc::from(self.menu_items.clone()));
        app.set_hints(ModelRc::from(self.hints.clone()));
        app.set_lyric_rows(ModelRc::from(self.lyric_rows.clone()));
        app.set_lyric_lines(ModelRc::from(self.lyric_lines.clone()));
        app.set_karaoke_notes(ModelRc::from(self.karaoke_notes.clone()));
        app.set_karaoke_words(ModelRc::from(self.karaoke_words.clone()));
    }

    /// Show these shelves, rebuilding only when the set of shelves changes.
    fn sync_shelves(&mut self, shelves: Vec<(String, Option<ShelfTip>, Vec<CardData>)>) {
        let titles: Vec<(String, Option<ShelfTip>)> = shelves
            .iter()
            .map(|(title, tip, _)| (title.clone(), tip.clone()))
            .collect();
        let same = titles == self.shelf_titles
            && shelves
                .iter()
                .zip(&self.shelf_cards)
                .all(|((_, _, cards), model)| cards.len() == model.row_count());
        if same {
            for ((_, _, cards), model) in shelves.into_iter().zip(&self.shelf_cards) {
                sync(model, cards);
            }
            return;
        }
        self.shelf_cards = shelves
            .iter()
            .map(|(_, _, cards)| Rc::new(VecModel::from(cards.clone())))
            .collect();
        self.shelf_titles = titles;
        let rows: Vec<ShelfData> = shelves
            .iter()
            .zip(&self.shelf_cards)
            .map(|((title, tip, _), cards)| ShelfData {
                title: title.into(),
                cards: ModelRc::from(cards.clone()),
                tip_title: tip.as_ref().map(|tip| tip.title).unwrap_or_default().into(),
                tip: tip.as_ref().map(|tip| tip.body).unwrap_or_default().into(),
            })
            .collect();
        self.shelves.set_vec(rows);
    }
}

/// Make `model` hold `rows`, touching only the rows that differ.
fn sync<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    if model.row_count() != rows.len() {
        model.set_vec(rows);
        return;
    }
    for (index, row) in rows.into_iter().enumerate() {
        if model.row_data(index).as_ref() != Some(&row) {
            model.set_row_data(index, row);
        }
    }
}

/// What the screen's updater hooks do, and where the TV keeps what it
/// remembers; filled in by `lib.rs`.
pub struct Hooks {
    /// The file that keeps the recent searches. Without one they last only
    /// until the app closes.
    pub recent_searches: Option<PathBuf>,
    pub open_update_settings: Box<dyn Fn()>,
    /// Look for an update now, from the settings menu.
    pub check_for_updates: Box<dyn Fn()>,
    /// Install the update that is ready, from the settings menu.
    pub install_update: Box<dyn Fn()>,
    /// Voice search: start listening, stop and search for what was said,
    /// or stop without searching. What happens comes back to
    /// [`Ui::on_voice`].
    pub start_voice: Box<dyn Fn()>,
    pub finish_voice: Box<dyn Fn()>,
    pub cancel_voice: Box<dyn Fn()>,
}

/// The depth of one cover, for the Diorama scene: asked for, arrived, or
/// not to be had.
struct CoverDepth {
    url: String,
    depth: Option<Arc<Depth>>,
    tries: u32,
    next_try: Instant,
    pending: bool,
    /// The server can't give it: no model, or a cover it can't read.
    never: bool,
}

/// The analysis of one song: asked for, arrived, or failed for now.
struct SongAnalysis {
    video_id: String,
    analysis: Option<Arc<Analysis>>,
    tries: u32,
    next_try: Instant,
    pending: bool,
}

/// The montage of one song (its own pictures, for the visuals): asked for,
/// arrived, or not there for now.
struct SongMontage {
    video_id: String,
    atlas: Option<Arc<MontageAtlas>>,
    tries: u32,
    next_try: Instant,
    pending: bool,
}

pub struct Ui {
    app: slint::Weak<App>,
    nav: Nav,
    runtime: tokio::runtime::Handle,
    catalog: catalog::Client,
    http: reqwest::Client,
    server: String,
    actions: UnboundedSender<UiAction>,
    hooks: Hooks,
    update_status: String,
    /// The updater's latest status, for the settings menu.
    update: Option<UpdateStatus>,
    /// Someone picked "Check for updates" and has not heard back yet.
    update_asked: bool,
    asked_update_permission: bool,
    models: Models,
    images: HashMap<ImageKey, Image>,
    image_order: VecDeque<ImageKey>,
    image_pending: HashSet<ImageKey>,
    image_failed: HashMap<ImageKey, Instant>,
    hero: Option<Hero>,
    hero_pending: Option<String>,
    hero_failed: Option<(String, Instant)>,
    tick_timer: Timer,
    /// The now-playing screen's visuals, drawn on the GPU.
    visuals: Visuals,
    /// The server's analysis of the song playing now, for the visuals.
    analysis: Option<SongAnalysis>,
    /// The depth of the cover playing now, for the visuals.
    depth: Option<CoverDepth>,
    /// The montage of the song playing now, for the visuals.
    montage: Option<SongMontage>,
    capture_timer: Timer,
    ok_down: Option<Instant>,
    ok_held: bool,
    /// The app let Android have the last Back press, so it lets the release go too.
    back_released_to_android: bool,
    last_input: Instant,
    drifted: Instant,
    pending_search: Option<(String, Instant)>,
    shown_clock: String,
    shown_notice: String,
    shown_scan_code: bool,
    /// Where playback is, to the millisecond, for timed lyrics.
    clock: PlayClock,
    shown_lyric_rows: Vec<lyrics::Row>,
    /// Karaoke mode: the songs' tracks and the chart of the one playing.
    karaoke: Karaoke,
    /// The karaoke plan the controller was last given.
    sent_plan: KaraokePlan,
    /// The line the karaoke stage shows now.
    shown_karaoke_line: Option<(String, usize)>,
    /// The socket that hears the singer's mic, while Karaoke mode is on.
    mic_task: Option<tokio::task::JoinHandle<()>>,
    /// Who holds the mic.
    singer: Option<String>,
    /// How the singer is doing on the song playing now.
    scorer: Option<Scorer>,
    /// The song seconds the stage last showed, to see a jump back.
    stage_seconds: f64,
    /// The last song's results, while they show.
    results: Option<Results>,
}

/// A song's results, shown for a while after it ends.
struct Results {
    singer: String,
    title: String,
    summary: Summary,
    /// "New best!" or the best so far, once the server answers.
    best: String,
    until: Instant,
}

/// How long a song's results stay up.
const RESULTS_FOR: Duration = Duration::from_secs(12);

impl Ui {
    /// Create the UI state for `app` and start its timers.
    pub fn install(
        app: &App,
        server: String,
        runtime: tokio::runtime::Handle,
        actions: UnboundedSender<UiAction>,
        clock: PlayClock,
        hooks: Hooks,
    ) {
        let models = Models::new();
        models.attach(app);
        let now = Instant::now();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(20))
            .build()
            .unwrap_or_default();
        let visuals = Visuals::install(app, clock.clone(), {
            let (http, server, runtime) = (http.clone(), server.clone(), runtime.clone());
            move |level: log::Level, line: String| {
                let request = http.post(crate::server_log::url(&server, level)).body(line);
                runtime.spawn(async move {
                    let _ = request.send().await;
                });
            }
        });
        let mut ui = Ui {
            app: app.as_weak(),
            nav: Nav::new(),
            runtime,
            catalog: catalog::Client::new(server.clone()),
            http,
            server,
            actions,
            hooks,
            update_status: String::new(),
            update: None,
            update_asked: false,
            asked_update_permission: false,
            models,
            images: HashMap::new(),
            image_order: VecDeque::new(),
            image_pending: HashSet::new(),
            image_failed: HashMap::new(),
            hero: None,
            hero_pending: None,
            hero_failed: None,
            tick_timer: Timer::default(),
            visuals,
            analysis: None,
            depth: None,
            montage: None,
            capture_timer: Timer::default(),
            ok_down: None,
            ok_held: false,
            back_released_to_android: false,
            last_input: now,
            drifted: now,
            pending_search: None,
            shown_clock: String::new(),
            shown_notice: String::new(),
            shown_scan_code: false,
            clock,
            shown_lyric_rows: Vec::new(),
            karaoke: Karaoke::default(),
            sent_plan: KaraokePlan::default(),
            shown_karaoke_line: None,
            mic_task: None,
            singer: None,
            scorer: None,
            stage_seconds: 0.0,
            results: None,
        };
        ui.tick_timer.start(TimerMode::Repeated, TICK, || {
            with(Ui::tick);
        });
        ui.capture_timer
            .start(TimerMode::Repeated, CAPTURE_POLL, || {
                with(Ui::poll_capture);
            });
        if let Some(path) = &ui.hooks.recent_searches {
            let recent = std::fs::read_to_string(path).unwrap_or_default();
            ui.nav
                .set_recent_searches(recent.lines().map(str::to_owned).collect());
        }
        let effects = ui.nav.start();
        UI.with(|cell| *cell.borrow_mut() = Some(ui));
        with(|ui| {
            ui.run(effects);
            ui.render();
        });
    }

    // INPUT

    /// A key from the window. Returns whether the app used it.
    pub fn key(&mut self, text: &str, pressed: bool, repeat: bool) -> bool {
        let now = Instant::now();
        let Some(key) = map_key(text) else {
            return false;
        };
        if pressed {
            self.last_input = now;
        }
        if key == Key::Ok {
            match (pressed, repeat) {
                (true, false) => {
                    self.ok_down = Some(now);
                    self.ok_held = false;
                }
                (true, true) => {
                    if self
                        .ok_down
                        .is_some_and(|at| !self.ok_held && now.duration_since(at) >= HOLD)
                    {
                        self.ok_held = true;
                        self.dispatch(Key::Hold, now);
                    }
                }
                (false, _) => {
                    if self.ok_down.take().is_some() && !self.ok_held {
                        self.dispatch(Key::Ok, now);
                    }
                }
            }
            return true;
        }
        if key == Key::Back {
            // Holding Back must not count as pressing it again and again.
            if pressed && !repeat {
                self.back_released_to_android = !self.dispatch(Key::Back, now);
                return !self.back_released_to_android;
            }
            return !self.back_released_to_android;
        }
        match (pressed, repeat) {
            (true, false) => self.dispatch(key, now),
            (true, true) => {
                let (used, effects) = self.nav.key_held(key, now);
                self.run(effects);
                self.render();
                used
            }
            (false, _) => true,
        }
    }

    fn dispatch(&mut self, key: Key, now: Instant) -> bool {
        let (used, effects) = self.nav.key(key, now);
        self.run(effects);
        self.render();
        used
    }

    // SESSION AND UPDATES

    pub fn on_session(&mut self, view: View) {
        let effects = self.nav.on_session(view);
        self.run(effects);
        self.render();
    }

    /// How voice search is going.
    pub fn on_voice(&mut self, event: VoiceEvent) {
        let effects = self.nav.on_voice(event, Instant::now());
        self.run(effects);
        self.render();
    }

    /// Karaoke mode as if the server had answered this, for screenshots:
    /// the mode on, these tracks, and this chart, and no asking the server.
    #[cfg(feature = "screenshots")]
    pub fn show_karaoke(
        &mut self,
        tracks: Vec<karaoke::KaraokeTrack>,
        chart: Option<karaoke::Chart>,
        guide: usize,
    ) {
        self.karaoke.enabled = true;
        self.nav.karaoke = true;
        self.karaoke.guide = guide;
        self.nav.guide = guide;
        self.karaoke.on_tracks(tracks);
        self.karaoke.polling = true;
        self.karaoke.chart = chart.map(|chart| (chart.video_id.clone(), Some(chart)));
        self.render();
    }

    /// A singer who has sung the song so far, `off` semitones from every
    /// note, for screenshots; with `finish`, the song's results too.
    #[cfg(feature = "screenshots")]
    pub fn show_singer(&mut self, name: &str, off: f64, finish: bool) {
        self.singer = Some(name.to_owned());
        self.draw_karaoke();
        let Some((_, seconds)) = self.clock.seconds() else {
            return;
        };
        let Some(entry) = self.nav.session.current_entry() else {
            return;
        };
        let Some(chart) = self.karaoke.chart_for(&entry.track.video_id).cloned() else {
            return;
        };
        let Some(scorer) = self.scorer.as_mut() else {
            return;
        };
        let mut at = 0.0;
        while at < seconds + 0.05 {
            let midi = chart
                .notes
                .iter()
                .find(|note| note.start_seconds <= at && at < note.end_seconds)
                .map(|note| note.midi + off + 0.3 * (at * 7.0).sin());
            scorer.hear(at + 0.2, &[(0.0, midi)]);
            at += 0.03;
        }
        if finish {
            let finished = scorer.clone();
            self.show_results(&finished, false);
            if let Some(results) = &mut self.results {
                results.best = "New best!".to_owned();
            }
        }
        self.render();
    }

    /// Show Home with these shelves, for screenshots of layouts the server
    /// isn't sending today.
    #[cfg(feature = "screenshots")]
    pub fn show_home(&mut self, shelves: Vec<catalog::Shelf>) {
        self.nav.on_home(Ok(shelves));
        self.render();
    }

    /// Show the updater's state in the top bar; ask for permission once.
    /// Answer a check someone asked for.
    pub fn on_update_status(&mut self, status: &UpdateStatus) {
        self.update = Some(status.clone());
        self.update_status = match status {
            UpdateStatus::UpToDate | UpdateStatus::NeedsPermission => String::new(),
            UpdateStatus::Checking => "Checking for updates…".to_owned(),
            UpdateStatus::Downloading { percent } => format!("Downloading an update · {percent}%"),
            UpdateStatus::Ready => "Update ready: install it from Settings".to_owned(),
            UpdateStatus::Installing => "Installing an update…".to_owned(),
            UpdateStatus::Failed(_) => "Update failed".to_owned(),
        };
        let answer_asked = self.update_asked && *status != UpdateStatus::Checking;
        if answer_asked {
            self.update_asked = false;
            let now = Instant::now();
            match status {
                UpdateStatus::UpToDate => self.nav.say("Joshify is up to date", now),
                UpdateStatus::Downloading { .. } => self.nav.say("Downloading an update", now),
                UpdateStatus::Failed(_) => self.nav.say("Couldn't check for updates", now),
                _ => {}
            }
        }
        if *status == UpdateStatus::NeedsPermission
            && (answer_asked || !self.asked_update_permission)
        {
            self.asked_update_permission = true;
            self.nav.ask_update_permission();
        }
        self.render();
    }

    /// The settings menu's text: this build, and how updates stand.
    fn about(&self) -> String {
        let version = format!("Version {}.", update::describe_build(update::BUILD));
        if update::BUILD == update::DEV_BUILD {
            return format!("{version} A development build never updates itself.");
        }
        let updates = match &self.update {
            None | Some(UpdateStatus::Checking) => "Checking for updates…".to_owned(),
            Some(UpdateStatus::UpToDate) => "Up to date.".to_owned(),
            Some(UpdateStatus::Downloading { percent }) => {
                format!("Downloading an update ({percent}%).")
            }
            Some(UpdateStatus::Ready) => {
                "An update is ready. Installing it restarts Joshify.".to_owned()
            }
            Some(UpdateStatus::Installing) => "Installing an update…".to_owned(),
            Some(UpdateStatus::NeedsPermission) => {
                "Updates need “Install unknown apps” turned on for Joshify.".to_owned()
            }
            Some(UpdateStatus::Failed(message)) => format!("The last update failed: {message}"),
        };
        format!("{version} {updates}")
    }

    /// "Check for updates": ask the updater, unless an update is already on
    /// its way, and say what happens.
    fn check_for_updates(&mut self) {
        let now = Instant::now();
        if update::BUILD == update::DEV_BUILD {
            self.nav
                .say("A development build never updates itself", now);
            return;
        }
        match self.update {
            Some(UpdateStatus::Downloading { .. }) => {
                self.nav.say("An update is downloading", now);
            }
            Some(UpdateStatus::Ready) => self.nav.say("An update is ready to install", now),
            Some(UpdateStatus::Installing) => self.nav.say("An update is installing", now),
            _ => {
                self.update_asked = true;
                (self.hooks.check_for_updates)();
                self.nav.say("Checking for updates…", now);
            }
        }
    }

    // EFFECTS

    fn spawn<T: Send + 'static>(
        &self,
        future: impl Future<Output = T> + Send + 'static,
        done: impl FnOnce(&mut Ui, T) + Send + 'static,
    ) {
        self.runtime.spawn(async move {
            let value = future.await;
            deliver(move |ui| done(ui, value));
        });
    }

    fn run(&mut self, effects: Vec<Effect>) {
        for effect in effects {
            match effect {
                Effect::Session(action) => {
                    let _ = self.actions.send(action);
                }
                Effect::LoadHome => {
                    let catalog = self.catalog.clone();
                    self.spawn(async move { catalog.home().await }, |ui, result| {
                        ui.nav.on_home(result);
                    });
                }
                Effect::LoadLibrary => {
                    let catalog = self.catalog.clone();
                    self.spawn(async move { catalog.library().await }, |ui, result| {
                        ui.nav.on_library(result);
                    });
                }
                Effect::Search(query) => self.pending_search = Some((query, Instant::now())),
                Effect::LoadCollection { tab, kind, id } => {
                    let catalog = self.catalog.clone();
                    let wanted = id.clone();
                    self.spawn(
                        async move { catalog.collection(kind, &wanted).await },
                        move |ui, result| ui.nav.on_collection(tab, kind, &id, result),
                    );
                }
                Effect::PlayCollection { kind, id, mode } => {
                    let catalog = self.catalog.clone();
                    let wanted = id.clone();
                    self.spawn(
                        async move { catalog.collection(kind, &wanted).await },
                        move |ui, result| match result {
                            Ok(collection) if !collection.tracks.is_empty() => {
                                let from = Some(nav::playing_from(kind, &id, &collection.title));
                                let tracks = collection.tracks;
                                let _ = ui.actions.send(match mode {
                                    PlayMode::Play => UiAction::PlayTracks {
                                        tracks,
                                        start: 0,
                                        from,
                                        shuffle: Some(false),
                                    },
                                    PlayMode::Shuffle => UiAction::PlayTracks {
                                        start: nav::random_index(tracks.len(), Instant::now()),
                                        tracks,
                                        from,
                                        shuffle: Some(true),
                                    },
                                    PlayMode::Next => UiAction::Enqueue {
                                        tracks,
                                        placement: Placement::Next,
                                    },
                                    PlayMode::Last => UiAction::Enqueue {
                                        tracks,
                                        placement: Placement::Last,
                                    },
                                });
                            }
                            Ok(_) => ui
                                .nav
                                .on_failure("There's nothing to play there", Instant::now()),
                            Err(message) => ui.nav.on_failure(&message, Instant::now()),
                        },
                    );
                }
                Effect::LoadLyrics(video_id) => {
                    let catalog = self.catalog.clone();
                    let wanted = video_id.clone();
                    self.spawn(
                        async move { catalog.lyrics(&wanted).await },
                        move |ui, result| ui.nav.on_lyrics(&video_id, result),
                    );
                }
                Effect::LoadLiked(video_id) => {
                    let catalog = self.catalog.clone();
                    let wanted = video_id.clone();
                    self.spawn(
                        async move { catalog.liked(&wanted).await },
                        move |ui, result| {
                            if let Ok(liked) = result {
                                ui.nav.on_liked(&video_id, liked);
                            }
                        },
                    );
                }
                Effect::SetLiked { track, liked } => {
                    let catalog = self.catalog.clone();
                    let request = LikeRequest { track, liked };
                    self.spawn(
                        async move { catalog.set_liked(&request).await },
                        |ui, result| {
                            if let Err(message) = result {
                                ui.nav.on_failure(&message, Instant::now());
                            }
                        },
                    );
                }
                Effect::LoadSongLinks(video_id) => {
                    let catalog = self.catalog.clone();
                    let wanted = video_id.clone();
                    self.spawn(
                        async move { catalog.song_links(&wanted).await },
                        move |ui, result| ui.nav.on_song_links(&video_id, result),
                    );
                }
                Effect::LoadPlaylists(track) => {
                    let catalog = self.catalog.clone();
                    self.spawn(async move { catalog.library().await }, move |ui, result| {
                        ui.nav.show_playlists(track, result, Instant::now());
                    });
                }
                Effect::AddToPlaylist { playlist_id, track } => {
                    let catalog = self.catalog.clone();
                    let request = AddToPlaylistRequest { playlist_id, track };
                    self.spawn(
                        async move { catalog.add_to_playlist(&request).await },
                        |ui, result| match result {
                            Ok(added) => {
                                ui.nav.on_added_to_playlist(
                                    &added.title,
                                    added.added,
                                    Instant::now(),
                                );
                            }
                            Err(message) => ui.nav.on_failure(&message, Instant::now()),
                        },
                    );
                }
                Effect::LoadSaved { kind, id } => {
                    let catalog = self.catalog.clone();
                    let wanted = id.clone();
                    self.spawn(
                        async move { catalog.saved(kind, &wanted).await },
                        move |ui, result| {
                            if let Ok(saved) = result {
                                ui.nav.on_saved(kind, &id, saved);
                            }
                        },
                    );
                }
                Effect::SetSaved { kind, id, saved } => {
                    let catalog = self.catalog.clone();
                    let request = SaveRequest {
                        kind,
                        id: id.clone(),
                        saved,
                    };
                    self.spawn(
                        async move { catalog.set_saved(&request).await },
                        move |ui, result| match result {
                            Ok(now_saved) => ui.nav.on_saved(kind, &id, now_saved),
                            Err(message) => {
                                ui.nav.on_saved(kind, &id, !saved);
                                ui.nav.on_failure(&message, Instant::now());
                            }
                        },
                    );
                }
                Effect::SaveSearches(recent) => {
                    if let Some(path) = self.hooks.recent_searches.clone() {
                        self.runtime.spawn_blocking(move || {
                            if let Err(error) = std::fs::write(&path, recent.join("\n")) {
                                log::warn!("couldn't keep the recent searches: {error}");
                            }
                        });
                    }
                }
                Effect::OpenUpdateSettings => (self.hooks.open_update_settings)(),
                Effect::OpenSettings => {
                    let about = self.about();
                    let ready = self.update == Some(UpdateStatus::Ready);
                    self.nav.show_settings(about, ready);
                }
                Effect::CheckForUpdates => self.check_for_updates(),
                Effect::InstallUpdate => {
                    (self.hooks.install_update)();
                    self.nav.say("Installing the update…", Instant::now());
                }
                Effect::StartVoice => (self.hooks.start_voice)(),
                Effect::FinishVoice => (self.hooks.finish_voice)(),
                Effect::CancelVoice => (self.hooks.cancel_voice)(),
                Effect::SetKaraoke(enabled) => {
                    self.karaoke.enabled = enabled;
                    self.karaoke.poll_soon();
                    self.send_karaoke_plan();
                    self.listen_to_mic(enabled);
                }
                Effect::SetGuide(level) => {
                    self.karaoke.guide = level;
                    self.send_karaoke_plan();
                }
            }
        }
    }

    // TIMERS

    fn tick(&mut self) {
        let now = Instant::now();
        let mut changed = false;
        if let Some((query, at)) = &self.pending_search
            && now.duration_since(*at) >= SEARCH_DELAY
        {
            let query = query.clone();
            self.pending_search = None;
            let catalog = self.catalog.clone();
            let wanted = query.clone();
            self.spawn(
                async move { catalog.search(&wanted).await },
                move |ui, result| ui.nav.on_search(&query, result),
            );
        }
        if now.duration_since(self.last_input) >= REST_AFTER && self.nav.tab != Tab::NowPlaying {
            self.nav.rest();
            changed |= self.nav.tab == Tab::NowPlaying;
        }
        changed |= self.nav.settle(now);
        let seek = self.nav.settle_seek(now);
        if !seek.is_empty() {
            self.run(seek);
            changed = true;
        }
        if now.duration_since(self.drifted) >= DRIFT_EVERY {
            self.drifted = now;
            let (x, y) = drift();
            if let Some(app) = self.app.upgrade() {
                app.set_drift_x(x);
                app.set_drift_y(y);
            }
        }
        let clock = LocalTime::now(self.nav.session.utc_offset_minutes).clock();
        let notice = self.notice_text(now);
        if clock != self.shown_clock
            || notice != self.shown_notice
            || self.nav.scan_code_shown(now) != self.shown_scan_code
        {
            changed = true;
        }
        if changed {
            self.render();
        }
        self.draw_lyric_rows();
        self.karaoke_tick(now);
        self.update_visuals();
    }

    /// Whether the screen shows the song playing now.
    fn on_stage(&self) -> bool {
        self.nav.tab == Tab::NowPlaying && !self.nav.session.is_idle()
    }

    // LYRICS

    /// The timed lyrics' rows right now, while the now-playing screen shows them.
    fn timed_lyric_rows(&self) -> Option<Vec<lyrics::Row>> {
        if !self.on_stage() || !self.nav.show_lyrics {
            return None;
        }
        let entry = self.nav.session.current_entry()?;
        let (video_id, load) = self.nav.lyrics.as_ref()?;
        let Load::Loaded(Some(song)) = load else {
            return None;
        };
        if *video_id != entry.track.video_id || song.lines.is_empty() {
            return None;
        }
        let seconds = match self.clock.seconds() {
            Some((entry_id, seconds)) if entry_id == entry.entry_id => seconds,
            _ => self.nav.session.position_seconds,
        };
        Some(lyrics::rows(&song.lines, seconds))
    }

    /// Redraw the timed lyrics only when a row changed.
    fn draw_lyric_rows(&mut self) {
        let rows = self.timed_lyric_rows().unwrap_or_default();
        if rows == self.shown_lyric_rows {
            return;
        }
        sync(
            &self.models.lyric_rows,
            rows.iter()
                .map(|row| LyricRowData {
                    text: row.text.as_str().into(),
                    kind: match row.kind {
                        RowKind::Past => 0,
                        RowKind::Active => 1,
                        RowKind::Next => 2,
                        RowKind::Rest => 3,
                        RowKind::Break => 4,
                    },
                    lit: row.lit as i32,
                })
                .collect(),
        );
        self.shown_lyric_rows = rows;
    }

    // KARAOKE

    /// Ask the server how the songs coming up stand, fetch the chart of the
    /// one playing once its track is made, and keep the stage in step.
    fn karaoke_tick(&mut self, now: Instant) {
        if self.karaoke.due(now) && self.nav.session.connected {
            let wanted = Karaoke::wanted(&self.nav.session);
            if !wanted.is_empty() {
                self.karaoke.polled(now);
                let catalog = self.catalog.clone();
                self.spawn(
                    async move { catalog.karaoke_prepare(wanted).await },
                    |ui, result| ui.on_karaoke_tracks(result),
                );
            }
        }
        if let Some(entry) = self.nav.session.current_entry()
            && self.karaoke.enabled
            && self.karaoke.needs_chart(&entry.track.video_id)
        {
            let video_id = entry.track.video_id.clone();
            self.karaoke.chart = Some((video_id.clone(), None));
            let catalog = self.catalog.clone();
            let wanted = video_id.clone();
            self.spawn(
                async move { catalog.karaoke_chart(&wanted).await },
                move |ui, result| match result {
                    Ok(chart) => ui.karaoke.chart = Some((video_id, Some(chart))),
                    Err(message) => {
                        log::warn!("no karaoke chart for {video_id}: {message}");
                        // Asked again on a later tick.
                        ui.karaoke.chart = None;
                    }
                },
            );
        }
        self.draw_karaoke();
    }

    fn on_karaoke_tracks(&mut self, result: Result<karaoke::KaraokeTracks, String>) {
        match result {
            Ok(answer) => {
                if let Some(reason) = self.karaoke.on_tracks(answer.tracks) {
                    log::warn!("no karaoke on this server: {reason}");
                    self.karaoke.enabled = false;
                    self.nav.karaoke = false;
                    self.nav.say(
                        "Karaoke isn't set up on the music server yet",
                        Instant::now(),
                    );
                }
            }
            Err(message) => {
                log::warn!("asking for karaoke tracks failed: {message}");
                self.karaoke.on_tracks(Vec::new());
            }
        }
        self.send_karaoke_plan();
    }

    /// Tell the controller what Karaoke mode plays, when that changed.
    fn send_karaoke_plan(&mut self) {
        let plan = self.karaoke.plan();
        if plan != self.sent_plan {
            let _ = self.actions.send(UiAction::Karaoke(plan.clone()));
            self.sent_plan = plan;
        }
    }

    /// Open or close the socket that hears the singer's mic.
    fn listen_to_mic(&mut self, on: bool) {
        if let Some(task) = self.mic_task.take() {
            task.abort();
        }
        self.singer = None;
        if !on {
            return;
        }
        let url = format!(
            "{}{}",
            self.server.replacen("http://", "ws://", 1),
            "/tv/karaoke/listen"
        );
        self.mic_task = Some(mic::listen(&self.runtime, url, |message| {
            // Not through `deliver`: pitch comes ten times a second, and
            // only the stage needs drawing again, which the tick does.
            let _ = slint::invoke_from_event_loop(move || {
                with(|ui| ui.on_mic(message));
            });
        }));
    }

    fn on_mic(&mut self, message: Option<(MicMessage, Instant)>) {
        match message {
            None => self.singer = None,
            Some((MicMessage::Singer { name }, _)) => {
                if let Some(name) = &name
                    && self.singer.as_ref() != Some(name)
                {
                    self.nav.say(&format!("{name} has the mic"), Instant::now());
                    self.render();
                }
                self.singer = name;
            }
            Some((MicMessage::Pitch { samples }, arrived)) => {
                let Some(entry) = self.nav.session.current_entry() else {
                    return;
                };
                let Some((entry_id, seconds)) = self.clock.seconds() else {
                    return;
                };
                if entry_id != entry.entry_id || !self.nav.session.playing {
                    return;
                }
                let Some(scorer) = self
                    .scorer
                    .as_mut()
                    .filter(|scorer| scorer.entry_id == entry_id)
                else {
                    return;
                };
                let readings: Vec<(f64, Option<f64>)> =
                    samples.iter().map(|sample| (sample.0, sample.1)).collect();
                scorer.hear(seconds - arrived.elapsed().as_secs_f64(), &readings);
            }
        }
    }

    /// Keep the scorer on the song playing now; a song the singer sang
    /// that just ended gets its results.
    fn follow_scorer(&mut self, entry_id: &str, chart: Option<&karaoke::Chart>, seconds: f64) {
        let jumped_back = seconds < self.stage_seconds - 3.0;
        self.stage_seconds = seconds;
        let same = self
            .scorer
            .as_ref()
            .is_some_and(|scorer| scorer.entry_id == entry_id);
        if same && !jumped_back {
            return;
        }
        self.scorer = chart.map(|chart| Scorer::new(entry_id.to_owned(), chart));
    }

    fn show_results(&mut self, finished: &Scorer, keep_score: bool) {
        let Some(entry) = self
            .nav
            .session
            .queue
            .iter()
            .find(|entry| entry.entry_id == finished.entry_id)
            .cloned()
        else {
            return;
        };
        let singer = self.singer.clone().unwrap_or_else(|| "Singer".to_owned());
        let summary = finished.summary();
        let score = summary.score;
        // The stage shows the results; with the queue over, it is gone.
        if self.nav.session.is_idle() {
            self.nav.say(
                &format!(
                    "{singer} scored {} on {}: {}",
                    thousands(score),
                    entry.track.title,
                    summary.word
                ),
                Instant::now(),
            );
        }
        self.results = Some(Results {
            singer: singer.clone(),
            title: entry.track.title.clone(),
            summary,
            best: String::new(),
            until: Instant::now() + RESULTS_FOR,
        });
        if !keep_score {
            return;
        }
        let catalog = self.catalog.clone();
        let video_id = entry.track.video_id.clone();
        self.spawn(
            async move { catalog.karaoke_score(&video_id, &singer, score).await },
            move |ui, result| {
                let Ok(best) = result else { return };
                if let Some(results) = &mut ui.results {
                    results.best = match best.previous_best {
                        None => "First time singing it".to_owned(),
                        Some(before) if f64::from(score) > before => "New best!".to_owned(),
                        Some(_) => format!("Best: {}", thousands(best.best.round() as u32)),
                    };
                }
            },
        );
    }

    /// Draw the karaoke stage over the now-playing screen while the mode is on.
    fn draw_karaoke(&mut self) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let now = Instant::now();
        if self
            .results
            .as_ref()
            .is_some_and(|results| now >= results.until)
        {
            self.results = None;
        }
        let entry = self.nav.session.current_entry().cloned();
        // A song the singer sang that is no longer playing gets its results.
        if self.scorer.as_ref().is_some_and(|scorer| {
            Some(&scorer.entry_id) != entry.as_ref().map(|entry| &entry.entry_id)
        }) && let Some(finished) = self.scorer.take()
            && finished.sang()
        {
            self.show_results(&finished, true);
        }
        let open = self.on_stage() && self.karaoke.enabled && entry.is_some();
        app.set_karaoke_open(open);
        self.draw_results(&app);
        let Some(entry) = entry.filter(|_| open) else {
            self.models.karaoke_notes.set_vec(Vec::new());
            self.shown_karaoke_line = None;
            return;
        };
        // The lyrics beside the song make way for the stage.
        app.set_lyrics_mode(0);
        let video_id = entry.track.video_id.clone();
        app.set_karaoke_title(entry.track.title.as_str().into());
        app.set_karaoke_artist(entry.track.artists.as_str().into());
        let seconds = match self.clock.seconds() {
            Some((entry_id, seconds)) if entry_id == entry.entry_id => seconds,
            _ => self.nav.session.position_seconds,
        };
        app.set_karaoke_seconds(seconds as f32);
        app.set_karaoke_playing(self.nav.session.playing);
        let track = self.karaoke.track(&video_id);
        let chart = self.karaoke.chart_for(&video_id).cloned();
        let (state, status, progress) = match (track.map(|track| track.state), &chart) {
            (Some(TrackState::Ready), Some(_)) => (0, String::new(), 1.0),
            (Some(TrackState::Ready), None) => (1, "Getting the words ready…".to_owned(), 1.0),
            (Some(TrackState::Separating), _) => (
                1,
                "Taking the vocals out of this song…".to_owned(),
                track.map_or(0.0, |track| track.progress),
            ),
            (Some(TrackState::Failed), _) => (
                2,
                "This song's karaoke track couldn't be made, so it plays as it is".to_owned(),
                0.0,
            ),
            (Some(TrackState::Unavailable), _) => (
                2,
                "Karaoke isn't set up on the music server".to_owned(),
                0.0,
            ),
            (Some(TrackState::Queued) | None, _) => (
                1,
                "Waiting its turn to have its vocals taken out…".to_owned(),
                0.0,
            ),
        };
        app.set_karaoke_state(state);
        app.set_karaoke_status(status.into());
        app.set_karaoke_progress(progress as f32);
        let singer = self.singer.clone().unwrap_or_default();
        app.set_karaoke_singer(singer.as_str().into());
        let chart = chart.filter(|_| state == 0);
        self.follow_scorer(&entry.entry_id, chart.as_ref(), seconds);
        let Some(chart) = chart else {
            self.models.karaoke_notes.set_vec(Vec::new());
            if self.shown_karaoke_line.take().is_some() {
                self.models.karaoke_words.set_vec(Vec::new());
            }
            app.set_karaoke_sung_visible(false);
            return;
        };
        let lanes = Lanes::of(&chart);
        app.set_karaoke_lanes(lanes.count() as i32);
        let scorer = self.scorer.as_mut();
        let (score, sung, rating, hits) = match scorer {
            Some(scorer) => {
                let sung = scorer
                    .sung_at(seconds)
                    .map(|midi| lanes.place_sung(midi, scorer.note_near(seconds).unwrap_or(midi)));
                let rating = scorer.rating(seconds).unwrap_or_default();
                (scorer.score(), sung, rating, Some(&*scorer))
            }
            None => (0, None, "", None),
        };
        app.set_karaoke_score(thousands(score).into());
        app.set_karaoke_sung_visible(sung.is_some() && !singer.is_empty());
        app.set_karaoke_sung_lane(sung.unwrap_or(0.5));
        app.set_karaoke_rating(rating.into());
        let notes = karaoke::notes_in_view(&chart, &lanes, seconds);
        sync(
            &self.models.karaoke_notes,
            notes
                .iter()
                .map(|note| KaraokeNoteData {
                    start: note.start as f32,
                    end: note.end as f32,
                    lane: note.lane,
                    golden: note.golden,
                    hit: hits.map_or(0.0, |scorer| scorer.note_hit(note.index)),
                })
                .collect(),
        );
        let lines = karaoke::lines_at(&chart, seconds);
        let line_key = lines.current.map(|index| (video_id.clone(), index));
        if line_key != self.shown_karaoke_line {
            let words: Vec<KaraokeWordData> = lines
                .current
                .and_then(|index| chart.lines.get(index))
                .map(|line| {
                    line.words
                        .iter()
                        .map(|word| KaraokeWordData {
                            text: word.text.as_str().into(),
                            start: word.start_seconds as f32,
                            end: word.end_seconds as f32,
                        })
                        .collect()
                })
                .unwrap_or_default();
            self.models.karaoke_words.set_vec(words);
            self.shown_karaoke_line = line_key;
        }
        app.set_karaoke_next(lines.next_text.as_str().into());
        app.set_karaoke_count_in(lines.count_in_to.map_or(-1.0, |to| to as f32));
        app.set_karaoke_scale(lines.scale);
    }

    fn draw_results(&self, app: &App) {
        app.set_karaoke_results_open(self.results.is_some() && self.on_stage());
        let Some(results) = &self.results else { return };
        app.set_karaoke_results_singer(results.singer.as_str().into());
        app.set_karaoke_results_title(results.title.as_str().into());
        app.set_karaoke_results_score(thousands(results.summary.score).into());
        app.set_karaoke_results_word(results.summary.word.into());
        let lines = if results.summary.lines > 0 {
            format!(
                "{} of {} lines perfect",
                results.summary.perfect_lines, results.summary.lines
            )
        } else {
            String::new()
        };
        let detail = [lines, results.best.clone()]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect::<Vec<_>>()
            .join(" · ");
        app.set_karaoke_results_detail(detail.into());
    }

    /// The visuals run while the now-playing screen shows.
    fn update_visuals(&mut self) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let stage = if self.on_stage() {
            self.stage(app.get_lyrics_mode() != 0)
        } else {
            None
        };
        self.visuals.set_stage(&app, stage);
        app.set_has_visuals(self.visuals.drawing());
    }

    /// What the visuals need about the song playing now.
    fn stage(&mut self, side: bool) -> Option<Stage> {
        let entry = self.nav.session.current_entry()?.clone();
        let analysis = self.analysis_for(&entry.track.video_id);
        let depth = entry
            .track
            .artwork_url
            .as_deref()
            .and_then(|url| self.depth_for(url));
        let montage = self.montage_for(&entry.track.video_id);
        Some(Stage {
            entry_id: entry.entry_id,
            cover: self.current_cover(),
            depth,
            analysis,
            montage,
            playing: self.nav.session.playing,
            side,
        })
    }

    /// The server's analysis of `video_id`, asking for it when needed.
    fn analysis_for(&mut self, video_id: &str) -> Option<Arc<Analysis>> {
        let now = Instant::now();
        if self
            .analysis
            .as_ref()
            .is_none_or(|song| song.video_id != video_id)
        {
            self.analysis = Some(SongAnalysis {
                video_id: video_id.to_owned(),
                analysis: None,
                tries: 0,
                next_try: now,
                pending: false,
            });
        }
        let song = self.analysis.as_mut()?;
        let ask = song.analysis.is_none()
            && !song.pending
            && song.tries < ANALYSIS_TRIES
            && now >= song.next_try;
        let analysis = song.analysis.clone();
        if ask {
            song.pending = true;
            song.tries += 1;
            let catalog = self.catalog.clone();
            let wanted = video_id.to_owned();
            let video_id = video_id.to_owned();
            self.spawn(
                async move { catalog.analysis(&wanted).await },
                move |ui, result| ui.on_analysis(&video_id, result),
            );
        }
        analysis
    }

    /// The depth of the cover at `url`, asking the server for it when needed.
    fn depth_for(&mut self, url: &str) -> Option<Arc<Depth>> {
        let now = Instant::now();
        if self.depth.as_ref().is_none_or(|cover| cover.url != url) {
            self.depth = Some(CoverDepth {
                url: url.to_owned(),
                depth: None,
                tries: 0,
                next_try: now,
                pending: false,
                never: false,
            });
        }
        let cover = self.depth.as_mut()?;
        let ask = cover.depth.is_none()
            && !cover.pending
            && !cover.never
            && cover.tries < DEPTH_TRIES
            && now >= cover.next_try;
        let depth = cover.depth.clone();
        if ask {
            cover.pending = true;
            cover.tries += 1;
            let catalog = self.catalog.clone();
            let wanted = url.to_owned();
            let url = url.to_owned();
            self.spawn(
                async move { catalog.depth(&wanted).await },
                move |ui, result| ui.on_depth(&url, result),
            );
        }
        depth
    }

    fn on_depth(&mut self, url: &str, result: Result<Depth, catalog::DepthMissing>) {
        let Some(cover) = self.depth.as_mut().filter(|cover| cover.url == url) else {
            return;
        };
        cover.pending = false;
        match result {
            Ok(depth) => {
                log::info!("cover depth arrived");
                cover.depth = Some(Arc::new(depth));
            }
            Err(catalog::DepthMissing::NotYet) => {
                cover.next_try = Instant::now() + DEPTH_RETRY * cover.tries;
            }
            Err(catalog::DepthMissing::Never) => {
                log::info!("no depth for this cover: no Diorama");
                cover.never = true;
            }
        }
        self.update_visuals();
    }

    fn on_analysis(&mut self, video_id: &str, result: Result<Analysis, String>) {
        let Some(song) = self
            .analysis
            .as_mut()
            .filter(|song| song.video_id == video_id)
        else {
            return;
        };
        song.pending = false;
        match result {
            Ok(analysis) => {
                log::info!(
                    "analysis of {video_id}: {:.0} BPM, {} sections, {} drops",
                    analysis.tempo,
                    analysis.sections.len(),
                    analysis.drops.len()
                );
                song.analysis = Some(Arc::new(analysis));
            }
            Err(message) => {
                log::info!("no analysis of {video_id} yet: {message}");
                song.next_try = Instant::now() + ANALYSIS_RETRY * song.tries;
            }
        }
        self.update_visuals();
    }

    /// The song's montage for the visuals, asking for it when needed. It is
    /// decoded off the UI thread.
    fn montage_for(&mut self, video_id: &str) -> Option<Arc<MontageAtlas>> {
        let now = Instant::now();
        if self
            .montage
            .as_ref()
            .is_none_or(|song| song.video_id != video_id)
        {
            self.montage = Some(SongMontage {
                video_id: video_id.to_owned(),
                atlas: None,
                tries: 0,
                next_try: now,
                pending: false,
            });
        }
        let song = self.montage.as_mut()?;
        let ask = song.atlas.is_none()
            && !song.pending
            && song.tries < MONTAGE_TRIES
            && now >= song.next_try;
        let atlas = song.atlas.clone();
        if ask {
            song.pending = true;
            song.tries += 1;
            let catalog = self.catalog.clone();
            let wanted = video_id.to_owned();
            let video_id = video_id.to_owned();
            self.spawn(
                async move {
                    let (montage, jpeg) = catalog.montage(&wanted).await?;
                    tokio::task::spawn_blocking(move || MontageAtlas::decode(&montage, &jpeg))
                        .await
                        .map_err(|error| error.to_string())?
                },
                move |ui, result| ui.on_montage(&video_id, result),
            );
        }
        atlas
    }

    fn on_montage(&mut self, video_id: &str, result: Result<MontageAtlas, String>) {
        let Some(song) = self
            .montage
            .as_mut()
            .filter(|song| song.video_id == video_id)
        else {
            return;
        };
        song.pending = false;
        match result {
            Ok(atlas) => {
                log::info!(
                    "montage of {video_id}: {} pictures, {}×{}",
                    atlas.pictures.len(),
                    atlas.width,
                    atlas.height
                );
                song.atlas = Some(Arc::new(atlas));
            }
            Err(message) => {
                log::info!("no montage of {video_id} yet: {message}");
                song.next_try = Instant::now() + MONTAGE_RETRY * song.tries;
            }
        }
        self.update_visuals();
    }

    /// Ask the server whether it wants a picture of the screen, and send one.
    fn poll_capture(&mut self) {
        if !self.visuals.drawing() {
            return;
        }
        let request = self.http.get(format!("{}/tv/capture", self.server));
        self.spawn(
            async move {
                request
                    .send()
                    .await
                    .is_ok_and(|response| response.status() == reqwest::StatusCode::OK)
            },
            |ui, wanted| {
                if wanted {
                    ui.send_screenshot();
                }
            },
        );
    }

    fn send_screenshot(&mut self) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let (http, server, runtime) =
            (self.http.clone(), self.server.clone(), self.runtime.clone());
        self.visuals.capture(&app, move |screenshot: Screenshot| {
            runtime.spawn(async move {
                let Some(png) = tokio::task::spawn_blocking(move || encode_png(screenshot))
                    .await
                    .ok()
                    .flatten()
                else {
                    return;
                };
                let sent = http
                    .post(format!("{server}/tv/frame"))
                    .header("content-type", "image/png")
                    .body(png)
                    .send()
                    .await;
                if let Err(error) = sent {
                    log::warn!("could not send the screenshot: {error}");
                }
            });
        });
    }

    /// The decoded cover of the song playing now, if it has arrived.
    fn current_cover(&self) -> Option<Arc<Cover>> {
        let url = self
            .nav
            .session
            .current_entry()?
            .track
            .artwork_url
            .as_deref()?;
        let hero = self.hero.as_ref().filter(|hero| hero.url == url)?;
        hero.cover.clone()
    }

    /// Rest on the now-playing screen.
    #[cfg(feature = "screenshots")]
    pub fn rest(&mut self) {
        if !self.on_stage() {
            self.nav.rest();
            self.render();
        }
    }

    // IMAGES

    /// A decoded image for `url` at `pixels`, loading it if needed.
    fn image(&mut self, url: Option<&str>, pixels: u32, shape: Shape) -> Option<Image> {
        let url = url?;
        let key = (url.to_owned(), pixels, shape);
        if let Some(image) = self.images.get(&key) {
            return Some(image.clone());
        }
        if self
            .image_failed
            .get(&key)
            .is_some_and(|at| at.elapsed() < IMAGE_RETRY)
        {
            return None;
        }
        if self.image_pending.insert(key.clone()) {
            let http = self.http.clone();
            let server = self.server.clone();
            let wanted = url.to_owned();
            self.spawn(
                async move { crate::images::load(&http, &server, &wanted, pixels, shape, false).await },
                move |ui, result| {
                    ui.image_pending.remove(&key);
                    match result {
                        Ok(decoded) => {
                            ui.images
                                .insert(key.clone(), Image::from_rgba8(decoded.pixels));
                            ui.image_order.push_back(key);
                            while ui.image_order.len() > IMAGE_CACHE {
                                if let Some(old) = ui.image_order.pop_front() {
                                    ui.images.remove(&old);
                                }
                            }
                        }
                        Err(error) => {
                            log::warn!("artwork failed: {error}");
                            if ui.image_failed.len() > IMAGE_CACHE {
                                ui.image_failed.retain(|_, at| at.elapsed() < IMAGE_RETRY);
                            }
                            ui.image_failed.insert(key, Instant::now());
                        }
                    }
                },
            );
        }
        None
    }

    /// Load the now-playing cover, with its backdrop and tint.
    fn want_hero(&mut self, url: Option<&str>) {
        let Some(url) = url else {
            self.hero = None;
            return;
        };
        if self.hero.as_ref().is_some_and(|hero| hero.url == url)
            || self.hero_pending.as_deref() == Some(url)
            || self
                .hero_failed
                .as_ref()
                .is_some_and(|(failed, at)| failed == url && at.elapsed() < IMAGE_RETRY)
        {
            return;
        }
        self.hero_pending = Some(url.to_owned());
        let http = self.http.clone();
        let server = self.server.clone();
        let wanted = url.to_owned();
        let fetching = wanted.clone();
        self.spawn(
            async move {
                crate::images::load(&http, &server, &fetching, HERO_PIXELS, Shape::Rounded, true)
                    .await
            },
            move |ui, result| {
                if ui.hero_pending.as_deref() != Some(wanted.as_str()) {
                    return;
                }
                ui.hero_pending = None;
                match result {
                    Ok(decoded) => {
                        ui.hero = Some(Hero {
                            url: wanted,
                            image: Image::from_rgba8(decoded.pixels),
                            backdrop: decoded.backdrop.map(Image::from_rgba8),
                            tint: decoded.tint.unwrap_or(Color::from_rgb_u8(0x14, 0x20, 0x19)),
                            cover: decoded.cover,
                        });
                    }
                    Err(error) => {
                        log::warn!("cover failed: {error}");
                        ui.hero_failed = Some((wanted, Instant::now()));
                    }
                }
            },
        );
    }

    // DRAWING

    fn notice_text(&self, now: Instant) -> String {
        self.nav
            .notice(now)
            .map(str::to_owned)
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| self.nav.session.notice.clone())
    }

    pub fn render(&mut self) {
        let Some(app) = self.app.upgrade() else {
            return;
        };
        let now = Instant::now();
        let nav = &self.nav;
        let time = LocalTime::now(nav.session.utc_offset_minutes);
        self.shown_clock = time.clock();
        self.shown_notice = self.notice_text(now);
        app.set_clock(self.shown_clock.clone().into());
        app.set_notice(self.shown_notice.clone().into());
        app.set_controls_shown(nav.controls_shown());
        self.shown_scan_code = nav.scan_code_shown(now);
        app.set_scan_code_shown(self.shown_scan_code);
        app.set_tab(nav.tab.index() as i32);
        app.set_tabs_focused(nav.focus == Focus::Tabs && nav.menu.is_none());
        app.set_settings_focused(nav.focus == Focus::Settings && nav.menu.is_none());
        let status = if nav.session.connected {
            self.update_status.clone()
        } else {
            "Reconnecting…".to_owned()
        };
        app.set_status(status.into());

        let page = match nav.tab {
            Tab::NowPlaying if nav.session.is_idle() => 1,
            Tab::NowPlaying => 0,
            _ if nav.collection().is_some() => 4,
            Tab::Search => 3,
            _ => 2,
        };
        app.set_page(page);
        self.draw_player(&app);
        match page {
            1 => self.draw_idle(),
            2 => self.draw_shelves(&app, time),
            3 => self.draw_search(&app),
            4 => self.draw_collection(&app),
            _ => {}
        }
        self.draw_karaoke();
        self.draw_menu(&app);
        app.set_scan_card_open(nav_scan_card(&self.nav));
        self.draw_hints(page);
        self.update_visuals();
    }

    fn content_focused(&self) -> bool {
        self.nav.focus == Focus::Content && self.nav.menu.is_none()
    }

    fn draw_player(&mut self, app: &App) {
        let session = self.nav.session.clone();
        let entry = session.current_entry().cloned();
        let track = entry.as_ref().map(|entry| entry.track.clone());
        self.want_hero(
            track
                .as_ref()
                .and_then(|track| track.artwork_url.as_deref()),
        );
        let hero = self.hero.as_ref().filter(|hero| {
            track
                .as_ref()
                .and_then(|track| track.artwork_url.as_deref())
                == Some(hero.url.as_str())
        });
        app.set_has_artwork(hero.is_some());
        app.set_has_backdrop(hero.is_some_and(|hero| hero.backdrop.is_some()));
        if let Some(hero) = hero {
            app.set_artwork(hero.image.clone());
            if let Some(backdrop) = &hero.backdrop {
                app.set_backdrop(backdrop.clone());
            }
            app.set_tint(hero.tint);
        } else {
            app.set_tint(Color::from_rgb_u8(0x14, 0x20, 0x19));
        }
        let title = track
            .as_ref()
            .map(|track| track.title.clone())
            .unwrap_or_default();
        app.set_track_title(title.into());
        app.set_artists(
            track
                .as_ref()
                .map(|t| t.artists.clone())
                .unwrap_or_default()
                .into(),
        );
        app.set_album(
            track
                .as_ref()
                .and_then(|track| track.album.clone())
                .unwrap_or_default()
                .into(),
        );
        app.set_playing(session.playing);
        app.set_loading(session.loading);
        // While a seek is picked, the bar and the time show where it goes.
        let shown = self.nav.shown_position(Instant::now());
        app.set_position_text(clock(shown).into());
        app.set_duration_text(clock(session.duration_seconds).into());
        app.set_progress(if session.duration_seconds > 0.0 {
            (shown / session.duration_seconds) as f32
        } else {
            0.0
        });
        app.set_seek_focused(self.nav.on_seek_bar());
        let scrub = self.nav.scrub.map(|scrub| scrub.offset);
        app.set_scrubbing(scrub.is_some());
        app.set_seek_delta(scrub.map(seek_delta).unwrap_or_default().into());
        let place = match (&session.player_name, session.here) {
            (_, true) => "THIS TV".to_owned(),
            (Some(name), false) => name.to_uppercase(),
            (None, false) => "NO DEVICE".to_owned(),
        };
        let place = if session.playing {
            format!("PLAYING ON {place}")
        } else {
            format!("PAUSED · {place}")
        };
        app.set_where(place.into());
        let (from_kind, from_title) = session
            .playing_from
            .as_ref()
            .map(playing_from_line)
            .unwrap_or_default();
        app.set_from_kind(from_kind.into());
        app.set_from_title(from_title.into());

        let liked =
            self.nav.liked.as_ref().is_some_and(|(id, liked)| {
                *liked && Some(id) == track.as_ref().map(|t| &t.video_id)
            });
        let selectable = self.content_focused()
            && self.nav.tab == Tab::NowPlaying
            && self.nav.panel == Panel::None
            && !self.nav.on_bar;
        let controls = CONTROLS
            .iter()
            .enumerate()
            .map(|(index, control)| {
                let (icon, label, active) = match control {
                    Control::Previous => ("previous", "", false),
                    Control::PlayPause if !session.here && session.player_name.is_some() => {
                        ("play", "Play here", false)
                    }
                    Control::PlayPause if session.playing => ("pause", "", false),
                    Control::PlayPause => ("play", "", false),
                    Control::Next => ("next", "", false),
                    Control::Like => (if liked { "heart" } else { "heart-outline" }, "", liked),
                    Control::Shuffle => ("shuffle", "", session.shuffle),
                    Control::Repeat => match session.repeat {
                        RepeatMode::One => ("repeat-one", "", true),
                        RepeatMode::All => ("repeat", "", true),
                        RepeatMode::Off => ("repeat", "", false),
                    },
                    Control::Queue => ("queue", "Queue", self.nav.panel == Panel::Queue),
                    Control::Lyrics => ("lyrics", "Lyrics", self.nav.show_lyrics),
                };
                ButtonData {
                    icon: icon.into(),
                    label: label.into(),
                    selected: selectable && self.nav.control == index,
                    active,
                    primary: *control == Control::PlayPause && label.is_empty(),
                }
            })
            .collect();
        sync(&self.models.controls, controls);

        // The open queue shows what's next, and covers this.
        let next: Vec<_> = session
            .current
            .filter(|_| self.nav.panel == Panel::None)
            .map(|index| {
                session
                    .queue
                    .iter()
                    .skip(index + 1)
                    .take(UP_NEXT)
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let up_next = next
            .iter()
            .map(|entry| {
                let image = self.image(
                    entry.track.artwork_url.as_deref(),
                    ROW_PIXELS,
                    Shape::Rounded,
                );
                UpNextData {
                    title: entry.track.title.clone().into(),
                    artists: entry.track.artists.clone().into(),
                    has_image: image.is_some(),
                    image: image.unwrap_or_default(),
                }
            })
            .collect();
        sync(&self.models.up_next, up_next);

        // Panels
        app.set_panel(match self.nav.panel {
            Panel::None => 0,
            Panel::Queue => 1,
        });
        if self.nav.panel == Panel::Queue {
            let selectable = self.nav.focus == Focus::Content && self.nav.menu.is_none();
            let rows = session
                .queue
                .iter()
                .enumerate()
                .map(|(index, entry)| {
                    let near = index + 12 >= self.nav.queue_top
                        && index <= self.nav.queue_top + nav::QUEUE_ROWS_VISIBLE + 12;
                    let image = if near {
                        self.image(
                            entry.track.artwork_url.as_deref(),
                            ROW_PIXELS,
                            Shape::Rounded,
                        )
                    } else {
                        None
                    };
                    RowData {
                        kind: "track".into(),
                        title: entry.track.title.clone().into(),
                        subtitle: entry.track.artists.clone().into(),
                        detail: entry
                            .track
                            .duration_seconds
                            .map(clock)
                            .unwrap_or_default()
                            .into(),
                        number: SharedString::default(),
                        has_image: image.is_some(),
                        image: image.unwrap_or_default(),
                        round: false,
                        selected: selectable
                            && !self.nav.queue_on_clear
                            && index == self.nav.queue_row,
                        current: Some(index) == session.current,
                    }
                })
                .collect();
            sync(&self.models.queue_rows, rows);
            app.set_queue_top(self.nav.queue_top as i32);
            let after = session.current.map_or(0, |index| index + 1);
            let upcoming = session.queue.get(after..).unwrap_or_default();
            let autoplay = upcoming.iter().filter(|entry| entry.autoplay).count();
            let seconds = session
                .queue
                .iter()
                .filter_map(|entry| entry.track.duration_seconds)
                .sum();
            app.set_queue_summary(
                queue_summary(session.queue.len(), seconds, upcoming.len(), autoplay).into(),
            );
            app.set_queue_clear_shown(self.nav.clearable() > 0);
            app.set_queue_clear(ButtonData {
                icon: "remove".into(),
                label: "Clear".into(),
                selected: selectable && self.nav.queue_on_clear,
                active: false,
                primary: false,
            });
            app.set_queue_shuffle(session.shuffle);
            app.set_queue_repeat(match session.repeat {
                RepeatMode::Off => 0,
                RepeatMode::All => 1,
                RepeatMode::One => 2,
            });
        }
        // The lyrics beside the song: none (the song takes the middle), timed,
        // or plain text that scrolls with the song.
        let song = match &self.nav.lyrics {
            Some((id, Load::Loaded(Some(song))))
                if self.nav.show_lyrics
                    && Some(id) == track.as_ref().map(|t| &t.video_id)
                    && !song.text.trim().is_empty() =>
            {
                Some(song)
            }
            _ => None,
        };
        app.set_lyrics_mode(match song {
            None => 0,
            Some(song) if !song.lines.is_empty() => 1,
            Some(_) => 2,
        });
        let text = song.map(|song| song.text.clone()).unwrap_or_default();
        let lines = plain_lyric_lines(if song.is_some_and(|song| song.lines.is_empty()) {
            &text
        } else {
            ""
        });
        sync(&self.models.lyric_lines, lines);
        app.set_lyrics(text.into());
        self.draw_lyric_rows();
    }

    fn draw_idle(&mut self) {
        let selectable = self.content_focused();
        let buttons = IDLE_BUTTONS
            .iter()
            .enumerate()
            .map(|(index, button)| {
                let (icon, label) = match button {
                    IdleButton::Browse => ("home", "Browse music"),
                    IdleButton::Search => ("search", "Search"),
                };
                ButtonData {
                    icon: icon.into(),
                    label: label.into(),
                    selected: selectable && self.nav.idle_button == index,
                    active: false,
                    primary: false,
                }
            })
            .collect();
        sync(&self.models.idle_buttons, buttons);
    }

    fn card_data(&mut self, card: &Card, shelf: &str, selected: bool) -> CardData {
        let liked = card.is_liked_songs();
        let image = if liked {
            None
        } else {
            self.image(
                card.artwork_url.as_deref(),
                CARD_PIXELS,
                shape_of(card.kind),
            )
        };
        let (subtitle, subtitle_end) = split_year(card_subtitle(shelf, &card.subtitle));
        CardData {
            title: card.title.clone().into(),
            subtitle: subtitle.into(),
            subtitle_end: subtitle_end.into(),
            has_image: image.is_some(),
            image: image.unwrap_or_default(),
            round: card.kind == CardKind::Artist,
            liked,
            selected,
            playable: card.track.is_some(),
        }
    }

    /// Fill the shelf models from a tab's shelves, and say if they are
    /// loading or failed.
    fn draw_shelf_models(&mut self, app: &App, tab: Tab, selectable: bool) {
        let Some(browse) = self.nav.browse(tab) else {
            return;
        };
        let shelves = browse.shelves.clone();
        app.set_page_loading(shelves.content == Load::Loading);
        app.set_page_message(match &shelves.content {
            Load::Failed(message) => message.clone().into(),
            _ => SharedString::default(),
        });
        let selected = shelves.selected();
        let found = shelves.content.loaded().cloned().unwrap_or_default();
        let mut rows = Vec::with_capacity(found.len());
        for (row, shelf) in found.iter().enumerate() {
            let offset = shelves.offsets.get(row).copied().unwrap_or(0);
            let cards = shelf
                .cards
                .iter()
                .enumerate()
                .map(|(column, card)| {
                    // Load artwork for what's on screen and just past it.
                    let near = column + 2 >= offset && column <= offset + 9;
                    let is_selected = selectable && selected == Some((row, column));
                    if near
                        || self.images.contains_key(&(
                            card.artwork_url.clone().unwrap_or_default(),
                            CARD_PIXELS,
                            shape_of(card.kind),
                        ))
                    {
                        self.card_data(card, &shelf.title, is_selected)
                    } else {
                        let (subtitle, subtitle_end) =
                            split_year(card_subtitle(&shelf.title, &card.subtitle));
                        CardData {
                            title: card.title.clone().into(),
                            subtitle: subtitle.into(),
                            subtitle_end: subtitle_end.into(),
                            round: card.kind == CardKind::Artist,
                            liked: card.is_liked_songs(),
                            selected: is_selected,
                            playable: card.track.is_some(),
                            ..CardData::default()
                        }
                    }
                })
                .collect();
            let tip = (tab == Tab::Library)
                .then(|| nav::library_tip(&found, row))
                .flatten();
            rows.push((shelf.title.clone(), tip, cards));
        }
        self.models.sync_shelves(rows);
        sync(
            &self.models.offsets,
            shelves
                .offsets
                .iter()
                .map(|offset| *offset as i32)
                .collect(),
        );
        app.set_shelf_top(shelves.row as i32);
    }

    fn draw_shelves(&mut self, app: &App, time: LocalTime) {
        let tab = self.nav.tab;
        let selectable = self.content_focused();
        self.draw_shelf_models(app, tab, selectable);
        let (title, subtitle) = match tab {
            Tab::Library => (
                "Your library",
                "Your playlists, saved albums, and followed artists",
            ),
            _ => (time.greeting(), "Pick something to play on this TV"),
        };
        app.set_page_title(title.into());
        app.set_page_subtitle(subtitle.into());
    }

    fn draw_search(&mut self, app: &App) {
        let search = self.nav.search.clone();
        let in_keyboard = self.content_focused()
            && !search.in_results
            && !search.in_recent
            && !search.on_mic
            && search.voice.is_none();
        app.set_query(search.query.clone().into());
        app.set_keyboard_focused(in_keyboard);
        app.set_mic_focused(self.content_focused() && search.on_mic && search.voice.is_none());
        app.set_voice_state(match &search.voice {
            None => 0,
            Some(Listening::Starting) => 1,
            Some(Listening::Asking) => 2,
            Some(Listening::Hearing(_)) => 3,
            Some(Listening::Thinking(_)) => 4,
        });
        app.set_voice_heard(
            search
                .voice
                .as_ref()
                .map(|listening| listening.heard().to_owned())
                .unwrap_or_default()
                .into(),
        );
        let mut keys: Vec<KeyData> = KEYBOARD
            .chars()
            .enumerate()
            .map(|(index, character)| KeyData {
                label: character.to_ascii_uppercase().to_string().into(),
                icon: SharedString::default(),
                span: 1,
                selected: in_keyboard && search.key == index,
            })
            .collect();
        keys.extend(WIDE_KEYS.iter().enumerate().map(|(index, label)| KeyData {
            label: (*label).into(),
            icon: if *label == "Delete" {
                "backspace".into()
            } else {
                SharedString::default()
            },
            span: 2,
            selected: in_keyboard && search.key == KEYBOARD.len() + index,
        }));
        debug_assert_eq!(KEYBOARD.len() % KEY_COLUMNS, 0);
        sync(&self.models.keys, keys);
        let recent = if search.showing_recent() {
            let in_recent = self.content_focused() && search.in_recent;
            search
                .recent
                .iter()
                .enumerate()
                .map(|(index, query)| RowData {
                    kind: "search".into(),
                    title: query.clone().into(),
                    selected: in_recent && index == search.recent_row,
                    ..RowData::default()
                })
                .collect()
        } else {
            Vec::new()
        };
        sync(&self.models.recent_searches, recent);
        let selectable = self.content_focused() && search.in_results;
        self.draw_shelf_models(app, Tab::Search, selectable);
        if search.query.trim().is_empty() {
            app.set_page_loading(false);
            app.set_page_message(SharedString::default());
        }
    }

    fn draw_collection(&mut self, app: &App) {
        let Some(page) = self.nav.collection().cloned() else {
            return;
        };
        let focused = self.content_focused();
        let current_video = self
            .nav
            .session
            .current_entry()
            .map(|entry| entry.track.video_id.clone());
        app.set_page_loading(page.content == Load::Loading);
        app.set_page_message(match &page.content {
            Load::Failed(message) => message.clone().into(),
            _ => SharedString::default(),
        });
        app.set_col_kind(
            match page.kind {
                CollectionKind::Album => "ALBUM",
                CollectionKind::Playlist => "PLAYLIST",
                CollectionKind::MyPlaylist => "YOUR PLAYLIST",
                CollectionKind::Artist => "ARTIST",
            }
            .into(),
        );
        app.set_col_round(page.kind == CollectionKind::Artist);
        let liked = page.kind == CollectionKind::MyPlaylist && page.id == LIKED_PLAYLIST_ID;
        app.set_col_liked(liked);
        let collection = page.content.loaded().cloned();
        app.set_col_title(
            collection
                .as_ref()
                .map(|c| c.title.clone())
                .unwrap_or_default()
                .into(),
        );
        // "Artist" under the ARTIST label says nothing new.
        let subtitle = collection
            .as_ref()
            .map(|c| c.subtitle.clone())
            .filter(|subtitle| !subtitle.eq_ignore_ascii_case(page.kind.as_str()))
            .unwrap_or_default();
        app.set_col_subtitle(subtitle.into());
        app.set_col_description(
            collection
                .as_ref()
                .and_then(|c| c.description.clone())
                .map(|text| text.replace('\n', " "))
                .unwrap_or_default()
                .into(),
        );
        let cover = if liked {
            None
        } else {
            self.image(
                collection.as_ref().and_then(|c| c.artwork_url.as_deref()),
                COVER_PIXELS,
                if page.kind == CollectionKind::Artist {
                    Shape::Round
                } else {
                    Shape::Rounded
                },
            )
        };
        app.set_col_has_artwork(cover.is_some());
        app.set_col_artwork(cover.unwrap_or_default());
        let saved = SaveKind::from_collection(page.kind)
            .is_some_and(|kind| self.nav.is_saved(kind, &page.id));
        let buttons = page
            .buttons()
            .iter()
            .enumerate()
            .map(|(index, button)| {
                // Only Play has a label, so all four fit beside the cover;
                // the hints say what the others do.
                let (icon, label) = match button {
                    CollectionButton::Play => ("play", "Play"),
                    CollectionButton::Shuffle => ("shuffle", ""),
                    CollectionButton::Queue => ("queue", ""),
                    CollectionButton::Save if saved => ("check", ""),
                    CollectionButton::Save => ("add", ""),
                };
                ButtonData {
                    icon: icon.into(),
                    label: label.into(),
                    selected: focused && !page.in_list && page.button == index,
                    active: *button == CollectionButton::Save && saved,
                    primary: false,
                }
            })
            .collect();
        sync(&self.models.col_buttons, buttons);
        let Some(collection) = collection else {
            sync(&self.models.col_rows, Vec::new());
            return;
        };
        let numbered = page.kind == CollectionKind::Album;
        let rows = page
            .rows()
            .iter()
            .enumerate()
            .map(|(index, row)| {
                let selected = focused && page.in_list && page.row == index;
                let near = index + 12 >= page.top && index <= page.top + 24;
                match *row {
                    RowRef::Track(track_index) => {
                        let track = &collection.tracks[track_index];
                        let image = if numbered || !near {
                            None
                        } else {
                            self.image(track.artwork_url.as_deref(), ROW_PIXELS, Shape::Rounded)
                        };
                        RowData {
                            kind: "track".into(),
                            title: track.title.clone().into(),
                            subtitle: if numbered && track.artists == collection.subtitle {
                                SharedString::default()
                            } else {
                                track.artists.clone().into()
                            },
                            detail: track.duration_seconds.map(clock).unwrap_or_default().into(),
                            number: if numbered {
                                (track_index + 1).to_string().into()
                            } else {
                                SharedString::default()
                            },
                            has_image: image.is_some(),
                            image: image.unwrap_or_default(),
                            round: false,
                            selected,
                            current: current_video.as_deref() == Some(track.video_id.as_str()),
                        }
                    }
                    RowRef::Header(shelf) => RowData {
                        kind: "header".into(),
                        title: collection.shelves[shelf].title.clone().into(),
                        ..RowData::default()
                    },
                    RowRef::Card(shelf, card) => {
                        let card = &collection.shelves[shelf].cards[card];
                        let image = if near {
                            self.image(card.artwork_url.as_deref(), ROW_PIXELS, shape_of(card.kind))
                        } else {
                            None
                        };
                        RowData {
                            kind: "link".into(),
                            title: card.title.clone().into(),
                            subtitle: card.subtitle.clone().into(),
                            detail: SharedString::default(),
                            number: SharedString::default(),
                            has_image: image.is_some(),
                            image: image.unwrap_or_default(),
                            round: card.kind == CardKind::Artist,
                            selected,
                            current: false,
                        }
                    }
                }
            })
            .collect();
        sync(&self.models.col_rows, rows);
        app.set_col_top(page.top as i32);
    }

    fn draw_menu(&mut self, app: &App) {
        let Some(menu) = &self.nav.menu else {
            app.set_menu_open(false);
            return;
        };
        app.set_menu_open(true);
        app.set_menu_title(menu.title.clone().into());
        app.set_menu_subtitle(menu.subtitle.clone().into());
        let items = menu
            .items
            .iter()
            .enumerate()
            .map(|(index, action)| MenuItemData {
                icon: action.icon().into(),
                label: action.label().as_ref().into(),
                selected: index == menu.selected,
            })
            .collect();
        sync(&self.models.menu_items, items);
    }

    fn draw_hints(&mut self, page: i32) {
        let search = &self.nav.search;
        let search_keyboard =
            page == 3 && !search.in_results && !search.in_recent && !search.on_mic;
        let on_save = self.nav.collection().and_then(|page| {
            let button = page.buttons().get(page.button).copied();
            let kind = SaveKind::from_collection(page.kind)?;
            (!page.in_list && button == Some(CollectionButton::Save))
                .then(|| (kind, self.nav.is_saved(kind, &page.id)))
        });
        let save_label = match on_save {
            Some((SaveKind::Album, false)) => "Save to your library",
            Some((SaveKind::Album, true)) => "Remove from your library",
            Some((SaveKind::Artist, false)) => "Follow",
            Some((SaveKind::Artist, true)) => "Unfollow",
            None => "",
        };
        let save_hints = [("OK", save_label), ("Back", "Go back")];
        let hints: &[(&str, &str)] = match page {
            3 if search.voice.is_some() => &[("OK", "Search"), ("Back", "Cancel")],
            3 if search.on_mic => &[
                ("OK", "Voice search"),
                ("▼", "Keyboard"),
                ("Back", "Menu bar"),
            ],
            2 => &[
                ("OK", "Play or open"),
                ("Hold OK", "More options"),
                ("Back", "Menu bar"),
            ],
            3 if search_keyboard && search.showing_recent() => &[
                ("OK", "Type"),
                ("▶", "Recent searches"),
                ("Back", "Menu bar"),
            ],
            3 if search_keyboard => &[("OK", "Type"), ("▶", "Results"), ("Back", "Menu bar")],
            3 if search.in_recent => &[
                ("OK", "Search again"),
                ("Hold OK", "More options"),
                ("◀", "Keyboard"),
            ],
            4 if on_save.is_some() => &save_hints,
            3 => &[
                ("OK", "Play or open"),
                ("Hold OK", "More options"),
                ("◀", "Keyboard"),
            ],
            4 => &[
                ("OK", "Play"),
                ("Hold OK", "More options"),
                ("Back", "Go back"),
            ],
            _ => &[],
        };
        sync(
            &self.models.hints,
            hints
                .iter()
                .map(|(key, label)| HintData {
                    key: (*key).into(),
                    label: (*label).into(),
                })
                .collect(),
        );
    }
}

/// The remote's media keys, as the patched Slint Android backend sends them
/// (`media_key` in `vendor/i-slint-backend-android-activity`): characters
/// from Unicode's private use area, which no keyboard types.
const MEDIA_KEYS: [(&str, Key); 9] = [
    ("\u{E000}", Key::PlayPause),
    ("\u{E001}", Key::Play),
    ("\u{E002}", Key::Pause),
    ("\u{E003}", Key::Stop),
    ("\u{E004}", Key::Next),
    ("\u{E005}", Key::Previous),
    ("\u{E006}", Key::FastForward),
    ("\u{E007}", Key::Rewind),
    // The search key, and the voice key where Android passes it on.
    ("\u{E008}", Key::Voice),
];

/// The remote's keys as Slint names them.
fn map_key(text: &str) -> Option<Key> {
    let is = |key: SlintKey| SharedString::from(key).as_str() == text;
    if let Some((_, key)) = MEDIA_KEYS.iter().find(|(media, _)| *media == text) {
        Some(*key)
    } else if is(SlintKey::UpArrow) {
        Some(Key::Up)
    } else if is(SlintKey::DownArrow) {
        Some(Key::Down)
    } else if is(SlintKey::LeftArrow) {
        Some(Key::Left)
    } else if is(SlintKey::RightArrow) {
        Some(Key::Right)
    } else if is(SlintKey::Return) {
        Some(Key::Ok)
    } else if is(SlintKey::Back) || is(SlintKey::Escape) {
        Some(Key::Back)
    } else if is(SlintKey::Backspace) {
        Some(Key::Backspace)
    } else {
        let mut characters = text.chars();
        match (characters.next(), characters.next()) {
            (Some(character), None) if character.is_alphanumeric() || character == ' ' => {
                Some(Key::Char(character))
            }
            _ => None,
        }
    }
}

/// Whether the large scan code shows, over everything but a menu.
fn nav_scan_card(nav: &Nav) -> bool {
    nav.scan_card && nav.menu.is_none()
}

/// The kinds a card's subtitle may lead with ("Artist · 66.1M monthly
/// audience").
const CARD_KINDS: [&str; 7] = ["Artist", "Album", "Single", "EP", "Playlist", "Song", "Mix"];

/// A card's subtitle as the TV shows it, short enough to fit under the
/// cover: the kind it leads with goes where the shelf's title already says
/// it ("Artist" under Artists, but not "EP" under Albums), and an artist's
/// monthly audience reads as listeners.
fn card_subtitle(shelf: &str, subtitle: &str) -> String {
    let shelf = shelf.to_lowercase();
    let mut parts: Vec<&str> = subtitle.split(" · ").collect();
    if parts.len() > 1
        && CARD_KINDS.contains(&parts[0])
        && shelf
            .split(|character: char| !character.is_alphanumeric())
            .any(|word| word.starts_with(&parts[0].to_lowercase()))
    {
        parts.remove(0);
    }
    parts
        .iter()
        .map(|part| match part.strip_suffix(" monthly audience") {
            Some(count) => format!("{count} listeners"),
            None => (*part).to_owned(),
        })
        .collect::<Vec<_>>()
        .join(" · ")
}

/// A card's subtitle and the year it ends with, if it does: " · 2024".
/// The card cuts the first part short to fit, never the year.
fn split_year(subtitle: String) -> (String, String) {
    match subtitle.rsplit_once(" · ") {
        Some((rest, year))
            if year.len() == 4 && year.chars().all(|character| character.is_ascii_digit()) =>
        {
            (rest.to_owned(), format!(" · {year}"))
        }
        _ => (subtitle, String::new()),
    }
}

/// How far a seek being picked goes: "+0:30", "−1:05".
fn seek_delta(offset: f64) -> String {
    let sign = if offset < 0.0 { '−' } else { '+' };
    format!("{sign}{}", clock(offset.abs().round()))
}

/// Plain lyrics as the lines the screen lays out one by one. A blank line
/// (between verses) keeps its height as a single space.
fn plain_lyric_lines(text: &str) -> Vec<SharedString> {
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }
    text.lines()
        .map(|line| {
            let line = line.trim();
            SharedString::from(if line.is_empty() { " " } else { line })
        })
        .collect()
}

/// A new small offset for the resting screens, each -1 to 1, from the clock.
fn drift() -> (f32, f32) {
    let seed = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_millis() as u64);
    let x = (seed % 1000) as f32 / 500.0 - 1.0;
    let y = ((seed / 1000) % 1000) as f32 / 500.0 - 1.0;
    (x, y)
}

/// The line over the queue: how many songs follow, and how many of those
/// autoplay added.
/// The whole queue at a glance, then what is left of it: "14 songs, 1 hr 5
/// min · 11 after this one, 10 from autoplay". Songs of unknown length
/// count as none.
fn queue_summary(songs: usize, seconds: f64, upcoming: usize, autoplay: usize) -> String {
    let left = match (upcoming, autoplay) {
        (0, _) => "this is the last".to_owned(),
        (count, 0) => format!("{count} after this one"),
        (count, from) if from == count => format!("{count} after this one, all from autoplay"),
        (count, from) => format!("{count} after this one, {from} from autoplay"),
    };
    format!("{} · {left}", queue_length(songs, seconds))
}

fn queue_length(songs: usize, seconds: f64) -> String {
    let count = if songs == 1 {
        "1 song".to_owned()
    } else {
        format!("{songs} songs")
    };
    let minutes = (seconds / 60.0).round() as u64;
    match (minutes / 60, minutes % 60) {
        (0, 0) => count,
        (0, minutes) => format!("{count}, {minutes} min"),
        (hours, 0) => format!("{count}, {hours} hr"),
        (hours, minutes) => format!("{count}, {hours} hr {minutes} min"),
    }
}

/// A screenshot as PNG, at half size: enough to see the visuals.
fn encode_png(screenshot: Screenshot) -> Option<Vec<u8>> {
    let image = image::RgbaImage::from_raw(screenshot.width, screenshot.height, screenshot.rgba)?;
    let half = image::imageops::resize(
        &image,
        (screenshot.width / 2).max(1),
        (screenshot.height / 2).max(1),
        image::imageops::FilterType::Triangle,
    );
    let mut png = std::io::Cursor::new(Vec::new());
    half.write_to(&mut png, image::ImageFormat::Png).ok()?;
    Some(png.into_inner())
}

#[cfg(test)]
mod tests {
    use super::{
        Key, card_subtitle, map_key, plain_lyric_lines, queue_length, queue_summary, seek_delta,
        split_year,
    };

    #[test]
    fn keeps_the_year_apart_so_it_always_shows() {
        assert_eq!(
            split_year("Westside Gunn · 2024".into()),
            ("Westside Gunn".into(), " · 2024".into())
        );
        assert_eq!(
            split_year("11 songs".into()),
            ("11 songs".into(), String::new())
        );
        assert_eq!(split_year("2024".into()), ("2024".into(), String::new()));
    }

    #[test]
    fn sums_up_the_whole_queue() {
        assert_eq!(queue_length(14, 3900.0), "14 songs, 1 hr 5 min");
        assert_eq!(queue_length(1, 200.0), "1 song, 3 min");
        assert_eq!(queue_length(20, 7190.0), "20 songs, 2 hr");
        assert_eq!(queue_length(2, 0.0), "2 songs");
    }

    #[test]
    fn shortens_card_subtitles_for_their_shelf() {
        assert_eq!(
            card_subtitle("Artists", "Artist · 66.1M monthly audience"),
            "66.1M listeners"
        );
        assert_eq!(
            card_subtitle("Albums", "Album · Daft Punk · 2013"),
            "Daft Punk · 2013"
        );
        // An EP among albums says so.
        assert_eq!(
            card_subtitle("Albums", "EP · Kid Brutal · 2024"),
            "EP · Kid Brutal · 2024"
        );
        assert_eq!(
            card_subtitle("Your playlists", "Playlist · 11 songs"),
            "11 songs"
        );
        // Where the shelf doesn't say, the kind stays.
        assert_eq!(
            card_subtitle("Top result", "Artist · 236M monthly audience"),
            "Artist · 236M listeners"
        );
        assert_eq!(card_subtitle("Songs", "Daft Punk"), "Daft Punk");
        assert_eq!(card_subtitle("Artists", "Artist"), "Artist");
    }

    #[test]
    fn says_how_far_a_seek_goes() {
        assert_eq!(seek_delta(30.0), "+0:30");
        assert_eq!(seek_delta(-65.4), "−1:05");
    }

    #[test]
    fn splits_plain_lyrics_into_lines() {
        assert_eq!(
            plain_lyric_lines("\nOne\n\nTwo  \n"),
            vec!["One", " ", "Two"]
        );
        assert!(plain_lyric_lines("  ").is_empty());
    }

    #[test]
    fn maps_the_media_keys() {
        assert_eq!(map_key("\u{E000}"), Some(Key::PlayPause));
        assert_eq!(map_key("\u{E004}"), Some(Key::Next));
        assert_eq!(map_key("\u{E007}"), Some(Key::Rewind));
        assert_eq!(map_key("\u{E008}"), Some(Key::Voice));
        assert_eq!(map_key("\n"), Some(Key::Ok));
        assert_eq!(map_key("a"), Some(Key::Char('a')));
        assert_eq!(map_key("\u{E0FF}"), None);
    }

    #[test]
    fn summarizes_the_queue_with_autoplay() {
        assert_eq!(
            queue_summary(1, 200.0, 0, 0),
            "1 song, 3 min · this is the last"
        );
        assert_eq!(
            queue_summary(4, 800.0, 3, 0),
            "4 songs, 13 min · 3 after this one"
        );
        assert_eq!(
            queue_summary(14, 3900.0, 12, 10),
            "14 songs, 1 hr 5 min · 12 after this one, 10 from autoplay"
        );
        assert_eq!(
            queue_summary(11, 3000.0, 10, 10),
            "11 songs, 50 min · 10 after this one, all from autoplay"
        );
    }
}

/// A whole number with thousands apart: 10,000.
fn thousands(value: u32) -> String {
    let digits = value.to_string();
    let mut out = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index) % 3 == 0 {
            out.push(',');
        }
        out.push(digit);
    }
    out
}
