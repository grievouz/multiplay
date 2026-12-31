//! Playback of the open mix: which video each player shows, what comes next,
//! and what to do when a stream breaks.

use std::{
    collections::{HashMap, HashSet},
    hash::{BuildHasher, RandomState},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{Receiver, Sender, channel},
    },
    thread,
    time::{Duration, Instant},
};

use multiplay_core::{Edge, Player, Trim, Video};

use crate::{
    library::Library,
    mixer::MixerHandle,
    resolve::{Source, resolve},
    track::{Frame, Start, Track},
};

/// How long before the end the next video is made ready.
const PREPARE_SECS: f64 = 12.0;
/// A stream that stops this long before its end has broken off.
const BROKEN_OFF_SECS: f64 = 3.0;
const MAX_RETRIES: u32 = 6;
/// How much to play before a new end point, so you can hear where it cuts.
const END_PREVIEW_SECS: u32 = 3;

type Lookup = Result<Source, String>;

pub struct Deck {
    ffmpeg: PathBuf,
    /// `None` until it has been downloaded.
    yt_dlp: Option<PathBuf>,
    /// Videos to look up as soon as there is a yt-dlp.
    waiting: HashSet<String>,
    pub mixer: MixerHandle,
    even_loudness: Arc<AtomicBool>,
    channels: Vec<Channel>,
    sources: HashMap<String, Source>,
    looking_up: HashSet<String>,
    found: Receiver<(String, Lookup)>,
    report: Sender<(String, Lookup)>,
    /// Answers for links that aren't in a queue yet.
    answers: HashMap<String, Lookup>,
    /// The player being trimmed stays on its video.
    pub trimming: Option<i64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum When {
    /// As soon as it is ready.
    Now,
    /// When the current one is over.
    AtEnd,
}

/// A video to play, waiting for its stream to be found or for its turn.
struct Upcoming {
    video_id: i64,
    youtube_id: String,
    at: f64,
    when: When,
    not_before: Instant,
    track: Option<Track>,
}

/// One player on screen.
pub struct Channel {
    pub player_id: i64,
    video_id: i64,
    playing: bool,
    track: Option<Track>,
    upcoming: Option<Upcoming>,
    retries: u32,
    pub problem: Option<String>,
}

impl Channel {
    pub fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn video_id(&self) -> i64 {
        self.video_id
    }

    pub fn frame(&self) -> Option<&Frame> {
        self.track.as_ref()?.frame()
    }

    /// Waiting for a video that should be playing already.
    pub fn is_loading(&self) -> bool {
        self.problem.is_none() && self.upcoming.as_ref().is_some_and(|upcoming| upcoming.when == When::Now)
    }

    /// In seconds.
    pub fn position(&self) -> f64 {
        match (&self.upcoming, &self.track) {
            (Some(Upcoming { when: When::Now, at, .. }), _) => *at,
            (_, Some(track)) => track.position(),
            _ => 0.0,
        }
    }

    #[cfg(test)]
    pub fn track(&self) -> Option<&Track> {
        self.track.as_ref()
    }

    fn set_playing(&mut self, playing: bool) {
        self.playing = playing;
        // While jumping elsewhere, the old spot stays silent.
        let audible = playing && !self.is_loading();
        if let Some(track) = &self.track {
            track.controls.playing.store(audible, Relaxed);
        }
    }

    fn go_to(&mut self, video: &Video, at: f64, when: When, wait: Duration) {
        self.upcoming = Some(Upcoming {
            video_id: video.id,
            youtube_id: video.youtube_id.clone(),
            at,
            when,
            not_before: Instant::now() + wait,
            track: None,
        });
        if when == When::Now {
            self.video_id = video.id;
            self.problem = None;
            self.set_playing(self.playing);
        }
    }

    /// What was prepared may no longer be what comes next.
    fn forget_next(&mut self) {
        self.upcoming.take_if(|upcoming| upcoming.when == When::AtEnd);
    }
}

impl Deck {
    pub fn new(ffmpeg: PathBuf, yt_dlp: Option<PathBuf>, mixer: MixerHandle) -> Self {
        let (report, found) = channel();
        Self {
            ffmpeg,
            yt_dlp,
            waiting: HashSet::new(),
            mixer,
            even_loudness: Arc::new(AtomicBool::new(true)),
            channels: Vec::new(),
            sources: HashMap::new(),
            looking_up: HashSet::new(),
            found,
            report,
            answers: HashMap::new(),
            trimming: None,
        }
    }

    pub fn use_yt_dlp(&mut self, program: PathBuf) {
        self.yt_dlp = Some(program);
        for youtube_id in std::mem::take(&mut self.waiting) {
            self.find(&youtube_id);
        }
    }

    /// Something has to be looked up, but yt-dlp isn't there yet.
    pub fn needs_yt_dlp(&self) -> bool {
        !self.waiting.is_empty()
    }

    /// Getting yt-dlp didn't work, so nothing that needs it will either.
    pub fn give_up_waiting(&mut self) {
        for youtube_id in self.waiting.drain() {
            let problem =
                "multiplay couldn’t download yt-dlp, which finds the videos. Check your connection.";
            let _ = self.report.send((youtube_id, Err(problem.into())));
        }
    }

    /// Shows the players of the open mix, paused.
    pub fn open_mix(&mut self, library: &Library) {
        self.channels.clear();
        self.trimming = None;
        if let Some(mix) = library.active() {
            for player in &mix.players {
                self.add_channel(player, false);
            }
        }
    }

    pub fn add_channel(&mut self, player: &Player, playing: bool) {
        let Some(video) = player.videos.first() else { return };
        let mut channel = Channel {
            player_id: player.id,
            video_id: video.id,
            playing,
            track: None,
            upcoming: None,
            retries: 0,
            problem: None,
        };
        channel.go_to(video, video.trim.start.into(), When::Now, Duration::ZERO);
        self.channels.push(channel);
    }

    pub fn remove_channel(&mut self, player_id: i64) {
        self.channels.retain(|channel| channel.player_id != player_id);
    }

    pub fn channel(&self, player_id: i64) -> Option<&Channel> {
        self.channels.iter().find(|channel| channel.player_id == player_id)
    }

    fn channel_mut(&mut self, player_id: i64) -> Option<&mut Channel> {
        self.channels.iter_mut().find(|channel| channel.player_id == player_id)
    }

    pub fn any_playing(&self) -> bool {
        self.channels.iter().any(|channel| channel.playing)
    }

    /// Something on screen is about to change by itself.
    pub fn is_busy(&self) -> bool {
        !self.looking_up.is_empty()
            || !self.waiting.is_empty()
            || self.channels.iter().any(|channel| channel.playing || channel.upcoming.is_some())
    }

    pub fn toggle(&mut self, player_id: i64) {
        if let Some(channel) = self.channel_mut(player_id) {
            channel.set_playing(!channel.playing);
        }
    }

    pub fn toggle_all(&mut self) {
        let playing = !self.any_playing();
        for channel in &mut self.channels {
            channel.set_playing(playing);
        }
    }

    pub fn restart_all(&mut self, library: &Library) {
        for channel in &mut self.channels {
            channel.playing = true;
            if let Some(video) = library.video(channel.player_id, channel.video_id) {
                channel.go_to(video, video.trim.start.into(), When::Now, Duration::ZERO);
            }
        }
    }

    pub fn select(&mut self, library: &Library, player_id: i64, video_id: i64) {
        if let (Some(channel), Some(video)) =
            (self.channel_mut(player_id), library.video(player_id, video_id))
        {
            channel.playing = true;
            channel.retries = 0;
            channel.go_to(video, video.trim.start.into(), When::Now, Duration::ZERO);
        }
    }

    /// Tries again after a problem.
    pub fn retry(&mut self, library: &Library, player_id: i64) {
        if let Some(channel) = self.channel(player_id) {
            self.select(library, player_id, channel.video_id);
        }
    }

    /// Removes a video from the queue, moving on first if it is the current one.
    pub fn delete_video(&mut self, library: &mut Library, player_id: i64, video_id: i64) {
        if let Some(channel) = self.channel_mut(player_id) {
            channel.forget_next();
            if channel.video_id == video_id
                && let Some(player) = library.player(player_id)
                && player.videos.len() > 1
                && let Some(next) = player.next_after(video_id, random()).and_then(|id| player.video(id))
            {
                channel.retries = 0;
                channel.go_to(next, next.trim.start.into(), When::Now, Duration::ZERO);
            }
        }
        library.delete_video(player_id, video_id);
        if library.player(player_id).is_none() {
            self.remove_channel(player_id);
        }
    }

    pub fn queue_changed(&mut self, player_id: i64) {
        if let Some(channel) = self.channel_mut(player_id) {
            channel.forget_next();
        }
    }

    pub fn set_volume(&mut self, library: &mut Library, player_id: i64, volume: u8) {
        if let Some(channel) = self.channel(player_id) {
            library.edit_video(player_id, channel.video_id, |video| video.volume = volume);
            if let Some(track) = &channel.track {
                track.controls.volume.set(volume.into());
            }
        }
    }

    /// Moves an edge of the current video. When `done`, it jumps there, so you
    /// hear the result.
    pub fn move_edge(&mut self, library: &mut Library, player_id: i64, edge: Edge, secs: u32, done: bool) {
        let Some(video) = self.current(library, player_id) else { return };
        let Some(duration) = video.duration_secs else { return };
        let trim = video.trim.with_edge(edge, secs, duration);
        self.set_trim(library, player_id, trim);
        if done
            && let (Some(video), Some(channel)) =
                (self.current(library, player_id), self.channel_mut(player_id))
        {
            let at = match edge {
                Edge::Start => trim.start,
                Edge::End => trim.end.unwrap_or(duration).saturating_sub(END_PREVIEW_SECS).max(trim.start),
            };
            channel.go_to(&video, at.into(), When::Now, Duration::ZERO);
        }
    }

    /// Puts an edge where the video is right now.
    pub fn mark_edge(&mut self, library: &mut Library, player_id: i64, edge: Edge) {
        let position = self.channel(player_id).map_or(0.0, Channel::position) as u32;
        if let Some(video) = self.current(library, player_id)
            && let Some(duration) = video.duration_secs
        {
            self.set_trim(library, player_id, video.trim.with_edge(edge, position, duration));
        }
    }

    pub fn set_trim(&mut self, library: &mut Library, player_id: i64, trim: Trim) {
        if let Some(channel) = self.channel_mut(player_id) {
            channel.forget_next();
            library.edit_video(player_id, channel.video_id, |video| video.trim = trim);
        }
    }

    pub fn current(&self, library: &Library, player_id: i64) -> Option<Video> {
        library.video(player_id, self.channel(player_id)?.video_id).cloned()
    }

    /// Finds out about a video that isn't in a queue yet. The answer, when
    /// there is one, can be taken once.
    pub fn look_up(&mut self, youtube_id: &str) {
        self.answers.remove(youtube_id);
        match self.sources.get(youtube_id).filter(|source| source.is_fresh()) {
            Some(source) => {
                self.answers.insert(youtube_id.to_owned(), Ok(source.clone()));
            }
            None => self.find(youtube_id),
        }
    }

    pub fn take_answer(&mut self, youtube_id: &str) -> Option<Lookup> {
        self.answers.remove(youtube_id)
    }

    fn find(&mut self, youtube_id: &str) {
        let Some(yt_dlp) = self.yt_dlp.clone() else {
            self.waiting.insert(youtube_id.to_owned());
            return;
        };
        if self.looking_up.insert(youtube_id.to_owned()) {
            let (report, id) = (self.report.clone(), youtube_id.to_owned());
            thread::spawn(move || {
                let source = resolve(&yt_dlp, &id);
                let _ = report.send((id, source));
            });
        }
    }

    /// Keeps everything going. Call it many times per second.
    pub fn tick(&mut self, library: &mut Library) {
        self.even_loudness.store(library.settings.even_loudness, Relaxed);
        self.mixer.master.set(library.settings.master.into());

        while let Ok((id, answer)) = self.found.try_recv() {
            self.looking_up.remove(&id);
            match &answer {
                Ok(source) => {
                    self.sources.insert(id.clone(), source.clone());
                }
                Err(problem) => self.report_problem(&id, problem),
            }
            self.answers.insert(id, answer);
        }

        let mut wanted = Vec::new();
        for channel in &mut self.channels {
            channel.begin_upcoming(
                library,
                &self.sources,
                &self.ffmpeg,
                &self.even_loudness,
                &mut self.mixer,
                &mut wanted,
            );
            channel.switch_when_ready();
            let Some(track) = &mut channel.track else { continue };
            track.advance();
            channel.learn(library, &self.sources);
            channel.follow(library, &mut self.sources, self.trimming == Some(channel.player_id));
        }
        for youtube_id in wanted {
            self.find(&youtube_id);
        }
    }

    fn report_problem(&mut self, youtube_id: &str, problem: &str) {
        for channel in &mut self.channels {
            let waiting = channel.upcoming.as_ref().filter(|upcoming| upcoming.youtube_id == youtube_id);
            match waiting.map(|upcoming| upcoming.when) {
                Some(When::Now) => {
                    channel.upcoming = None;
                    channel.problem = Some(problem.to_owned());
                    channel.track = None;
                    channel.playing = false;
                }
                // Once the current video is over, it is tried again and reported then.
                Some(When::AtEnd) => channel.upcoming = None,
                None => {}
            }
        }
    }
}

impl Channel {
    /// Starts decoding the upcoming video, or says that its stream is wanted.
    fn begin_upcoming(
        &mut self,
        library: &Library,
        sources: &HashMap<String, Source>,
        ffmpeg: &Path,
        even_loudness: &Arc<AtomicBool>,
        mixer: &mut MixerHandle,
        wanted: &mut Vec<String>,
    ) {
        let Some(upcoming) = self.upcoming.as_mut().filter(|upcoming| upcoming.track.is_none()) else {
            return;
        };
        if Instant::now() < upcoming.not_before {
            return;
        }
        let Some(source) = sources.get(&upcoming.youtube_id).filter(|source| source.is_fresh()) else {
            wanted.push(upcoming.youtube_id.clone());
            return;
        };
        let volume = library.video(self.player_id, upcoming.video_id).map_or(0, |video| video.volume);
        let start = Start {
            ffmpeg: ffmpeg.to_owned(),
            at: upcoming.at,
            volume: volume.into(),
            playing: false,
            lufs: library.loudness(&upcoming.youtube_id),
        };
        upcoming.track = Some(Track::new(source, start, even_loudness.clone(), mixer));
    }

    fn switch_when_ready(&mut self) {
        let over = self.track.as_ref().is_none_or(Track::has_ended);
        let ready = |upcoming: &mut Upcoming| {
            upcoming.track.as_ref().is_some_and(Track::is_ready) && (upcoming.when == When::Now || over)
        };
        if let Some(upcoming) = self.upcoming.take_if(ready) {
            self.video_id = upcoming.video_id;
            self.track = upcoming.track;
            self.set_playing(self.playing);
        }
    }

    /// Remembers what only turns out while playing.
    fn learn(&self, library: &mut Library, sources: &HashMap<String, Source>) {
        let (Some(track), Some(video)) = (&self.track, library.video(self.player_id, self.video_id)) else {
            return;
        };
        let (id, youtube_id, known) = (video.id, video.youtube_id.clone(), video.duration_secs);
        if known.is_none()
            && let Some(duration) = sources.get(&youtube_id).and_then(|source| source.duration)
        {
            library.edit_video(self.player_id, id, |video| video.duration_secs = Some(duration));
        }
        let lufs = track.controls.lufs.get();
        // Early on, the measurement still moves a lot.
        if lufs.is_finite() && track.controls.played.load(Relaxed) > 20 * 48_000 {
            library.set_loudness(&youtube_id, lufs);
        }
    }

    /// Prepares what comes next, moves on at the end, and repairs broken streams.
    fn follow(&mut self, library: &Library, sources: &mut HashMap<String, Source>, trimming: bool) {
        let Some(track) = &self.track else { return };
        if self.is_loading() {
            return;
        }
        let Some(player) = library.player(self.player_id) else { return };
        let Some(video) = player.video(self.video_id) else { return };
        let position = track.position();
        let live = sources.get(&video.youtube_id).is_some_and(Source::is_live);
        let end = video.trim.end.or(video.duration_secs).map(f64::from).filter(|_| !live);

        let broken_off = track.has_ended() && end.is_none_or(|end| end - position > BROKEN_OFF_SECS);
        if broken_off {
            self.retries += 1;
            if self.retries > MAX_RETRIES {
                self.problem = Some("The stream keeps breaking off. Check your connection.".into());
                self.track = None;
                self.upcoming = None;
                self.playing = false;
                return;
            }
            // Its link may have expired, so look it up again.
            sources.remove(&video.youtube_id);
            let wait = Duration::from_secs(u64::from(self.retries - 1) * 3);
            self.go_to(video, position, When::Now, wait);
            return;
        }
        if position > f64::from(video.trim.start) + 30.0 {
            self.retries = 0;
        }

        let Some(end) = end else { return };
        let next = || {
            let id =
                if trimming { video.id } else { player.next_after(video.id, random()).unwrap_or(video.id) };
            player.video(id).unwrap_or(video)
        };
        let over = track.has_ended() || position >= end;
        if self.upcoming.is_none() && self.playing && end - position < PREPARE_SECS {
            let next = next();
            self.go_to(next, next.trim.start.into(), When::AtEnd, Duration::ZERO);
        }
        if over && let Some(upcoming) = &mut self.upcoming {
            // From here on it is simply late.
            upcoming.when = When::Now;
            self.video_id = upcoming.video_id;
            self.set_playing(self.playing);
            self.switch_when_ready();
        }
    }
}

/// Between 0 and 1. Only used to shuffle, so the standard library's hasher will do.
fn random() -> f64 {
    static COUNTER: AtomicU64 = AtomicU64::new(0);
    let bits = RandomState::new().hash_one(COUNTER.fetch_add(1, Relaxed));
    (bits >> 11) as f64 / (1u64 << 53) as f64
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{library::NewVideo, mixer};
    use std::{fs, process::Command};

    /// A deck that plays local files instead of YouTube videos.
    struct Bench {
        deck: Deck,
        library: Library,
        player: i64,
    }

    impl Bench {
        /// One player with a queue of these: name, real length and claimed length.
        fn new(videos: &[(&str, u32, Option<u32>)]) -> Self {
            let ffmpeg = crate::tools::find_ffmpeg().expect("the tests need FFmpeg");
            let folder = std::env::temp_dir().join("multiplay-test-videos");
            fs::create_dir_all(&folder).expect("a folder for test videos");
            let mut deck = Deck::new(ffmpeg.clone(), None, mixer::play_silently());
            let mut library = Library::default();
            let mut player = 0;
            for (name, length, claimed) in videos {
                let file = folder.join(format!(
                    "{name}-{length}-{}.mkv",
                    thread::current().name().unwrap_or("x").replace(':', "-")
                ));
                let made = Command::new(&ffmpeg)
                    .args(["-y", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc2=size=320x180:rate=30"])
                    .args([
                        "-f",
                        "lavfi",
                        "-i",
                        "sine=frequency=440:sample_rate=48000",
                        "-t",
                        &length.to_string(),
                    ])
                    .args(["-c:v", "mpeg4", "-c:a", "aac"])
                    .arg(&file)
                    .status();
                assert!(made.is_ok_and(|status| status.success()));
                let source = Source::file(&file.to_string_lossy(), *claimed);
                let video = NewVideo {
                    youtube_id: (*name).into(),
                    title: (*name).into(),
                    trim: Trim::default(),
                    duration_secs: *claimed,
                };
                deck.sources.insert((*name).into(), source);
                if player == 0 {
                    player = library.add_player(None, video);
                } else {
                    library.add_video(player, video);
                }
            }
            deck.open_mix(&library);
            Self { deck, library, player }
        }

        fn channel(&self) -> &Channel {
            self.deck.channel(self.player).expect("the player is on screen")
        }

        fn title(&self) -> String {
            self.deck.current(&self.library, self.player).map(|video| video.title).unwrap_or_default()
        }

        fn video(&self, index: usize) -> i64 {
            self.library.player(self.player).expect("the player exists").videos[index].id
        }

        /// Runs until `done`, or gives up.
        fn until(&mut self, what: &str, done: impl Fn(&Self) -> bool) -> Duration {
            let began = Instant::now();
            while !done(self) {
                assert!(
                    began.elapsed() < Duration::from_secs(15),
                    "waited too long: {what}. {} at {:.1}s, problem: {:?}",
                    self.title(),
                    self.channel().position(),
                    self.channel().problem
                );
                self.deck.tick(&mut self.library);
                thread::sleep(Duration::from_millis(5));
            }
            began.elapsed()
        }

        fn play(&mut self) {
            self.deck.toggle_all();
            self.until("first sound", |bench| bench.channel().position() > 0.2);
        }
    }

    #[test]
    fn opens_paused_with_a_picture() {
        let mut bench = Bench::new(&[("one", 5, Some(5))]);
        bench.until("first picture", |bench| bench.channel().frame().is_some());
        thread::sleep(Duration::from_millis(200));
        assert_eq!(bench.channel().position(), 0.0);
        assert!(!bench.deck.any_playing());
    }

    #[test]
    fn loops_without_a_gap() {
        let mut bench = Bench::new(&[("one", 4, Some(4))]);
        bench.play();
        bench.until("near the end", |bench| bench.channel().position() > 3.8);
        let gap = bench.until("the second round", |bench| {
            let position = bench.channel().position();
            position > 0.1 && position < 1.0 && !bench.channel().is_loading()
        });
        // What was left of the first round, plus the start of the second.
        assert!(gap < Duration::from_millis(600), "{gap:?}");
        assert!(bench.channel().is_playing());
    }

    #[test]
    fn plays_the_queue_and_respects_trims() {
        let mut bench = Bench::new(&[("one", 20, Some(20)), ("two", 20, Some(20))]);
        let (player, two) = (bench.player, bench.video(1));
        bench.deck.set_trim(&mut bench.library, player, Trim { start: 0, end: Some(2) });
        bench.library.edit_video(player, two, |video| video.trim = Trim { start: 5, end: Some(7) });
        bench.library.edit_video(player, two, |video| video.volume = 90);
        bench.play();
        bench.until("the second video", |bench| bench.title() == "two" && !bench.channel().is_loading());
        let position = bench.channel().position();
        assert!((5.0..5.5).contains(&position), "{position}");
        let volume = bench.channel().track().map(|track| track.controls.volume.get());
        assert_eq!(volume, Some(90.0));
        bench.until("the first video again", |bench| bench.title() == "one" && !bench.channel().is_loading());
    }

    #[test]
    fn stays_on_a_video_while_it_is_trimmed() {
        let mut bench = Bench::new(&[("one", 20, Some(20)), ("two", 20, Some(20))]);
        let player = bench.player;
        bench.deck.trimming = Some(player);
        bench.play();
        bench.deck.move_edge(&mut bench.library, player, Edge::Start, 3, true);
        bench.until("the new start", |bench| {
            bench.channel().position() > 3.1 && !bench.channel().is_loading()
        });
        bench.deck.move_edge(&mut bench.library, player, Edge::End, 8, true);
        bench.until("the last three seconds", |bench| {
            bench.channel().position() > 5.1 && !bench.channel().is_loading()
        });
        bench.until("the start again", |bench| {
            bench.channel().position() < 4.0 && !bench.channel().is_loading()
        });
        assert_eq!(bench.title(), "one");
    }

    #[test]
    fn continues_where_a_stream_broke_off() {
        let mut bench = Bench::new(&[("one", 2, Some(60))]);
        bench.play();
        // The file stands in for a stream that ends too early. Once it broke
        // off, the link is looked up again, which here finds a longer file.
        bench.until("the break", |bench| bench.channel().is_loading());
        let at = bench.channel().position();
        assert!((1.5..2.5).contains(&at), "{at}");
        assert!(bench.channel().is_playing());
        let longer = Bench::new(&[("longer", 10, Some(60))]);
        bench.deck.sources.insert("one".into(), longer.deck.sources["longer"].clone());
        bench.until("more", |bench| !bench.channel().is_loading() && bench.channel().position() > at + 0.5);
    }

    #[test]
    fn combined_streams_play_picture_and_sound() {
        let mut bench = Bench::new(&[("live", 6, None)]);
        bench.play();
        bench.until("three seconds", |bench| bench.channel().position() > 3.0);
        let track = bench.channel().track().expect("it is playing");
        assert!(track.lag().abs() < 0.1, "{}", track.lag());
        assert_eq!(track.controls.starved.load(Relaxed), 0);
    }

    #[test]
    fn waits_for_yt_dlp_and_gives_up_with_it() {
        let mut bench = Bench::new(&[("one", 5, Some(5))]);
        bench.deck.sources.clear();
        bench.deck.tick(&mut bench.library);
        assert!(bench.deck.needs_yt_dlp() && bench.channel().is_loading());
        bench.deck.give_up_waiting();
        bench.until("the problem", |bench| bench.channel().problem.is_some());
        assert!(!bench.deck.needs_yt_dlp());
        // Trying again asks for it again.
        let player = bench.player;
        bench.deck.retry(&bench.library, player);
        bench.deck.tick(&mut bench.library);
        assert!(bench.deck.needs_yt_dlp() && bench.channel().problem.is_none());
    }

    #[test]
    fn removing_the_current_video_moves_on() {
        let mut bench = Bench::new(&[("one", 20, Some(20)), ("two", 20, Some(20))]);
        let (player, one, two) = (bench.player, bench.video(0), bench.video(1));
        bench.play();
        bench.deck.delete_video(&mut bench.library, player, one);
        bench.until("the other video", |bench| bench.title() == "two" && !bench.channel().is_loading());
        assert!(bench.channel().is_playing());
        bench.deck.delete_video(&mut bench.library, player, two);
        assert!(bench.deck.channel(player).is_none());
    }
}
