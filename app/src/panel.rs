//! The flyout's content: what it shows, how it is laid out and drawn, and which control is where.
//! Sizes are in layout units (1/96 inch); the window scales them to the monitor.
//!
//! Layout (the approved design, flyout C): a 48-unit header, then the playlists (or a playlist's
//! songs, the search, or Settings), with the player docked at the bottom.

use std::collections::{HashMap, HashSet};
use std::time::Instant;

use windows::Win32::Graphics::Direct2D::Common::D2D_RECT_F;
use windows::Win32::Graphics::Direct2D::ID2D1Bitmap;

use crate::field::{plain, Field};
use crate::gfx::{self, rect, Align, Font, Gfx, Icon, Line, Paint, Rgb, Theme};
use crate::shortcuts::{self, Shortcuts};
use crate::{glass, look};

pub const WIDTH: f32 = 300.0;
const HEADER: f32 = 48.0;
/// Space around the rows of a list.
const INSET: f32 = 6.0;
const ROW: f32 = 40.0;
const SONG_ROW: f32 = 44.0;
/// The line over each group of a search's results.
const HEAD_ROW: f32 = 30.0;
/// A row of Settings: as tall as lets them all fit above its foot.
const SET_ROW: f32 = 31.0;
/// Playlists / Queue, under the header.
const TAB: f32 = 32.0;
/// The fewest characters searched for without Enter.
pub const SEARCH_MIN: usize = 2;
/// How many songs from the user's own playlists show above Spotify's, until all are asked for.
pub const OWN_SHOWN: usize = 3;
/// The docked player's cover.
const COVER: f32 = 36.0;
/// The play button's diameter, and the other controls' square.
const PLAY: f32 = 30.0;
const CTRL: f32 = 28.0;
/// The docked player, top to bottom: a hairline, padding, the song row (the cover's height), the
/// gap to the seek bar, the bar to its times, the times, the gap to the controls, the controls
/// and padding.
const DOCK: f32 = 1.0 + 12.0 + COVER + 14.0 + 6.0 + 13.0 + 4.0 + PLAY + 10.0;
/// The volume pop-up above the player's speaker button.
const POP_W: f32 = 184.0;
const POP_H: f32 = 40.0;
/// The flyout's height on every screen (it doesn't change between them): five and a
/// half playlist rows above the player, so the half row says there is more. The screen may make it
/// shorter.
pub const HEIGHT: f32 = HEADER + 1.0 + INSET + ROW * 5.5 + DOCK;
/// The side margin: text, icons and controls start and end this far in, on every screen; hover
/// fills reach 8 further, to the rows' INSET.
const EDGE: f32 = 14.0;
/// The right margin, where row controls, counts, header buttons and the footer end.
const ROW_END: f32 = WIDTH - EDGE;
/// The column every row starts with: a playlist's cover, a song's number, the back arrow. The text
/// after it starts at the same place on every screen.
const SLOT: f32 = 28.0;
const TEXT_X: f32 = EDGE + SLOT + 10.0;
/// Icons in controls.
const ICON: f32 = 16.0;
/// The button that asks to list Liked Songs.
const ALLOW: &str = "Allow in browser";
const SHORTCUTS: &str = "Shortcuts";
const WAITING: &str = "Waiting for your browser";
/// The search box: its height, and where its text ends (the clear button follows).
const BOX_H: f32 = 30.0;
const BOX_TEXT_END: f32 = ROW_END - ICON / 2.0 - CTRL / 2.0 - 2.0;
/// Corners: covers, tick boxes and swatches; buttons and rows; and what floats above the rest.
const R_SMALL: f32 = 4.0;
const R_CTRL: f32 = 6.0;
const R_POP: f32 = 8.0;
/// The flyout's own corners as a sheet of glass.
const R_SHEET: f32 = 26.0;
/// How far the list fades out under the header and above the player, on glass.
const FADE: f32 = 16.0;
/// The scroll bar: how far in from the right edge it answers the pointer, how wide it is at rest
/// and in use, and the least height that is easy to take hold of.
const BAR_ZONE: f32 = 14.0;
const BAR: f32 = 3.0;
const BAR_HOT: f32 = 8.0;
const BAR_MIN: f32 = 32.0;
/// The scroll step for the wheel and the arrow keys.
pub const STEP: f32 = ROW;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    SignIn,
    Retry,
    /// Stop waiting for the browser sign-in.
    Cancel,
    Toggle,
    Prev,
    Next,
    Shuffle,
    Repeat,
    Seek,
    Volume,
    Mute,
    /// Open or close the volume pop-up.
    VolumeMenu,
    /// Add the song playing to the playlist it followed.
    AddSong,
    /// Open a playlist's songs.
    Playlist(usize),
    /// Pin or unpin a playlist.
    Pin(usize),
    /// Control the Windows media player in this row.
    Player(usize),
    /// Stop controlling another player and return to Aux's own Spotify player.
    Aux,
    /// Show the playlists tab.
    Playlists,
    /// Show the queue tab.
    Queue,
    /// Play this song from the queue.
    QueueItem(usize),
    /// Add the song in this row to the queue.
    QueueTrack(usize),
    /// Add a song found in one of the user's playlists to the queue.
    QueueOwn(usize),
    /// Add the song in this row to a playlist.
    AddTrack(usize),
    /// Add a song found in one of the user's playlists to another playlist.
    AddOwn(usize),
    /// Add the song playing to a chosen playlist.
    AddNow,
    /// The playlist chosen on the add-to-playlist screen.
    Pick(usize),
    /// Like or unlike the song playing.
    Like,
    /// Like or unlike the song in this row.
    LikeTrack(usize),
    /// Like or unlike a song found in one of the user's playlists.
    LikeOwn(usize),
    /// Like or unlike a song in the queue.
    LikeQueue(usize),
    /// Make a new playlist.
    NewPlaylist,
    /// Rename the playlist open.
    Rename,
    /// The box a playlist name is typed in.
    NameBox,
    /// Open recently played songs.
    Recent,
    /// An album a search found.
    AlbumHit(usize),
    /// An artist a search found.
    ArtistHit(usize),
    /// An album on the artist open.
    ArtistAlbum(usize),
    /// Remove the song in this row from the open playlist.
    Remove(usize),
    Back,
    PlayAll,
    ShuffleAll,
    Track(usize),
    /// Play a song a search found in one of the user's own playlists, from that playlist.
    Own(usize),
    /// Show every song found in the user's own playlists.
    AllOwn,
    /// Open the search: for any song, or in the playlist open for one of its songs.
    Search,
    /// The box the search is typed in.
    SearchBox,
    ClearSearch,
    Settings,
    /// Settings: the theme (0 follows Windows, 1 light, 2 dark).
    Theme(u8),
    /// Settings: the accent colour (an index into `gfx::ACCENTS`).
    Accent(usize),
    /// Settings: the background takes its colour from the cover of the song playing.
    CoverColour,
    /// Settings: the flyout is one sheet of glass over the screen behind it.
    Glass,
    /// Settings: show the song's name and artist in the taskbar widget.
    BandText,
    /// Settings: start with Windows.
    Startup,
    /// Settings: media keys.
    MediaKeys,
    /// Settings: opens the user's own keyboard shortcuts.
    Shortcuts,
    /// Waits for the keys of a shortcut (an index into `shortcuts::NAMES`).
    Shortcut(usize),
    /// Leaves the shortcut being recorded without keys.
    ClearShortcut(usize),
    SignOut,
    /// Liked Songs: asks in the browser to let Aux list them.
    AllowLiked,
    /// Settings: the version, which checks for an update (and installs it).
    CheckUpdates,
    Quit,
    /// The list's scroll bar: for the pointer only, the keyboard has the rows.
    ScrollBar,
    /// Opens the song sort menu.
    Sort,
    /// A song sort or Compact/List choice.
    SortPick(u8),
    /// Settings: scroll long names on the taskbar.
    BandScroll,
    /// Settings: Recent or Custom playlist order.
    ListSort(u8),
    /// Settings: uninstall Aux.
    Uninstall,
    /// Opens the device list.
    Devices,
    /// A Spotify device.
    Device(usize),
    /// Opens saved albums.
    Saved,
    /// Saves or unsaves the album open.
    SaveAlbum,
    /// Unfollows or deletes the playlist open.
    DropList,
    /// Opens the album of the song playing.
    DockAlbum,
    /// Opens the artist of the song playing.
    DockArtist,
    /// Saves or unsaves an album a search found.
    SaveAlbumHit(usize),
    /// Follows or unfollows a playlist a search found.
    FollowHit(usize),
}

impl Act {
    pub fn slider(self) -> bool {
        matches!(self, Act::Seek | Act::Volume)
    }

    /// A list row: the arrow keys move between these.
    fn row(self) -> bool {
        matches!(self, Act::Playlist(_) | Act::Track(_) | Act::Own(_) | Act::Player(_) | Act::Pick(_) | Act::Aux | Act::QueueItem(_) | Act::Recent | Act::Saved | Act::AlbumHit(_) | Act::ArtistHit(_) | Act::ArtistAlbum(_) | Act::Device(_))
    }

    /// The control's id for screen readers (MSAA child id): stable while the list changes.
    pub fn child_id(self) -> i32 {
        match self {
            Act::Playlist(i) => 100_000 + i as i32,
            Act::Track(i) => 200_000 + i as i32,
            Act::Own(i) => 300_000 + i as i32,
            Act::Player(i) => 400_000 + i as i32,
            Act::Pin(i) => 500_000 + i as i32,
            Act::AddTrack(i) => 600_000 + i as i32,
            Act::AddOwn(i) => 610_000 + i as i32,
            Act::Pick(i) => 700_000 + i as i32,
            Act::Remove(i) => 800_000 + i as i32,
            Act::QueueItem(i) => 900_000 + i as i32,
            Act::QueueTrack(i) => 910_000 + i as i32,
            Act::QueueOwn(i) => 920_000 + i as i32,
            Act::Theme(i) => 200 + i as i32,
            Act::Accent(i) => 300 + i as i32,
            Act::Shortcut(i) => 400 + i as i32,
            Act::ClearShortcut(i) => 410 + i as i32,
            Act::SignIn => 1,
            Act::Retry => 2,
            Act::Cancel => 3,
            Act::Toggle => 4,
            Act::Prev => 5,
            Act::Next => 6,
            Act::Shuffle => 7,
            Act::Repeat => 8,
            Act::Seek => 9,
            Act::Volume => 10,
            Act::Mute => 11,
            Act::VolumeMenu => 12,
            Act::Back => 13,
            Act::PlayAll => 14,
            Act::ShuffleAll => 15,
            Act::Settings => 16,
            Act::BandText => 17,
            Act::Startup => 18,
            Act::MediaKeys => 19,
            Act::SignOut => 20,
            Act::CheckUpdates => 21,
            Act::Quit => 22,
            Act::AddSong => 23,
            Act::AllowLiked => 24,
            Act::CoverColour => 25,
            Act::Glass => 26,
            Act::Search => 27,
            Act::SearchBox => 28,
            Act::ClearSearch => 29,
            Act::AllOwn => 30,
            Act::Shortcuts => 31,
            Act::AddNow => 32,
            Act::Like => 33,
            Act::Aux => 34,
            Act::Playlists => 35,
            Act::Queue => 36,
            Act::LikeTrack(i) => 930_000 + i as i32,
            Act::LikeOwn(i) => 940_000 + i as i32,
            Act::LikeQueue(i) => 950_000 + i as i32,
            Act::NewPlaylist => 37,
            Act::Rename => 38,
            Act::NameBox => 39,
            Act::Recent => 40,
            Act::AlbumHit(i) => 960_000 + i as i32,
            Act::ArtistHit(i) => 970_000 + i as i32,
            Act::ArtistAlbum(i) => 980_000 + i as i32,
            Act::Sort => 41,
            Act::SortPick(i) => 50 + i as i32,
            Act::BandScroll => 42,
            Act::ListSort(i) => 60 + i as i32,
            Act::Uninstall => 43,
            Act::Devices => 44,
            Act::Device(i) => 990_000 + i as i32,
            Act::Saved => 45,
            Act::SaveAlbum => 46,
            Act::DropList => 47,
            Act::DockAlbum => 48,
            Act::DockArtist => 49,
            Act::SaveAlbumHit(i) => 965_000 + i as i32,
            Act::FollowHit(i) => 975_000 + i as i32,
            // Not one of the controls: the flyout itself.
            Act::ScrollBar => 0,
        }
    }
}

/// What kind of control a screen reader is told it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlKind {
    Button,
    /// One of a set (theme, accent); true when chosen.
    Choice(bool),
    /// A tick box or an on/off button; true when on.
    Toggle(bool),
    Slider,
    /// A box to type in.
    Text,
    /// A button that opens a pop-up; true while it is open.
    Menu(bool),
}

/// A drawn control as a screen reader sees it.
#[derive(Clone, PartialEq)]
pub struct Control {
    pub area: D2D_RECT_F,
    pub action: Act,
    pub name: String,
    pub value: Option<String>,
    pub kind: ControlKind,
}

/// The updater as Settings shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Updates {
    /// This copy doesn't update itself (a debug or portable build).
    Off,
    Idle,
    Checking,
    UpToDate,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    /// The player page is loading.
    Starting,
    SignedOut,
    /// Waiting for the browser sign-in.
    Waiting,
    Connecting,
    Ready,
    /// The player can't run (WebView2 missing, Premium needed, it keeps stopping, …).
    Failed,
}

#[derive(Clone, Debug, Default)]
pub struct Playlist {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub own: bool,
    /// -1 when Spotify didn't say.
    pub count: i64,
    pub img: String,
    /// Spotify's mark for this version of the playlist: another one means its songs changed.
    pub snapshot: String,
}

/// An open Windows media player, as the SMTC engine lists it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Player {
    pub id: String,
    pub name: String,
    pub title: String,
    pub artists: String,
    pub img: String,
    pub paused: bool,
}

impl Player {
    pub fn lines(&self) -> (String, String) {
        let title = if self.title.is_empty() { self.name.clone() } else { self.title.clone() };
        let sub = if self.artists.is_empty() { self.name.clone() } else { format!("{} \u{00B7} {}", self.name, self.artists) };
        (title, sub)
    }
}

/// What the controlled player lets be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Can {
    pub toggle: bool,
    pub prev: bool,
    pub next: bool,
    pub seek: bool,
    pub shuffle: bool,
    pub repeat: bool,
    pub volume: bool,
}

impl Can {
    pub fn all() -> Can {
        Can { toggle: true, prev: true, next: true, seek: true, shuffle: true, repeat: true, volume: true }
    }
}

impl Default for Can {
    fn default() -> Self {
        Can::all()
    }
}

/// Whether a playlist address is the user's Liked Songs, which plays like a playlist but isn't one.
pub fn is_liked(uri: &str) -> bool {
    uri.starts_with("spotify:user:") && uri.ends_with(":collection")
}

/// Whether a search tries a playlist's songs: every playlist, until Spotify refuses one.
pub fn is_listed(pl: &Playlist) -> bool {
    !pl.id.is_empty()
}

fn song_count(n: u64) -> String {
    if n == 1 { "1 song".into() } else { format!("{} songs", thousands(n)) }
}

/// How many songs a search found, in words.
fn songs_found(n: usize) -> String {
    match n {
        0 => NO_SONGS.into(),
        1 => "1 song found".into(),
        _ => format!("{} songs found", thousands(n as u64)),
    }
}

/// How well a song answers a search for `query` (as `plain` gives it), best first; None when a word
/// of it is in neither the name nor the artists.
fn rank(tr: &Track, query: &str) -> Option<u8> {
    let name = plain(&tr.name);
    let artists = plain(&tr.artists);
    if !query.split_whitespace().all(|w| name.contains(w) || artists.contains(w)) {
        return None;
    }
    Some(if name.starts_with(query) { 0 } else if name.contains(query) { 1 } else { 2 })
}

/// What a playlist's screen says in place of songs, when it has none to show.
fn songs_note(pl: &Playlist, tracks: &Tracks) -> Option<String> {
    if tracks.loading || !tracks.ask && tracks.readable && !tracks.items.is_empty() {
        return None;
    }
    let note = match (tracks.ask, tracks.readable) {
        (true, _) => "Spotify needs your OK to show Aux your liked songs. You can play them without it.",
        (_, true) if is_liked(&pl.uri) => "No liked songs yet. Like a song here or in Spotify.",
        (_, true) => "This playlist has no songs.",
        _ => "Spotify doesn’t list the songs of this playlist. You can still play it.",
    };
    Some(tracks.msg.clone().unwrap_or_else(|| note.to_string()))
}

#[derive(Clone, Debug, Default)]
pub struct Track {
    pub name: String,
    pub artists: String,
    pub uri: String,
    pub ms: u64,
    /// Its album's cover, where the list shows one: Liked Songs (a playlist's rows have their
    /// numbers) and the songs a search found.
    pub img: String,
    pub album: String,
    pub added: String,
    pub released: String,
}

/// Spotify's playback queue: the song playing, then what comes next.
#[derive(Clone, Debug, Default)]
pub struct Queue {
    pub now: Option<Track>,
    pub items: Vec<Track>,
    pub loading: bool,
    pub msg: Option<String>,
}

#[derive(Default)]
pub struct Tracks {
    pub items: Vec<Track>,
    pub readable: bool,
    pub loading: bool,
    /// Only the first songs are here, the rest being on their way.
    pub more: bool,
    /// The sign-in may not list them (Liked Songs, before that was asked for): offers to ask.
    pub ask: bool,
    pub msg: Option<String>,
}

/// A song a search found: it plays from its album.
#[derive(Clone, Debug, Default)]
pub struct Found {
    pub track: Track,
    pub album: String,
}

/// An album or artist a search found.
#[derive(Clone, Debug, Default)]
pub struct Hit {
    pub id: String,
    pub uri: String,
    pub name: String,
    pub artists: String,
    pub img: String,
}

/// A song in one of the user's own playlists: the playlist's id and the song's place in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Own {
    pub list: String,
    pub at: usize,
}

/// The search box and what it found: on its own screen any song, and over an open playlist the
/// songs of that one. Kept only while the box is open.
#[derive(Default)]
pub struct Search {
    pub field: Field,
    /// How far the text has moved left to keep the caret in the box.
    shift: f32,
    /// The caret shows now (it blinks).
    pub caret: bool,
    /// The pointer is selecting text.
    pub selecting: bool,
    /// The first half of a character that is typed in two.
    pub high: Option<u16>,
    /// What was last asked for, and the number of that search: answers to others are dropped.
    pub asked: String,
    pub number: u32,
    pub loading: bool,
    pub found: Vec<Found>,
    pub albums: Vec<Hit>,
    pub artists: Vec<Hit>,
    /// Playlists whose names match, and playlists Spotify's search found.
    pub playlists: Vec<Hit>,
    /// Playlist rows whose names match what is typed, by place in the library.
    pub lists: Vec<usize>,
    pub msg: Option<String>,
    /// What the user's own playlists were looked through for, the songs that have it, and whether
    /// all of them show.
    pub looked: String,
    pub own: Vec<Own>,
    pub all: bool,
    /// Over an open playlist: the places of its songs that have what is typed.
    pub hits: Vec<usize>,
}

impl Search {
    /// What to search for.
    pub fn query(&self) -> String {
        self.field.text().trim().to_string()
    }

    /// The text laid out as it is drawn.
    pub fn line(&self, g: &Gfx) -> Option<Line> {
        g.line(self.field.units(), Font::Body, BOX_H)
    }

    /// The place in the text under `x`.
    pub fn at(&self, g: &Gfx, x: f32) -> usize {
        self.line(g).map_or(0, |l| l.at(x - TEXT_X + self.shift))
    }

    /// Drops the results, and the answer to a search on its way.
    pub fn forget(&mut self) {
        self.number += 1;
        self.asked.clear();
        self.loading = false;
        self.msg = None;
        self.looked.clear();
        self.own.clear();
        self.all = false;
        self.found.clear();
        self.albums.clear();
        self.artists.clear();
        self.playlists.clear();
        self.lists.clear();
    }

    /// Drops the text too.
    pub fn end(&mut self) {
        *self = Search { number: self.number + 1, ..Default::default() };
    }

    /// What shows in place of Spotify's songs, when there are none and none are on their way.
    fn note(&self) -> Option<String> {
        if self.msg.is_some() {
            return self.msg.clone();
        }
        (!self.asked.is_empty() && !self.loading && self.found.is_empty() && self.albums.is_empty() && self.artists.is_empty() && self.playlists.is_empty()).then(|| NO_SONGS.to_string())
    }

    /// How many of the user's own songs show.
    fn own_rows(&self) -> usize {
        if self.all { self.own.len() } else { self.own.len().min(OWN_SHOWN) }
    }

    /// Where the results' parts start in the list: the user's own songs, the line over Spotify's
    /// and Spotify's songs.
    fn parts(&self) -> (f32, f32, f32) {
        let own = INSET + HEAD_ROW + self.lists.len() as f32 * ROW;
        let line = own + self.own_rows() as f32 * SONG_ROW;
        (own, line, line + HEAD_ROW)
    }

    /// Where albums and artists start, after Spotify's songs.
    fn more_parts(&self) -> (f32, f32) {
        let songs = self.parts().2 + (self.found.len() as f32 * SONG_ROW).max(if self.found.is_empty() && self.note().is_some() { 56.0 } else { 0.0 });
        let albums = songs + if self.albums.is_empty() { 0.0 } else { HEAD_ROW };
        let artists = albums + self.albums.len() as f32 * SONG_ROW + if self.artists.is_empty() { 0.0 } else { HEAD_ROW };
        let playlists = artists + self.artists.len() as f32 * SONG_ROW + if self.playlists.is_empty() { 0.0 } else { HEAD_ROW };
        let _ = playlists;
        (albums, artists)
    }
}

/// What the search says before anything is typed.
const SEARCH_HINT: &str = "Songs in your playlists, then songs, albums and artists on Spotify.";
const SEARCH_THIS: &str = "Search this playlist";
const SEARCHING: &str = "Searching";
const NO_SONGS: &str = "No songs found.";

#[derive(Clone)]
pub struct Playing {
    pub active: bool,
    pub paused: bool,
    pub pos_ms: f64,
    pub dur_ms: f64,
    /// When `pos_ms` was reported.
    pub at: Instant,
    pub shuffle: bool,
    /// 0 off, 1 the playlist, 2 the song.
    pub repeat: u8,
    pub ctx: String,
    pub name: String,
    pub artists: String,
    pub uri: String,
    /// The playlist's copy of the song when Spotify plays a regional stand-in for it.
    pub from: String,
    pub img: String,
    pub album: String,
    pub album_id: String,
    pub artist: String,
    pub artist_id: String,
}

impl Default for Playing {
    fn default() -> Self {
        Playing {
            active: false,
            paused: true,
            pos_ms: 0.0,
            dur_ms: 0.0,
            at: Instant::now(),
            shuffle: false,
            repeat: 0,
            ctx: String::new(),
            name: String::new(),
            artists: String::new(),
            uri: String::new(),
            from: String::new(),
            img: String::new(),
            album: String::new(),
            album_id: String::new(),
            artist: String::new(),
            artist_id: String::new(),
        }
    }
}

impl Playing {
    pub fn position(&self, now: Instant) -> f64 {
        let run = if self.paused { 0.0 } else { now.saturating_duration_since(self.at).as_secs_f64() * 1000.0 };
        (self.pos_ms + run).clamp(0.0, self.dur_ms.max(0.0))
    }
}

#[derive(Default)]
pub struct Img {
    pub size: u32,
    pub px: Vec<u8>,
    pub bmp: Option<ID2D1Bitmap>,
    /// When fetching it last failed: it is asked for again once `COVER_RETRY` has passed.
    pub failed: Option<Instant>,
}

/// The widest cover asked for, in pixels.
pub const COVER_MAX: u32 = 256;
/// How long a cover whose fetch failed waits before it is asked for again.
const COVER_RETRY: std::time::Duration = std::time::Duration::from_secs(30);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum View {
    Main,
    Playlist(usize),
    Search,
    Settings,
    /// The user's own keyboard shortcuts, opened from Settings.
    Shortcuts,
    /// Choosing a playlist to add a song to.
    Pick,
    /// Songs Spotify will play next.
    Queue,
    /// Naming a new playlist, or renaming the one open.
    Name,
    /// Songs played lately.
    Recent,
    /// Songs of an album opened from search.
    Album,
    /// Albums of an artist opened from search.
    Artist,
    /// Albums saved to the library.
    Saved,
    /// Spotify Connect devices.
    Devices,
}

/// The choices in Settings, as last read or set.
#[derive(Clone, Copy, Debug, Default)]
pub struct Flags {
    pub startup: bool,
    pub keys: bool,
    /// 0 follows Windows, 1 light, 2 dark, 3 black.
    pub theme: u8,
    /// An index into `gfx::ACCENTS`.
    pub accent: usize,
    /// The widget shows the song's name and artist (else only the cover and buttons).
    pub band_text: bool,
    pub cover_colour: bool,
    pub glass: bool,
    /// Long song and artist names scroll on the taskbar.
    pub band_scroll: bool,
}

pub struct Ui {
    pub status: Status,
    pub status_msg: String,
    /// A sign-in is stored, so the player is expected to connect by itself.
    pub remembered: bool,
    pub playlists: Option<Vec<Playlist>>,
    pub playlists_msg: Option<String>,
    /// Other programs Windows is listing as media players.
    pub players: Option<Vec<Player>>,
    /// The Windows player the dock is controlling, when it isn't Aux's own Spotify player.
    pub following: Option<String>,
    /// Aux's own Spotify player, kept while the dock is following another player.
    pub own: Playing,
    /// Playlist ids pinned to the top, in pin order.
    pub pinned: Vec<String>,
    /// The song waiting for a playlist on the Pick screen.
    pub adding_song: Option<Track>,
    /// Where the Pick screen was opened from.
    pub pick_from: View,
    /// Whether the song playing is in Liked Songs; None until Spotify says.
    pub liked: Option<bool>,
    /// Songs known to be in Liked Songs, for the hearts on rows.
    pub liked_uris: HashSet<String>,
    /// The name being typed for a new playlist or a rename.
    pub name: Field,
    /// The playlist a rename is for; none when making a new one.
    pub renaming: Option<String>,
    /// Where the name screen was opened from.
    pub name_from: View,
    /// Recently played songs.
    pub recent: Tracks,
    /// The album or artist list open from search.
    pub opened: Hit,
    pub opened_songs: Tracks,
    pub opened_albums: Vec<Hit>,
    pub saved_albums: Vec<Hit>,
    pub devices: Vec<(String, String, bool)>,
    pub song_sort: u8,
    pub song_desc: bool,
    pub song_compact: bool,
    pub sort_open: bool,
    pub list_sort: u8,
    pub list_order: Vec<String>,
    pub album_saved: bool,
    pub drop_ask: bool,
    pub uninstall_ask: bool,
    /// Where Back from an album or artist returns.
    pub opened_from: View,
    pub artist_from: Option<Hit>,
    /// A song or pin being dragged: the row it started on, and where the pointer is.
    pub row_drag: Option<(Act, f32)>,
    /// What the controlled Windows player can do. All true for Aux's own Spotify player.
    pub can: Can,
    /// The account's Spotify plan as Spotify names it ("premium", "free"), once known.
    pub plan: String,
    pub tracks: HashMap<String, Tracks>,
    pub queue: Queue,
    pub search: Search,
    /// The search box is open over the playlist open, for its songs.
    pub sifting: bool,
    /// Where that playlist was scrolled to before.
    pub songs_scroll: f32,
    pub now: Playing,
    /// The last playlist played (its URI), which songs Spotify adds after it can go into.
    pub home: String,
    /// A song is on its way into a playlist.
    pub adding: bool,
    pub volume: f32,
    pub muted_from: Option<f32>,
    /// The volume pop-up is open.
    pub vol_open: bool,
    /// The scroll bar is held, this far down from its top.
    pub grab: Option<f32>,
    pub view: View,
    pub flags: Flags,
    pub shortcuts: Shortcuts,
    pub scroll: f32,
    /// The list's scroll position, kept while a playlist or Settings is open.
    pub main_scroll: f32,
    /// Where the list is gliding to (wheel and arrow keys), in this view; `scroll` follows it a
    /// frame at a time. None when still.
    goal: Option<(View, f32)>,
    pub hover: Option<Act>,
    pub pressed: Option<Act>,
    /// The control the keyboard is on (Tab, the arrow keys); its ring shows while `keyboard`.
    pub focus: Option<Act>,
    /// The keyboard was used last, so the focus ring shows (a click hides it).
    pub keyboard: bool,
    pub updates: Updates,
    /// A slider being dragged, and its value (0 to 1).
    pub drag: Option<(Act, f32)>,
    /// The sheet of glass the flyout is made of while open, when Settings asks for it: where it was
    /// last pressed, how strongly it glows there, and Windows' transparency effects being off.
    pub sheet: Option<glass::Sheet>,
    pub touched: (f32, f32),
    pub glow: f32,
    pub frosted: bool,
    pub toast: Option<String>,
    /// The browser is asking whether Aux may list Liked Songs.
    pub allowing: bool,
    /// The cover whose colour the background has, and its hue and saturation.
    pub tint: Option<(String, (f32, f32))>,
    pub images: HashMap<String, Img>,
    /// Covers to fetch: (url, pixels).
    pub want: Vec<(String, u32)>,
    /// Device pixels per layout unit.
    pub scale: f32,
    /// The window's height in layout units, set by the window.
    pub viewport: f32,
    hits: Vec<(D2D_RECT_F, Act)>,
    vol_bar: (f32, f32),
    seek_bar: (f32, f32),
    /// The volume pop-up while it shows, and where its own hit areas start in `hits`.
    pop: Option<(D2D_RECT_F, usize)>,
    list_top: f32,
    pub list_height: f32,
    dock_top: Option<f32>,
    /// Where the search box's caret was last drawn, for Windows (an input method's window goes there).
    pub caret_at: Option<(f32, f32)>,
}

impl Ui {
    pub fn new(volume: f32, flags: Flags, remembered: bool) -> Ui {
        Ui {
            status: Status::Starting,
            status_msg: String::new(),
            remembered,
            playlists: None,
            playlists_msg: None,
            players: None,
            following: None,
            own: Playing::default(),
            pinned: crate::store::pinned(),
            adding_song: None,
            pick_from: View::Main,
            liked: None,
            liked_uris: HashSet::new(),
            name: Field::default(),
            renaming: None,
            name_from: View::Main,
            recent: Tracks::default(),
            opened: Hit::default(),
            opened_songs: Tracks::default(),
            opened_albums: Vec::new(),
            saved_albums: Vec::new(),
            devices: Vec::new(),
            song_sort: crate::store::song_sort() as u8,
            song_desc: crate::store::song_desc(),
            song_compact: crate::store::song_compact(),
            sort_open: false,
            list_sort: crate::store::list_sort() as u8,
            list_order: crate::store::list_order(),
            album_saved: false,
            drop_ask: false,
            uninstall_ask: false,
            opened_from: View::Search,
            artist_from: None,
            row_drag: None,
            can: Can::all(),
            plan: String::new(),
            tracks: HashMap::new(),
            queue: Queue::default(),
            search: Search::default(),
            sifting: false,
            songs_scroll: 0.0,
            now: Playing::default(),
            home: String::new(),
            adding: false,
            volume,
            muted_from: None,
            vol_open: false,
            grab: None,
            view: View::Main,
            flags,
            shortcuts: Shortcuts::default(),
            scroll: 0.0,
            main_scroll: 0.0,
            goal: None,
            hover: None,
            pressed: None,
            focus: None,
            keyboard: false,
            updates: Updates::Off,
            drag: None,
            sheet: None,
            touched: (0.0, 0.0),
            glow: 0.0,
            frosted: !crate::store::transparency_on(),
            toast: None,
            allowing: false,
            tint: None,
            images: HashMap::new(),
            want: Vec::new(),
            scale: 1.0,
            viewport: HEIGHT,
            hits: Vec::new(),
            vol_bar: (0.0, 1.0),
            seek_bar: (0.0, 1.0),
            pop: None,
            list_top: HEADER,
            list_height: 0.0,
            dock_top: None,
            caret_at: None,
        }
    }

    /// Whether Settings shows the account row (the plan and Sign out).
    fn account(&self) -> bool {
        self.signed_in() || self.remembered
    }

    pub fn signed_in(&self) -> bool {
        matches!(self.status, Status::Connecting | Status::Ready)
    }

    /// Whether the flyout shows the playlists and the player (rather than the sign-in screen):
    /// signed in, or expected to be (a stored sign-in while the player starts or is offline).
    pub fn library(&self) -> bool {
        self.signed_in()
            || (self.remembered && matches!(self.status, Status::Starting | Status::Failed))
            || self.player_count() > 0
    }

    pub fn player_count(&self) -> usize {
        self.players.as_ref().map_or(0, |p| p.len())
    }

    pub fn player(&self, i: usize) -> Option<&Player> {
        self.players.as_ref().and_then(|p| p.get(i))
    }

    /// Whether the Other players list offers a row back to Aux's own Spotify player.
    pub fn back_to_aux(&self) -> bool {
        self.following_other() && (self.signed_in() || self.remembered)
    }

    /// Height of the players block on the main list, including its heading.
    fn players_block(&self) -> f32 {
        let n = self.player_count() + usize::from(self.back_to_aux());
        if n == 0 { 0.0 } else { HEAD_ROW + n as f32 * SONG_ROW }
    }

    /// A Playlists heading, shown when other players sit above the Spotify library.
    fn playlists_heading(&self) -> f32 {
        if (self.signed_in() || self.remembered) && self.players_block() > 0.0 { HEAD_ROW } else { 0.0 }
    }

    /// Where the Spotify playlists start on the main list.
    fn lists_top(&self) -> f32 {
        INSET + self.players_block() + self.playlists_heading()
    }

    /// Recently played sits under Liked Songs when that row is there.
    fn recent_under_liked(&self) -> bool {
        self.playlist(0).is_some_and(|p| is_liked(&p.uri))
    }

    /// Where playlist `i` is drawn on the main list.
    fn playlist_y(&self, i: usize) -> f32 {
        let extra = if self.signed_in() || self.remembered { ROW * 2.0 } else { 0.0 };
        let shift = if self.recent_under_liked() && i == 0 { 0.0 } else { extra };
        self.lists_top() + shift + i as f32 * ROW
    }

    /// Where the Recently played row is drawn.
    fn recent_y(&self) -> f32 {
        if self.recent_under_liked() { self.lists_top() + ROW } else { self.lists_top() }
    }

    fn saved_y(&self) -> f32 {
        self.recent_y() + ROW
    }

    /// Playlists and Queue, once signed in.
    fn tabs_on(&self) -> bool {
        (self.signed_in() || self.remembered) && matches!(self.view, View::Main | View::Queue)
    }

    /// Whether the other player on the dock can do `a`. Aux's own Spotify player can do all of them.
    fn allows(&self, a: Act) -> bool {
        if !self.following_other() {
            return true;
        }
        match a {
            Act::Toggle => self.can.toggle,
            Act::Prev => self.can.prev,
            Act::Next => self.can.next,
            Act::Seek => self.can.seek,
            Act::Shuffle => self.can.shuffle,
            Act::Repeat => self.can.repeat,
            Act::Volume | Act::Mute | Act::VolumeMenu => self.can.volume,
            _ => true,
        }
    }

    pub fn following_other(&self) -> bool {
        self.following.is_some()
    }

    pub fn is_pinned(&self, id: &str) -> bool {
        self.pinned.iter().any(|p| p == id)
    }

    /// Liked Songs first, then pinned playlists, then the rest: Spotify's order, or the custom one.
    pub fn sort_playlists(&mut self) {
        let Some(lists) = self.playlists.as_mut() else { return };
        let pinned = self.pinned.clone();
        let order = self.list_order.clone();
        let custom = self.list_sort == 1;
        lists.sort_by(|a, b| {
            let rank = |p: &Playlist| {
                if is_liked(&p.uri) {
                    (0usize, 0usize, 0usize)
                } else if let Some(i) = pinned.iter().position(|id| id == &p.id) {
                    (1, i, 0)
                } else if custom {
                    match order.iter().position(|id| id == &p.id) {
                        // A playlist not yet in the custom order sits above it.
                        None => (2, 0, 0),
                        Some(i) => (3, i, 0),
                    }
                } else {
                    (2, 0, 0)
                }
            };
            rank(a).cmp(&rank(b))
        });
    }

    fn playlist_own_open(&self) -> bool {
        match self.view {
            View::Playlist(i) => self.playlist(i).is_some_and(|p| p.own && !is_liked(&p.uri)),
            _ => false,
        }
    }

    /// The songs of the open list in the order shown.
    pub fn song_order(&self) -> Vec<usize> {
        let songs = self.open_songs();
        let mut idx: Vec<usize> = if self.sifted() { self.search.hits.clone() } else { (0..songs.len()).collect() };
        if matches!(self.view, View::Playlist(_) | View::Album | View::Saved) && self.song_sort > 0 {
            let desc = self.song_desc;
            idx.sort_by(|&a, &b| {
                let (Some(x), Some(y)) = (songs.get(a), songs.get(b)) else { return std::cmp::Ordering::Equal };
                let ord = match self.song_sort {
                    1 => x.name.to_lowercase().cmp(&y.name.to_lowercase()),
                    2 => x.artists.to_lowercase().cmp(&y.artists.to_lowercase()),
                    3 => x.album.to_lowercase().cmp(&y.album.to_lowercase()),
                    4 => x.added.cmp(&y.added),
                    5 => x.released.cmp(&y.released),
                    6 => x.ms.cmp(&y.ms),
                    _ => std::cmp::Ordering::Equal,
                };
                if desc { ord.reverse() } else { ord }
            });
        }
        idx
    }

    fn song_h(&self) -> f32 {
        if self.song_compact && matches!(self.view, View::Playlist(_) | View::Album) { 32.0 } else { SONG_ROW }
    }

    /// Playlists the Pick screen offers: the user's own, and Liked Songs.
    pub fn pick_lists(&self) -> Vec<usize> {
        self.playlists
            .iter()
            .flatten()
            .enumerate()
            .filter(|(_, p)| p.own || is_liked(&p.uri))
            .map(|(i, _)| i)
            .collect()
    }

    pub fn hit(&self, x: f32, y: f32) -> Option<Act> {
        let inside = |r: &D2D_RECT_F| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
        // The volume pop-up covers the list: only its own controls answer under it.
        let from = match self.pop {
            Some((r, from)) if inside(&r) => from,
            _ if self.over_bar(x, y) => return Some(Act::ScrollBar),
            _ => 0,
        };
        self.hits[from..].iter().rev().find(|(r, _)| inside(r)).map(|(_, a)| *a)
    }

    /// The controls the keyboard can reach now, in drawing order: only the volume pop-up's own
    /// while it is open.
    fn reachable(&self) -> &[(D2D_RECT_F, Act)] {
        match self.pop {
            Some((_, from)) if self.vol_open => &self.hits[from..],
            _ => &self.hits,
        }
    }

    /// Moves the keyboard focus to the next control (Tab) or the previous one (Shift+Tab),
    /// wrapping round. The list counts once: Tab goes from its row to the next control.
    pub fn move_focus(&mut self, backwards: bool) {
        self.keyboard = true;
        let mut order: Vec<Act> = Vec::new();
        for &(_, a) in self.reachable() {
            // One stop for the list: the focused row, else the first row drawn.
            if a.row() {
                if order.iter().any(|o| o.row()) {
                    continue;
                }
                let here = self.focus.filter(|f| f.row() && self.hits.iter().any(|h| h.1 == *f));
                order.push(here.unwrap_or(a));
            } else {
                order.push(a);
            }
        }
        if order.is_empty() {
            self.focus = None;
            return;
        }
        let at = self.focus.and_then(|f| order.iter().position(|o| *o == f));
        let n = order.len();
        let next = match (at, backwards) {
            (Some(i), false) => (i + 1) % n,
            (Some(i), true) => (i + n - 1) % n,
            (None, false) => 0,
            (None, true) => n - 1,
        };
        self.focus = Some(order[next]);
        self.reveal_focus();
    }

    /// The rows of the list that can be picked, top to bottom.
    fn rows(&self) -> Vec<Act> {
        let playable = |t: &Track| !t.uri.is_empty();
        match self.view {
            View::Main => {
                let n = self.playlists.as_ref().map_or(0, |l| l.len());
                let lists = if self.recent_under_liked() && n > 0 {
                    std::iter::once(Act::Playlist(0)).chain(std::iter::once(Act::Recent)).chain(std::iter::once(Act::Saved)).chain((1..n).map(Act::Playlist)).collect::<Vec<_>>()
                } else if self.signed_in() || self.remembered {
                    std::iter::once(Act::Recent).chain(std::iter::once(Act::Saved)).chain((0..n).map(Act::Playlist)).collect()
                } else {
                    (0..n).map(Act::Playlist).collect()
                };
                self.back_to_aux().then_some(Act::Aux).into_iter()
                    .chain((0..self.player_count()).map(Act::Player))
                    .chain(lists)
                    .collect()
            }
            View::Queue => (0..self.queue.items.len()).filter(|&j| !self.queue.items[j].uri.is_empty()).map(Act::QueueItem).collect(),
            View::Pick => (0..self.pick_lists().len()).map(Act::Pick).collect(),
            View::Playlist(_) => (0..self.song_rows()).map(|r| self.song_at(r)).filter(|&j| self.song(j).is_some_and(|s| playable(s.0))).map(Act::Track).collect(),
            View::Search => {
                let s = &self.search;
                let found = s.found.iter().enumerate().filter(|(_, f)| playable(&f.track));
                s.lists.iter().copied().map(Act::Playlist)
                    .chain((0..s.own_rows()).map(Act::Own))
                    .chain(found.map(|(j, _)| Act::Track(j)))
                    .chain((0..s.albums.len()).map(Act::AlbumHit))
                    .chain((0..s.artists.len()).map(Act::ArtistHit))
                    .chain((0..s.playlists.len()).map(Act::FollowHit))
                    .collect()
            }
            View::Recent => (0..self.recent.items.len()).filter(|&j| playable(&self.recent.items[j])).map(Act::Track).collect(),
            // Saved is listed as albums, not songs.
            View::Album => (0..self.song_rows()).map(|r| self.song_at(r)).filter(|&j| self.song(j).is_some_and(|s| playable(s.0))).map(Act::Track).collect(),
            View::Artist => (0..self.opened_albums.len()).map(Act::ArtistAlbum).collect(),
            View::Saved => (0..self.saved_albums.len()).map(Act::ArtistAlbum).collect(),
            View::Devices => (0..self.devices.len()).map(Act::Device).collect(),
            View::Settings | View::Shortcuts | View::Name => Vec::new(),
        }
    }

    /// Where a row is in the list, and its height.
    fn row_place(&self, a: Act) -> Option<(f32, f32)> {
        let nth = |n: usize| (INSET + n as f32 * SONG_ROW, SONG_ROW);
        match (a, self.view) {
            (Act::Aux, _) => Some((INSET + HEAD_ROW, SONG_ROW)),
            (Act::Player(i), _) => Some((INSET + HEAD_ROW + (i + usize::from(self.back_to_aux())) as f32 * SONG_ROW, SONG_ROW)),
            (Act::Playlist(i), View::Search) => self.search.lists.iter().position(|&j| j == i).map(|n| (INSET + HEAD_ROW + n as f32 * ROW, ROW)),
            (Act::Playlist(i), _) => Some((self.playlist_y(i), ROW)),
            (Act::QueueItem(j), _) => {
                let head = INSET + HEAD_ROW + if self.queue.now.is_some() { HEAD_ROW + SONG_ROW } else { 0.0 };
                Some((head + HEAD_ROW + j as f32 * SONG_ROW, SONG_ROW))
            }
            (Act::Pick(i), _) => Some((INSET + i as f32 * ROW, ROW)),
            (Act::Own(j), _) => Some((self.search.parts().0 + j as f32 * SONG_ROW, SONG_ROW)),
            (Act::Track(j), View::Search) => Some((self.search.parts().2 + j as f32 * SONG_ROW, SONG_ROW)),
            (Act::AlbumHit(j), _) => Some((self.search.more_parts().0 + j as f32 * SONG_ROW, SONG_ROW)),
            (Act::ArtistHit(j), _) => Some((self.search.more_parts().1 + j as f32 * SONG_ROW, SONG_ROW)),
            (Act::FollowHit(j), _) => {
                let (_, artists) = self.search.more_parts();
                let start = artists + self.search.artists.len() as f32 * SONG_ROW + HEAD_ROW;
                Some((start + j as f32 * SONG_ROW, SONG_ROW))
            }
            (Act::Recent, _) => Some((self.recent_y(), ROW)),
            (Act::Saved, _) => Some((self.saved_y(), ROW)),
            (Act::ArtistAlbum(j), _) => Some(nth(j)),
            (Act::Track(j), View::Recent | View::Album) => self.song_order().iter().position(|&h| h == j).map(|n| (INSET + n as f32 * self.song_h(), self.song_h())),
            (Act::Track(j), _) if self.sifted() => self.song_order().iter().position(|&h| h == j).map(|n| (INSET + n as f32 * self.song_h(), self.song_h())),
            (Act::Track(j), _) => self.song_order().iter().position(|&h| h == j).map(|n| (INSET + n as f32 * self.song_h(), self.song_h())),
            _ => None,
        }
    }

    /// Up and Down on a list row: the row above or below (skipping songs that can't play), and
    /// from the first row to the search box. False when the focus isn't on a row.
    pub fn move_row(&mut self, up: bool) -> bool {
        let Some(a) = self.focus.filter(|a| a.row()) else { return false };
        self.keyboard = true;
        let rows = self.rows();
        let next = match rows.iter().position(|r| *r == a) {
            Some(0) if up => self.box_open().then_some(Act::SearchBox),
            Some(i) => rows.get(if up { i - 1 } else { i + 1 }).copied(),
            None => rows.first().copied(),
        };
        if let Some(n) = next {
            self.focus = Some(n);
        }
        self.reveal_focus();
        true
    }

    /// Whether the search box is open: on its own screen, or over the playlist open.
    pub fn box_open(&self) -> bool {
        self.view == View::Search || self.sifting
    }

    /// Whether typing goes to the search box, or to a playlist name.
    pub fn editing(&self) -> bool {
        (self.box_open() && self.focus == Some(Act::SearchBox)) || (self.view == View::Name && self.focus == Some(Act::NameBox))
    }

    /// Whether this song is known to be in Liked Songs.
    pub fn song_liked(&self, uri: &str) -> bool {
        self.liked_uris.contains(uri) || (self.now.uri == uri && self.liked == Some(true))
    }

    /// Whether the playlist open can have its songs dragged into a new order.
    pub fn can_reorder(&self) -> bool {
        match self.view {
            View::Playlist(i) if !self.sifted() && self.song_sort == 0 => self.playlist(i).is_some_and(|p| p.own && !is_liked(&p.uri)),
            _ => false,
        }
    }

    /// Spotify has paused library reading for this wait.
    pub fn library_paused(&self) -> bool {
        self.tracks.values().any(|t| t.msg.as_deref().is_some_and(|m| m.contains("paused library")))
    }

    /// A y in the list that sits on playlist `i`, for Alt+arrows.
    pub fn playlist_drop_y(&self, i: usize) -> f32 {
        self.list_top + self.playlist_y(i) + ROW / 2.0 - self.scroll
    }

    /// The song or pin under `y` in the list, for a drag.
    pub fn drop_row(&self, y: f32) -> Option<Act> {
        let at = y + self.scroll - self.list_top;
        match self.view {
            View::Playlist(_) if self.can_reorder() && self.song_sort == 0 => {
                let h = self.song_h();
                let j = ((at - INSET) / h).floor() as i32;
                (j >= 0 && (j as usize) < self.song_rows()).then_some(Act::Track(self.song_at(j as usize)))
            }
            View::Main => {
                let n = self.playlists.as_ref().map_or(0, |l| l.len());
                (0..n).find(|&i| {
                    let top = self.playlist_y(i);
                    at >= top && at < top + ROW && self.playlist(i).is_some_and(|p| !is_liked(&p.uri))
                }).map(Act::Playlist)
            }
            _ => None,
        }
    }

    /// Down from the search box: the first song found.
    pub fn first_found(&mut self) {
        if let Some(&first) = self.rows().first() {
            self.keyboard = true;
            self.focus = Some(first);
            self.reveal_focus();
        }
    }

    /// Whether the open playlist shows only the songs that have what is typed.
    fn sifted(&self) -> bool {
        self.sifting && !self.search.query().is_empty()
    }

    /// What a search in the playlist open says when none of the songs here has what is typed.
    fn no_hits(&self) -> &'static str {
        let View::Playlist(i) = self.view else { return NO_SONGS };
        let more = self.playlist(i).and_then(|p| self.tracks.get(&p.id)).is_some_and(|t| t.more);
        if more { SEARCHING } else { NO_SONGS }
    }

    /// The songs of the playlist open.
    fn open_songs(&self) -> &[Track] {
        match self.view {
            View::Playlist(i) => self.playlist(i).and_then(|p| self.tracks.get(&p.id)).map_or(&[], |t| &t.items),
            View::Recent => &self.recent.items,
            View::Album => &self.opened_songs.items,
            _ => &[],
        }
    }

    /// How many songs of the playlist open show, and the song in the `row`th place shown.
    fn song_rows(&self) -> usize {
        self.song_order().len()
    }
    fn song_at(&self, row: usize) -> usize {
        self.song_order().get(row).copied().unwrap_or(usize::MAX)
    }

    /// Which places of the playlist open are in view.
    fn songs_in_view(&self) -> std::ops::Range<usize> {
        let h = self.song_h();
        let first = ((self.scroll - INSET) / h).floor().max(0.0) as usize;
        let last = ((self.scroll + self.list_height) / h).ceil() as usize + 1;
        first..last.min(self.song_rows())
    }

    /// Frees the covers that nothing shows any more: all but those of the playlists, the songs found,
    /// the songs in view, the song playing and `last`, the widget's playlist.
    pub fn tidy_art(&mut self, last: &str) {
        let own = self.search.own.iter().take(self.search.own_rows()).filter_map(|o| self.own_song(o)).map(|s| &s.1.img);
        let songs = self.songs_in_view().filter_map(|at| self.open_songs().get(self.song_at(at))).map(|t| &t.img);
        let lists = self.playlists.iter().flatten().map(|p| &p.img);
        let queued = self.queue.items.iter().map(|t| &t.img).chain(self.queue.now.iter().map(|t| &t.img));
        let keep: HashSet<String> = self.search.found.iter().map(|f| &f.track.img).chain(own).chain(songs).chain(lists).chain(queued).cloned().collect();
        self.images.retain(|url, _| *url == self.now.img || url == last || keep.contains(url));
    }

    /// Whether there is anything to search: the library, or songs in the playlist open.
    pub fn searchable(&self) -> bool {
        self.library()
            && match self.view {
                View::Main | View::Search => true,
                View::Playlist(_) => !self.open_songs().is_empty(),
                View::Settings | View::Shortcuts | View::Pick | View::Queue | View::Name | View::Recent | View::Album | View::Artist | View::Saved | View::Devices => false,
            }
    }

    /// The song at `own` and its playlist.
    pub fn own_song(&self, own: &Own) -> Option<(&Playlist, &Track)> {
        let pl = self.playlists.as_ref()?.iter().find(|p| p.id == own.list)?;
        Some((pl, self.tracks.get(&pl.id)?.items.get(own.at)?))
    }

    /// The playlists a search looks through, by their place among all of them, and their songs once
    /// asked for.
    fn own_lists(&self) -> impl Iterator<Item = (usize, &Playlist, Option<&Tracks>)> {
        let lists = self.playlists.iter().flatten().enumerate();
        lists.filter(|(_, p)| is_listed(p) && p.count != 0).map(|(i, p)| (i, p, self.tracks.get(&p.id)))
    }

    /// The next of those whose songs aren't here yet, unless one is on its way: they are asked for
    /// one at a time.
    pub fn next_unread(&self) -> Option<usize> {
        if self.own_lists().any(|(_, _, t)| t.is_some_and(|t| t.loading)) {
            return None;
        }
        if self.tracks.values().any(|t| t.msg.as_deref().is_some_and(|m| m.contains("paused library"))) {
            return None;
        }
        let mut lists: Vec<_> = self.own_lists().collect();
        lists.sort_by_key(|(_, p, _)| u8::from(!(p.own || is_liked(&p.uri))));
        lists.into_iter().find(|(_, _, t)| t.is_none()).map(|(i, _, _)| i)
    }

    /// What the line over the user's own songs says when it isn't how many there are.
    fn own_note(&self) -> &'static str {
        let waiting = self.playlists.is_none() || self.own_lists().any(|(_, _, t)| t.is_none_or(|t| t.loading || t.more));
        if self.library_paused() {
            "Spotify has paused library reading for a while."
        } else if waiting && self.status != Status::Failed {
            SEARCHING
        } else if self.playlists.is_none() {
            "Didn\u{2019}t load"
        } else if self.own_lists().any(|(_, _, t)| t.is_none_or(|t| t.msg.is_some())) {
            "Some didn\u{2019}t load"
        } else if self.search.own.is_empty() {
            "None"
        } else {
            ""
        }
    }

    /// Looks for what is typed in the songs already here: the open playlist's, or all of the user's
    /// own playlists'. Done again when songs arrive, keeping the focus and the place in the list.
    pub fn look(&mut self) {
        let query = plain(&self.search.query());
        if self.sifting {
            self.search.hits = if query.is_empty() {
                Vec::new()
            } else {
                self.open_songs().iter().enumerate().filter(|(_, t)| rank(t, &query).is_some()).map(|(j, _)| j).collect()
            };
            return;
        }
        if self.view != View::Search {
            return;
        }
        // One letter is in every song: it is looked for only once asked for with Enter.
        let few = self.search.query().chars().count() < SEARCH_MIN && self.search.query() != self.search.asked;
        let query = if few { String::new() } else { query };
        self.search.lists = if query.is_empty() {
            Vec::new()
        } else {
            self.playlists.iter().flatten().enumerate().filter(|(_, p)| plain(&p.name).contains(&query)).map(|(i, _)| i).collect()
        };
        let mut own: Vec<(u8, Own)> = Vec::new();
        for (_, pl, tracks) in self.own_lists().filter(|_| !query.is_empty()) {
            let mut seen = HashSet::new();
            for (at, tr) in tracks.map_or(&[][..], |t| &t.items).iter().enumerate() {
                if let Some(rank) = rank(tr, &query).filter(|_| !tr.uri.is_empty()) {
                    if seen.insert(tr.uri.as_str()) {
                        own.push((rank, Own { list: pl.id.clone(), at }));
                    }
                }
            }
        }
        own.sort_by_key(|o| o.0); // keeps the playlists' order within a rank
        let own: Vec<Own> = own.into_iter().map(|o| o.1).collect();
        if query != self.search.looked {
            self.search.all = false;
        } else if own == self.search.own {
            return;
        }
        let rows = self.search.own_rows();
        let focused = match self.focus {
            Some(Act::Own(j)) => self.search.own.get(j).cloned(),
            _ => None,
        };
        self.search.looked = query;
        self.search.own = own;
        if let Some(f) = focused {
            let at = self.search.own.iter().position(|o| *o == f).filter(|&j| j < self.search.own_rows());
            self.focus = Some(at.map_or(Act::SearchBox, Act::Own));
        }
        if self.scroll > 0.0 {
            self.scroll = (self.scroll + (self.search.own_rows() as f32 - rows as f32) * SONG_ROW).max(0.0);
        }
        self.hover = None;
        self.pressed = None;
    }

    /// Spotify's songs in the search were replaced: a press on one is off, and a list scrolled into
    /// them goes back to the top. The user's own songs above stay as they are.
    pub fn spotify_changed(&mut self) {
        if self.scroll > self.search.parts().1 {
            self.scroll_to(0.0);
        }
        self.hover = self.hover.filter(|a| !matches!(a, Act::Track(_)));
        self.pressed = self.pressed.filter(|a| !matches!(a, Act::Track(_)));
    }

    /// Whether the song playing is `tr`, from the playlist `pl`.
    fn plays_from(&self, pl: &Playlist, tr: &Track) -> bool {
        self.now.active && self.now.ctx == pl.uri && !tr.uri.is_empty() && tr.uri == self.now.uri
    }

    /// The song in row `j` of the list open, cloned for actions that outlive the borrow.
    pub fn song_track(&self, j: usize) -> Option<(Track, bool)> {
        self.song(j).map(|(t, p)| (t.clone(), p))
    }

    /// The song in row `j` of the list open, and whether it is the one playing.
    fn song(&self, j: usize) -> Option<(&Track, bool)> {
        let now = &self.now;
        match self.view {
            View::Playlist(p) => {
                let pl = self.playlist(p)?;
                let tr = self.tracks.get(&pl.id)?.items.get(j)?;
                Some((tr, self.plays_from(pl, tr)))
            }
            View::Queue => {
                let tr = self.queue.items.get(j)?;
                Some((tr, self.now.active && !tr.uri.is_empty() && tr.uri == self.now.uri))
            }
            // A song found is that song wherever it plays from, and in the user's region.
            View::Search => {
                let tr = &self.search.found.get(j)?.track;
                Some((tr, now.active && !tr.uri.is_empty() && (tr.uri == now.uri || tr.uri == now.from)))
            }
            View::Recent => {
                let tr = self.recent.items.get(j)?;
                Some((tr, now.active && !tr.uri.is_empty() && tr.uri == now.uri))
            }
            View::Album => {
                let tr = self.opened_songs.items.get(j)?;
                Some((tr, now.active && !tr.uri.is_empty() && tr.uri == now.uri))
            }
            _ => None,
        }
    }

    /// Scrolls the focused list row into view.
    pub fn reveal_focus(&mut self) {
        let Some((y, h)) = self.focus.and_then(|f| self.row_place(f)) else { return };
        // The first row brings what is above it into view too.
        let first = self.rows().first() == self.focus.as_ref();
        let (top, bottom) = (if first { 0.0 } else { y - INSET }, y + h + INSET);
        let at = match self.goal {
            Some((v, g)) if v == self.view => g,
            _ => self.scroll,
        };
        if top < at {
            self.glide_by(top - at);
        } else if bottom > at + self.list_height {
            self.glide_by(bottom - at - self.list_height);
        }
    }

    /// The controls as a screen reader sees them: what each is called, what it is and its value.
    pub fn controls(&self) -> Vec<Control> {
        self.reachable()
            .iter()
            .map(|&(area, action)| {
                let (name, kind, value) = self.describe(action);
                Control { area, action, name, value, kind }
            })
            .collect()
    }

    fn describe(&self, a: Act) -> (String, ControlKind, Option<String>) {
        use ControlKind::*;
        let playing_ctx = |uri: &str| self.now.active && self.now.ctx == uri;
        let s = |x: &str| x.to_string();
        let percent = format!("{}%", (self.volume * 100.0).round());
        match a {
            Act::SignIn => (s("Sign in"), Button, None),
            Act::Retry => (s("Try again"), Button, None),
            Act::Cancel => (s("Cancel sign-in"), Button, None),
            Act::Toggle => (s(if self.now.active && !self.now.paused { "Pause" } else { "Play" }), Button, None),
            Act::Prev => (s("Previous"), Button, None),
            Act::Next => (s("Next"), Button, None),
            Act::Shuffle => (s("Shuffle"), Toggle(self.now.shuffle), None),
            Act::Repeat => (s("Repeat"), Button, Some(s(["Off", "Playlist", "Song"][self.now.repeat.min(2) as usize]))),
            Act::Seek => {
                let pos = self.now.position(Instant::now());
                (s("Position"), Slider, Some(format!("{} of {}", clock(pos), clock(self.now.dur_ms))))
            }
            Act::Volume => (s("Volume"), Slider, Some(percent)),
            Act::Mute => (s("Mute"), Toggle(self.muted_from.is_some()), None),
            Act::VolumeMenu => (s("Volume"), Menu(self.vol_open), Some(percent)),
            Act::AddSong => (format!("Add to {}", self.add_to().map_or("playlist", |p| &p.name)), Button, None),
            Act::AddNow => (s("Add to a playlist"), Button, None),
            Act::Like => (s(if self.liked == Some(true) { "Unlike" } else { "Like" }), Toggle(self.liked == Some(true)), None),
            Act::LikeTrack(j) => {
                let Some((tr, _)) = self.song(j) else { return (s("Like"), Button, None) };
                let on = self.song_liked(&tr.uri);
                (format!("{} {}", if on { "Unlike" } else { "Like" }, tr.name), Toggle(on), None)
            }
            Act::LikeOwn(j) => {
                let Some((_, tr)) = self.search.own.get(j).and_then(|o| self.own_song(o)) else { return (s("Like"), Button, None) };
                let on = self.song_liked(&tr.uri);
                (format!("{} {}", if on { "Unlike" } else { "Like" }, tr.name), Toggle(on), None)
            }
            Act::LikeQueue(j) => {
                let Some(tr) = self.queue.items.get(j) else { return (s("Like"), Button, None) };
                let on = self.song_liked(&tr.uri);
                (format!("{} {}", if on { "Unlike" } else { "Like" }, tr.name), Toggle(on), None)
            }
            Act::NewPlaylist => (s("New playlist"), Button, None),
            Act::Rename => (s("Rename playlist"), Button, None),
            Act::NameBox => (s("Playlist name"), Text, Some(self.name.text())),
            Act::Recent => (s("Recently played"), Button, None),
            Act::AlbumHit(j) => {
                let Some(h) = self.search.albums.get(j) else { return (s("Album"), Button, None) };
                (h.name.clone(), Button, None)
            }
            Act::ArtistHit(j) => {
                let Some(h) = self.search.artists.get(j) else { return (s("Artist"), Button, None) };
                (h.name.clone(), Button, None)
            }
            Act::ArtistAlbum(j) => {
                let albums = if self.view == View::Saved { &self.saved_albums } else { &self.opened_albums };
                let Some(h) = albums.get(j) else { return (s("Album"), Button, None) };
                (h.name.clone(), Button, None)
            }
            Act::Pin(i) => {
                let Some(pl) = self.playlist(i) else { return (s("Pin"), Button, None) };
                (format!("{} {}", if self.is_pinned(&pl.id) { "Unpin" } else { "Pin" }, pl.name), Toggle(self.is_pinned(&pl.id)), None)
            }
            Act::Player(i) => {
                let Some(pl) = self.player(i) else { return (s("Player"), Button, None) };
                let (title, sub) = pl.lines();
                let playing = if self.following.as_deref() == Some(pl.id.as_str()) { ", playing" } else { "" };
                (format!("{title}, {sub}{playing}"), Button, None)
            }
            Act::Aux => (s("Aux, your Spotify playlists"), Button, None),
            Act::Playlists => (s("Playlists"), Toggle(self.view == View::Main), None),
            Act::Queue => (s("Queue"), Toggle(self.view == View::Queue), None),
            Act::QueueItem(j) => {
                let Some(tr) = self.queue.items.get(j) else { return (s("Song"), Button, None) };
                let by = if tr.artists.is_empty() { String::new() } else { format!(" by {}", tr.artists) };
                let playing = if self.now.active && !tr.uri.is_empty() && tr.uri == self.now.uri { ", playing" } else { "" };
                (format!("{}{by}{playing}", tr.name), Button, None)
            }
            Act::QueueTrack(j) => {
                let Some((tr, _)) = self.song(j) else { return (s("Add to queue"), Button, None) };
                (format!("Add {} to queue", tr.name), Button, None)
            }
            Act::QueueOwn(j) => {
                let Some((_, tr)) = self.search.own.get(j).and_then(|o| self.own_song(o)) else { return (s("Add to queue"), Button, None) };
                (format!("Add {} to queue", tr.name), Button, None)
            }
            Act::AddTrack(j) => {
                let Some((tr, _)) = self.song(j) else { return (s("Add to a playlist"), Button, None) };
                (format!("Add {} to a playlist", tr.name), Button, None)
            }
            Act::AddOwn(j) => {
                let Some((_, tr)) = self.search.own.get(j).and_then(|o| self.own_song(o)) else { return (s("Add to a playlist"), Button, None) };
                (format!("Add {} to a playlist", tr.name), Button, None)
            }
            Act::Pick(i) => {
                let Some(&at) = self.pick_lists().get(i) else { return (s("Playlist"), Button, None) };
                let Some(pl) = self.playlist(at) else { return (s("Playlist"), Button, None) };
                (format!("Add to {}", pl.name), Button, None)
            }
            Act::Remove(j) => {
                let Some((tr, _)) = self.song(j) else { return (s("Remove"), Button, None) };
                (format!("Remove {}", tr.name), Button, None)
            }
            Act::Playlist(i) => {
                let Some(pl) = self.playlist(i) else { return (s("Playlist"), Button, None) };
                let mut name = pl.name.clone();
                if pl.count >= 0 {
                    name += &format!(", {}", song_count(pl.count as u64));
                }
                if playing_ctx(&pl.uri) {
                    name += ", playing";
                }
                (name, Button, None)
            }
            Act::Track(j) => {
                let Some((tr, playing)) = self.song(j) else { return (s("Song"), Button, None) };
                let mut name = if tr.artists.is_empty() { tr.name.clone() } else { format!("{} by {}", tr.name, tr.artists) };
                if playing {
                    name += ", playing";
                }
                (name, Button, None)
            }
            Act::Own(j) => {
                let Some((pl, tr)) = self.search.own.get(j).and_then(|o| self.own_song(o)) else { return (s("Song"), Button, None) };
                let by = if tr.artists.is_empty() { String::new() } else { format!(" by {}", tr.artists) };
                let playing = if self.plays_from(pl, tr) { ", playing" } else { "" };
                (format!("{}{by}, in {}{playing}", tr.name, pl.name), Button, None)
            }
            Act::AllOwn => (format!("Show all {} in your playlists", thousands(self.search.own.len() as u64)), Button, None),
            Act::AllowLiked => (s(ALLOW), Button, None),
            Act::Back => (s("Back"), Button, None),
            // Not "Play": the player's own button has that name.
            Act::PlayAll => (s("Play playlist"), Button, None),
            Act::ShuffleAll => (s("Shuffle play"), Button, None),
            Act::Search if self.view != View::Main => (s(SEARCH_THIS), Button, None),
            Act::Search => (s("Search"), Button, None),
            Act::SearchBox => (s(self.search_label()), Text, Some(self.search.field.text())),
            Act::ClearSearch => (s("Clear search"), Button, None),
            Act::Settings => (s("Settings"), Button, None),
            Act::Theme(i) => {
                let name = ["System theme", "Light theme", "Dark theme", "Black theme"][i.min(3) as usize];
                (s(name), Choice(self.flags.theme == i), None)
            }
            Act::Accent(i) => {
                const NAMES: [&str; 6] = ["Purple", "Blue", "Teal", "Green", "Orange", "Pink"];
                (format!("{} accent", NAMES.get(i).unwrap_or(&"Other")), Choice(self.flags.accent == i), None)
            }
            Act::CoverColour => (s("Cover colour"), Toggle(self.flags.cover_colour), None),
            Act::Glass => (s("Glass"), Toggle(self.flags.glass), None),
            Act::BandText => (s("Song title"), Toggle(self.flags.band_text), None),
            Act::Startup => (s("Startup"), Toggle(self.flags.startup), None),
            Act::MediaKeys => (s("Media keys"), Toggle(self.flags.keys), None),
            Act::BandScroll => (s("Scroll titles"), Toggle(self.flags.band_scroll), None),
            Act::ListSort(i) => (s(if i == 0 { "Recent" } else { "Custom" }), Choice(self.list_sort == i), None),
            Act::Uninstall => (s(if self.uninstall_ask { "Confirm uninstall" } else { "Uninstall" }), Button, None),
            Act::Sort => (s("Sort"), Menu(self.sort_open), None),
            Act::SortPick(i) => {
                let name = ["Custom order", "Title", "Artist", "Album", "Recently added", "Release date", "Duration", "Compact", "List"][i.min(8) as usize];
                (s(name), Choice(if i < 7 { self.song_sort == i } else if i == 7 { self.song_compact } else { !self.song_compact }), None)
            }
            Act::Devices => (s("Devices"), Button, None),
            Act::Device(i) => (self.devices.get(i).map(|d| d.0.clone()).unwrap_or_else(|| s("Device")), Button, None),
            Act::Saved => (s("Saved albums"), Button, None),
            Act::SaveAlbum => (s(if self.album_saved { "Unsave album" } else { "Save album" }), Toggle(self.album_saved), None),
            Act::DropList => (s(if self.drop_ask { "Confirm" } else if self.playlist_own_open() { "Delete playlist" } else { "Unfollow playlist" }), Button, None),
            Act::DockAlbum => (format!("Album {}", self.now.album), Button, None),
            Act::DockArtist => (format!("Artist {}", self.now.artist), Button, None),
            Act::SaveAlbumHit(j) => {
                let name = self.search.albums.get(j).map(|h| h.name.as_str()).unwrap_or("album");
                (format!("Save {name}"), Button, None)
            }
            Act::FollowHit(j) => {
                let name = self.search.playlists.get(j).map(|h| h.name.as_str()).unwrap_or("playlist");
                (format!("Follow {name}"), Button, None)
            }
            Act::Shortcuts => (s(SHORTCUTS), Button, None),
            Act::Shortcut(i) => {
                let unavailable = if self.shortcuts.refused(i) { ", unavailable" } else { "" };
                (s(shortcuts::NAMES[i]), Button, Some(self.shortcuts.shown(i) + unavailable))
            }
            Act::ClearShortcut(i) => (format!("Clear {}", shortcuts::NAMES[i].to_lowercase()), Button, None),
            Act::SignOut => (s("Sign out"), Button, None),
            Act::CheckUpdates => {
                let v = env!("CARGO_PKG_VERSION");
                let state = if self.updates == Updates::UpToDate { ", up to date" } else { "" };
                (format!("Version {v}{state}. Check for updates"), Button, None)
            }
            Act::Quit => (s("Quit"), Button, None),
            Act::ScrollBar => (s("Scroll bar"), Slider, None),
        }
    }

    /// What the search box is for.
    fn search_label(&self) -> &'static str {
        if self.sifting { SEARCH_THIS } else { "Search songs" }
    }

    /// What the flyout is called for a screen reader.
    pub fn accessible_name(&self) -> &'static str {
        match self.view {
            View::Settings => "Aux settings",
            View::Shortcuts => "Aux keyboard shortcuts",
            View::Pick => "Add to a playlist",
            View::Playlist(_) => "Aux playlist",
            View::Search => "Aux search",
            View::Queue => "Aux queue",
            View::Name => "Playlist name",
            View::Recent => "Recently played",
            View::Album => "Aux album",
            View::Artist => "Aux artist",
            View::Saved => "Saved albums",
            View::Devices => "Devices",
            View::Main => "Aux",
        }
    }

    /// The status a screen reader can read out: what is wrong, or what is happening.
    pub fn accessible_status(&self) -> Option<String> {
        if let Some(t) = &self.toast {
            return Some(t.clone());
        }
        if self.view == View::Shortcuts {
            return Some(self.shortcuts.note().0);
        }
        match self.status {
            // The list's own note when the playlists couldn't load: it is all that is shown.
            Status::Ready if self.playlists.is_none() => self.playlists_msg.clone(),
            Status::Ready => match self.view {
                View::Playlist(_) if self.sifted() && self.search.hits.is_empty() => Some(self.no_hits().into()),
                View::Playlist(_) if self.sifted() => Some(songs_found(self.search.hits.len())),
                View::Playlist(i) => self.playlist(i).and_then(|pl| {
                    let tracks = self.tracks.get(&pl.id)?;
                    if tracks.ask && self.allowing { Some(WAITING.into()) } else { songs_note(pl, tracks) }
                }),
                View::Search if self.search.looked.is_empty() && self.library_paused() => Some("Spotify has paused library reading for a while.".into()),
                View::Search if self.search.looked.is_empty() => Some(SEARCH_HINT.into()),
                View::Search if self.search.loading || self.search.asked.is_empty() => Some(SEARCHING.into()),
                View::Search => {
                    let spotify = self.search.note().unwrap_or_else(|| songs_found(self.search.found.len()));
                    let own = self.search.own.len();
                    let pause = self.library_paused().then_some("Spotify has paused library reading for a while. ");
                    Some(if own == 0 {
                        format!("{}{spotify}", pause.unwrap_or(""))
                    } else {
                        format!("{own} in your playlists. {}{spotify}", pause.unwrap_or(""))
                    })
                }
                _ => None,
            },
            Status::Connecting => Some("Connecting".into()),
            Status::Waiting => Some("Finish in your browser".into()),
            Status::Starting => Some("Starting".into()),
            Status::SignedOut | Status::Failed if !self.status_msg.is_empty() => Some(self.status_msg.clone()),
            Status::SignedOut => Some("Signed out".into()),
            Status::Failed => Some("The player can\u{2019}t start".into()),
        }
    }

    /// Whether (x, y) is outside the volume pop-up and its speaker button, so a click there
    /// closes it.
    pub fn off_volume_menu(&self, x: f32, y: f32) -> bool {
        let over = self.pop.is_some_and(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
        !over && self.hit(x, y) != Some(Act::VolumeMenu)
    }

    /// Whether (x, y) is over the docked player or its volume pop-up (where the wheel sets the
    /// volume).
    pub fn in_dock(&self, x: f32, y: f32) -> bool {
        let over_pop = self.pop.is_some_and(|(r, _)| x >= r.left && x < r.right && y >= r.top && y < r.bottom);
        over_pop || self.dock_top.is_some_and(|d| y >= d)
    }

    /// A slider's value at x.
    pub fn slider_value(&self, a: Act, x: f32) -> f32 {
        let (x0, x1) = if a == Act::Seek { self.seek_bar } else { self.vol_bar };
        ((x - x0) / (x1 - x0).max(1.0)).clamp(0.0, 1.0)
    }

    /// Puts the list at `y`, ending any glide.
    pub fn scroll_to(&mut self, y: f32) {
        self.scroll = y.clamp(0.0, self.max_scroll());
        self.goal = None;
    }

    /// The scroll bar's top and height, when the list is longer than its space.
    fn bar(&self) -> Option<(f32, f32)> {
        let (content, over) = (self.content_height(), self.max_scroll());
        if over <= 0.5 || self.list_height < BAR_MIN * 2.0 {
            return None;
        }
        let track = self.list_height - 6.0;
        let h = (track * self.list_height / content).max(BAR_MIN);
        Some((self.list_top + 3.0 + (track - h) * (self.scroll / over).clamp(0.0, 1.0), h))
    }

    fn over_bar(&self, x: f32, y: f32) -> bool {
        (WIDTH - BAR_ZONE..WIDTH).contains(&x) && y >= self.list_top && y < self.list_top + self.list_height && self.bar().is_some()
    }

    /// Takes hold of the scroll bar at `y`. Pressed beside it, it comes to the pointer first.
    pub fn grab_bar(&mut self, y: f32) {
        let Some((top, h)) = self.bar() else { return };
        self.grab = Some(if y >= top && y < top + h { y - top } else { h / 2.0 });
        self.drag_bar(y);
    }

    /// Moves the list with the scroll bar held, the pointer now at `y`.
    pub fn drag_bar(&mut self, y: f32) {
        let (Some(grab), Some((_, h))) = (self.grab, self.bar()) else { return };
        let room = (self.list_height - 6.0 - h).max(1.0);
        self.scroll_to((y - grab - self.list_top - 3.0) / room * self.max_scroll());
    }

    /// Keeps the list's position within its content. It leaves a glide going: this runs every
    /// frame, and ending the glide here stopped each wheel notch after one frame's step.
    fn keep_in_range(&mut self) {
        self.scroll = self.scroll.clamp(0.0, self.max_scroll());
    }

    fn max_scroll(&self) -> f32 {
        (self.content_height() - self.list_height).max(0.0)
    }

    /// Starts (or extends) a glide of the list by `dy`.
    pub fn glide_by(&mut self, dy: f32) {
        let from = match self.goal {
            Some((v, g)) if v == self.view => g,
            _ => self.scroll,
        };
        self.goal = Some((self.view, (from + dy).clamp(0.0, self.max_scroll())));
    }

    /// Whether the list is still gliding in this view.
    pub fn gliding(&self) -> bool {
        self.goal.is_some_and(|(v, _)| v == self.view)
    }

    /// Puts the list where it was gliding to, for when Windows' animations are off.
    pub fn glide_end(&mut self) {
        if let Some((_, g)) = self.goal.take_if(|(v, _)| *v == self.view) {
            self.scroll = g;
        }
    }

    /// Moves the list one frame (`dt` seconds) toward where it is gliding. Returns true while it
    /// is still moving.
    pub fn glide_step(&mut self, dt: f32) -> bool {
        let Some((v, g)) = self.goal else { return false };
        if v != self.view {
            self.goal = None;
            return false;
        }
        let g = g.clamp(0.0, self.max_scroll());
        let d = g - self.scroll;
        if d.abs() < 0.5 {
            self.scroll = g;
            self.goal = None;
            return false;
        }
        // Eases out: about 90% of the way in 110 ms, whatever the frame rate.
        self.scroll += d * (1.0 - (-dt / 0.048).exp());
        true
    }

    /// Moves the light under a press one frame (`dt` seconds) on. Returns true while it is changing.
    pub fn glow_step(&mut self, dt: f32) -> bool {
        if self.sheet.is_none() {
            return false;
        }
        let on = self.drag.is_some() || self.pressed.is_some_and(|a| self.held(a));
        self.glow = if on { (self.glow + dt / 0.09).min(1.0) } else { (self.glow - dt / 0.4).max(0.0) };
        self.glow != f32::from(u8::from(on))
    }

    fn content_height(&self) -> f32 {
        match self.view {
            View::Main => {
                let lists = self.playlists.as_ref().map_or(0.0, |p| p.len() as f32 * ROW);
                let recent = if self.signed_in() || self.remembered { ROW * 2.0 } else { 0.0 };
                let sign = if !self.signed_in() && !self.remembered { ROW } else { 0.0 };
                self.players_block() + self.playlists_heading() + recent + lists + sign + INSET * 2.0
            }
            View::Pick => self.pick_lists().len() as f32 * ROW + INSET * 2.0,
            View::Playlist(_) if self.sifted() && self.search.hits.is_empty() => 0.0,
            View::Playlist(i) => self.song_rows() as f32 * self.song_h() + INSET * 2.0 + if self.playlist(i).is_some_and(|p| is_liked(&p.uri)) { 0.0 } else { ROW },
            View::Queue if self.queue.items.is_empty() => HEAD_ROW + 56.0 + if self.queue.now.is_some() { HEAD_ROW + SONG_ROW } else { 0.0 },
            View::Queue => HEAD_ROW + self.queue.items.len() as f32 * SONG_ROW + INSET * 2.0 + if self.queue.now.is_some() { HEAD_ROW + SONG_ROW } else { 0.0 },
            View::Search if self.search.looked.is_empty() => 0.0,
            // With nothing of Spotify's yet, room for the note.
            View::Search => {
                let (_, artists) = self.search.more_parts();
                let playlists = if self.search.playlists.is_empty() { 0.0 } else { HEAD_ROW + self.search.playlists.len() as f32 * SONG_ROW };
                artists + self.search.artists.len() as f32 * SONG_ROW + playlists + INSET
            }
            View::Recent => self.recent.items.len() as f32 * SONG_ROW + INSET * 2.0,
            View::Album => self.song_rows() as f32 * self.song_h() + INSET * 2.0,
            View::Artist => self.opened_albums.len() as f32 * SONG_ROW + INSET * 2.0,
            View::Saved => self.saved_albums.len() as f32 * SONG_ROW + INSET * 2.0,
            View::Devices => self.devices.len() as f32 * ROW + INSET * 2.0,
            View::Settings => 16.0 * SET_ROW + INSET * 6.0 + HEADER,
            View::Shortcuts | View::Name => 0.0,
        }
    }

    pub fn playlist(&self, i: usize) -> Option<&Playlist> {
        self.playlists.as_ref().and_then(|p| p.get(i))
    }

    /// The user's own playlist the song playing came from or after. When a playlist ends Spotify
    /// goes on with songs of its choosing, at first still naming the playlist and later not.
    pub fn source(&self) -> Option<usize> {
        let l = self.playlists.as_ref().filter(|_| self.now.active)?;
        let at = |uri: &str| l.iter().position(|p| p.uri == uri);
        at(if self.now.ctx.is_empty() { &self.home } else { &self.now.ctx }).filter(|&i| l[i].own)
    }

    /// Whether the song playing is in a playlist; None until its songs are loaded.
    pub fn plays_in(&self, pl: &Playlist) -> Option<bool> {
        let n = &self.now;
        let songs = self.tracks.get(&pl.id).filter(|t| t.readable && !t.loading)?;
        // The same song from another album counts as being there.
        let same = |t: &Track| t.uri == n.uri || (!n.from.is_empty() && t.uri == n.from) || (t.name == n.name && t.artists == n.artists);
        Some(songs.items.iter().any(same))
    }

    /// The playlist the song playing can be added to: its `source`, when the song isn't in it.
    pub fn add_to(&self) -> Option<&Playlist> {
        let pl = self.source().filter(|_| self.now.uri.starts_with("spotify:track:")).and_then(|i| self.playlist(i))?;
        (self.plays_in(pl) == Some(false)).then_some(pl)
    }

    pub fn drop_bitmaps(&mut self) {
        for i in self.images.values_mut() {
            i.bmp = None;
        }
        if let Some(s) = &mut self.sheet {
            s.drop_bitmap();
        }
    }

    /// Forgets covers and song lists that were asked for but not delivered (the player page
    /// stopped), so they are asked for again.
    pub fn forget_pending(&mut self) {
        self.images.retain(|_, i| !i.px.is_empty());
        self.tracks.retain(|_, t| !t.loading && !t.more);
        if self.search.loading {
            self.search.loading = false;
            self.search.number += 1;
            self.search.msg = Some("Couldn\u{2019}t search. Press Enter to try again.".into());
        }
    }

    /// Asks for url at px pixels unless it is already here or on its way (the taskbar widget).
    pub fn request_cover(&mut self, url: &str, px: u32) {
        let retry = self.images.get(url).is_some_and(|i| i.failed.is_some_and(|t| t.elapsed() > COVER_RETRY));
        if !url.is_empty() && (retry || !self.images.contains_key(url)) {
            self.images.insert(url.to_string(), Img::default());
            self.want.push((url.to_string(), px.clamp(16, COVER_MAX)));
        }
    }

    /// The cover for `url` drawn `dip` units wide, once it has arrived.
    fn image(&mut self, p: &Paint, url: &str, dip: f32) -> Option<ID2D1Bitmap> {
        if url.is_empty() {
            return None;
        }
        // Dragging the scroll bar passes too many songs to fetch a cover for each: once it is let go.
        if self.grab.is_none() {
            self.request_cover(url, (dip * self.scale).ceil() as u32);
        }
        let i = self.images.get_mut(url)?;
        if i.bmp.is_none() && !i.px.is_empty() {
            i.bmp = gfx::bitmap(p.rt, i.size, &i.px);
        }
        i.bmp.clone()
    }

    fn add(&mut self, r: D2D_RECT_F, a: Act) {
        self.hits.push((r, a));
    }

    fn hot(&self, a: Act) -> bool {
        self.hover == Some(a) || self.drag.is_some_and(|d| d.0 == a)
    }

    /// Under the pointer with the button down: letting go here does it.
    fn held(&self, a: Act) -> bool {
        self.pressed == Some(a) && self.hover == Some(a)
    }

    /// The hover or pressed fill of `a`, if it is either.
    fn wash(&self, p: &Paint, t: &Theme, r: D2D_RECT_F, a: Act) {
        if self.hot(a) {
            wash(p, t, r, self.held(a));
        }
    }

    /// The fill of a solid button on `under`: the text colour, fading towards it under the
    /// pointer and further while pressed.
    fn solid(&self, t: &Theme, under: Rgb, a: Act) -> Rgb {
        t.text.mix(under, if self.held(a) { 0.3 } else if self.hot(a) { 0.15 } else { 0.0 })
    }

    /// A square icon button: its hover fill (when enabled) and its hit area.
    fn button(&mut self, p: &Paint, t: &Theme, r: D2D_RECT_F, a: Act, enabled: bool) {
        if enabled {
            self.wash(p, t, r, a);
            self.add(r, a);
        }
    }

    /// An outlined text button (Retry, Sign out, Cancel), `r` tall as given.
    fn outlined(&mut self, p: &Paint, t: &Theme, r: D2D_RECT_F, label: &str, font: Font, a: Act) {
        self.wash(p, t, r, a);
        p.outline(r, R_CTRL, t.edge.mix(t.text, 0.12), (t.solid * 1.5).min(1.0), 1.0);
        p.text(label, font, r, t.text, Align::Center, true);
        self.add(r, a);
    }

    /// The width of a small outlined button for `label`.
    fn outlined_w(p: &Paint, label: &str) -> f32 {
        p.g.measure(label, Font::Label, 100.0).0.ceil() + 24.0
    }

    /// The hue and saturation the background takes from the cover playing. The colour before stays
    /// until the next song's cover is here, so changing song doesn't flash the plain background.
    fn cover_tint(&mut self) -> Option<(f32, f32)> {
        if !self.flags.cover_colour || !self.now.active {
            self.tint = None;
        } else if self.tint.as_ref().is_none_or(|(url, _)| *url != self.now.img) {
            match self.images.get(&self.now.img) {
                Some(i) if !i.px.is_empty() => self.tint = Some((self.now.img.clone(), look::cover_tint(&i.px))),
                Some(i) if i.failed.is_some() => self.tint = None,
                _ => {}
            }
        }
        self.tint.as_ref().map(|t| t.1)
    }

    pub fn render(&mut self, p: &Paint, t: &Theme, now: Instant) {
        let tint = self.cover_tint();
        let own = tint.map(|c| look::tinted(t, c));
        let t = own.as_ref().unwrap_or(t);
        let clear = Self::on_glass(t);
        let t = if self.glass_sheet(p, t) {
            &clear
        } else {
            if let Some(c) = tint {
                let (top, bottom) = look::backdrop(t.dark, c);
                look::gradient(p, rect(0.0, 0.0, WIDTH, self.viewport), top, bottom);
            }
            t
        };
        self.hits.clear();
        self.dock_top = None;
        self.caret_at = None;
        self.pop = None;
        let lib = self.library();
        if let View::Playlist(i) = self.view {
            if !lib || self.playlist(i).is_none() {
                self.view = View::Main;
                self.sifting = false;
            }
        }
        if (self.view == View::Search || self.view == View::Queue) && !lib {
            self.view = View::Main;
        }
        if self.view == View::Pick && self.adding_song.is_none() {
            self.view = self.pick_from;
        }
        let top = HEADER + 1.0;
        let bottom = self.viewport;
        match self.view {
            View::Name => {
                self.header_back(p, t, if self.renaming.is_some() { "Rename" } else { "New playlist" });
                self.header_line(p, t);
                self.name_screen(p, t, top);
            }
            View::Settings => {
                self.header_back(p, t, "Settings");
                self.header_line(p, t);
                self.settings(p, t, top, bottom);
            }
            View::Shortcuts => {
                self.header_back(p, t, SHORTCUTS);
                self.header_line(p, t);
                self.shortcut_rows(p, t, top);
            }
            View::Pick => {
                self.header_back(p, t, "Add to a playlist");
                self.header_line(p, t);
                self.pick(p, t, top, bottom);
            }
            _ if !lib => {
                // The screen itself says what is happening, so the header has no status.
                let signing_in = matches!(self.status, Status::SignedOut | Status::Waiting);
                self.header_main(p, t, if signing_in { "Sign in" } else { "Aux" }, false);
                self.header_line(p, t);
                self.signin(p, t, top, bottom);
            }
            view => {
                let dock = (bottom - DOCK).max(top);
                match view {
                    View::Playlist(i) if !self.sifting => self.header_songs(p, t, i),
                    View::Playlist(_) => self.header_search(p, t),
                    View::Search => self.header_search(p, t),
                    View::Recent => self.header_back(p, t, "Recently played"),
                    View::Album => self.header_album(p, t),
                    View::Artist | View::Saved | View::Devices => {
                        let title = match view {
                            View::Saved => "Saved albums".to_string(),
                            View::Devices => "Devices".to_string(),
                            _ if self.opened.name.is_empty() => "Artist".to_string(),
                            _ => self.opened.name.clone(),
                        };
                        self.header_back(p, t, &title);
                    }
                    _ => self.header_main(p, t, if view == View::Queue { "Queue" } else if self.signed_in() || self.remembered { "Playlists" } else { "Other players" }, true),
                }
                self.header_line(p, t);
                let mut list_top = top;
                if self.status == Status::Failed {
                    list_top += INSET + self.banner(p, t, top);
                }
                if self.tabs_on() {
                    self.tabs(p, t, list_top);
                    list_top += TAB;
                }
                match view {
                    View::Playlist(i) => self.songs(p, t, i, list_top, dock),
                    View::Search => self.found(p, t, list_top, dock),
                    View::Queue => self.queue_list(p, t, list_top, dock),
                    View::Recent => self.song_list(p, t, list_top, dock, self.recent.loading, self.recent.msg.clone()),
                    View::Album => self.song_list(p, t, list_top, dock, self.opened_songs.loading, self.opened_songs.msg.clone()),
                    View::Artist => self.album_list(p, t, list_top, dock),
                    View::Saved => self.saved_list(p, t, list_top, dock),
                    View::Devices => self.device_list(p, t, list_top, dock),
                    _ => self.list(p, t, list_top, dock),
                }
                self.dock(p, t, dock, now);
                self.dock_top = Some(dock);
                if self.vol_open {
                    self.volume_menu(p, t, dock);
                }
                if self.sort_open {
                    self.sort_menu(p, t);
                }
            }
        }
        if self.dock_top.is_none() {
            self.vol_open = false;
        }
        self.focus_ring(p, t);
        if let Some(msg) = self.toast.clone() {
            let (w, _) = p.g.measure(&msg, Font::Small, 1000.0);
            let w = (w.ceil() + 24.0).min(WIDTH - INSET * 2.0);
            let y = self.dock_top.unwrap_or(self.viewport) - INSET - 36.0;
            let r = rect(((WIDTH - w) / 2.0).round(), y, w, 36.0);
            self.popover(p, t, r);
            p.text(&msg, Font::Small, rect(r.left + 11.0, r.top, w - 22.0, 36.0), t.text, Align::Center, true);
        }
    }

    /// Draws the sheet of glass and the light under a press, if the flyout is made of it.
    fn glass_sheet(&mut self, p: &Paint, t: &Theme) -> bool {
        let g = self.glass(t, R_SHEET);
        let Some(sheet) = &mut self.sheet else { return false };
        if sheet.draw(p, &g).is_err() {
            self.sheet = None;
            return false;
        }
        if self.glow > 0.0 {
            let a = self.glow * if t.dark { 0.10 } else { 0.45 };
            p.light(rect(0.0, 0.0, WIDTH, self.viewport), R_SHEET, self.touched, 110.0, a);
        }
        true
    }

    /// The line under the header; on glass the list fades out there instead.
    fn header_line(&self, p: &Paint, t: &Theme) {
        if self.sheet.is_none() {
            p.fill(rect(0.0, HEADER, WIDTH, 1.0), 0.0, t.line, t.solid);
        }
    }

    /// The surface of the bar at the foot, from `y` down: on glass only a line inside the margins.
    fn foot(&self, p: &Paint, t: &Theme, y: f32) {
        if self.sheet.is_some() {
            p.fill(rect(EDGE, y, WIDTH - EDGE * 2.0, 1.0), 0.0, t.line, t.solid);
        } else {
            p.fill(rect(0.0, y, WIDTH, self.viewport - y), 0.0, t.dock, 1.0);
            p.fill(rect(0.0, y, WIDTH, 1.0), 0.0, t.line, 1.0);
        }
    }

    /// The keyboard focus: a ring in the text colour just outside the control, round for the
    /// round ones. Shown only while the keyboard is in use, and only for a control drawn now.
    fn focus_ring(&self, p: &Paint, t: &Theme) {
        if !self.keyboard {
            return;
        }
        // The search box has its caret instead.
        let Some(f) = self.focus.filter(|f| *f != Act::SearchBox) else { return };
        let Some(&(r, _)) = self.reachable().iter().find(|h| h.1 == f) else { return };
        let r = D2D_RECT_F { left: r.left - 2.0, top: r.top - 2.0, right: r.right + 2.0, bottom: r.bottom + 2.0 };
        let radius = match f {
            Act::Toggle | Act::Seek | Act::Volume => (r.bottom - r.top) / 2.0,
            _ => R_CTRL + 2.0,
        };
        p.outline(r, radius, t.text, 0.9, 2.0);
    }

    // ---- Headers --------------------------------------------------------------------------------

    /// The screen's title, "Connecting" until the player is ready (with `status`; the banner says
    /// when it is offline) and the Search and Settings buttons.
    fn header_main(&mut self, p: &Paint, t: &Theme, title: &str, status: bool) {
        p.text(title, Font::Strong, rect(EDGE, 0.0, 120.0, HEADER), t.text, Align::Left, true);
        let gear = icon_box(ROW_END - ICON / 2.0, HEADER / 2.0);
        let mut first = gear;
        if self.signed_in() || self.remembered {
            first = rect(gear.left - CTRL, gear.top, CTRL, CTRL);
            self.button(p, t, first, Act::Search, true);
            p.icon(Icon::Search, first.left + CTRL / 2.0, HEADER / 2.0, ICON, if self.hot(Act::Search) { t.text } else { t.muted });
            if title == "Playlists" {
                first = rect(first.left - CTRL, first.top, CTRL, CTRL);
                self.button(p, t, first, Act::NewPlaylist, true);
                p.icon(Icon::Plus, first.left + CTRL / 2.0, HEADER / 2.0, ICON, if self.hot(Act::NewPlaylist) { t.text } else { t.muted });
            }
        }
        self.button(p, t, gear, Act::Settings, true);
        p.icon(Icon::Sliders, ROW_END - ICON / 2.0, HEADER / 2.0, ICON, if self.hot(Act::Settings) { t.text } else { t.muted });
        if status && !matches!(self.status, Status::Ready | Status::Failed) {
            let word = "Connecting";
            let w = p.g.measure(word, Font::Small, 200.0).0.ceil();
            let right = first.left - 8.0;
            p.text(word, Font::Small, rect(right - w, 0.0, w + 2.0, HEADER), t.muted, Align::Left, true);
            p.circle(right - w - 6.0 - 3.5, HEADER / 2.0, 3.5, t.warn, 1.0);
        }
    }

    fn back_button(&mut self, p: &Paint, t: &Theme) {
        let cx = EDGE + SLOT / 2.0;
        self.button(p, t, icon_box(cx, HEADER / 2.0), Act::Back, true);
        p.icon(Icon::Back, cx, HEADER / 2.0, ICON, if self.hot(Act::Back) { t.text } else { t.muted });
    }

    fn header_back(&mut self, p: &Paint, t: &Theme, title: &str) {
        self.back_button(p, t);
        p.text(title, Font::Strong, rect(TEXT_X, 0.0, ROW_END - TEXT_X, HEADER), t.text, Align::Left, true);
    }

    /// Back, then the search box: its text, with the caret and what is selected, and a button that
    /// empties it.
    fn header_search(&mut self, p: &Paint, t: &Theme) {
        self.back_button(p, t);
        let y = (HEADER - BOX_H) / 2.0;
        let r = rect(TEXT_X - 8.0, y, WIDTH - INSET - (TEXT_X - 8.0), BOX_H);
        p.fill(r, R_CTRL, t.track, t.solid);
        self.add(r, Act::SearchBox);
        let editing = self.editing();
        let w = BOX_TEXT_END - TEXT_X;
        if self.search.field.is_empty() {
            p.text(self.search_label(), Font::Body, rect(TEXT_X, y, w, BOX_H), t.muted, Align::Left, true);
        } else {
            let clear = icon_box(ROW_END - ICON / 2.0, HEADER / 2.0);
            self.button(p, t, clear, Act::ClearSearch, true);
            p.icon(Icon::Clear, ROW_END - ICON / 2.0, HEADER / 2.0, ICON, if self.hot(Act::ClearSearch) { t.text } else { t.muted });
        }
        let Some(line) = self.search.line(p.g) else { return };
        let caret = line.x(self.search.field.caret());
        let end = line.x(self.search.field.units().len());
        self.search.shift = self.search.shift.clamp((caret - w + 1.0).max(0.0), caret.max(0.0)).min((end - w + 1.0).max(0.0));
        let x = TEXT_X - self.search.shift;
        p.clip(rect(TEXT_X - 1.0, y, w + 2.0, BOX_H));
        let selection = self.search.field.selection();
        if editing && !selection.is_empty() {
            for (left, width) in line.spans(selection) {
                p.fill(rect(x + left, y + 5.0, width, BOX_H - 10.0), 2.0, t.accent, 0.4);
            }
        }
        p.line(&line, x, y, t.text);
        if editing && self.search.caret {
            p.fill(rect(self.on_pixel(x + caret), y + 6.0, 1.0, BOX_H - 12.0), 0.0, t.text, 1.0);
        }
        p.unclip();
        self.caret_at = editing.then_some((x + caret, y + 6.0));
    }

    /// The name field for a new playlist or a rename. Enter saves; Esc goes back.
    fn name_screen(&mut self, p: &Paint, t: &Theme, top: f32) {
        let y = top + INSET;
        let r = rect(EDGE, y, WIDTH - EDGE * 2.0, BOX_H);
        p.fill(r, R_CTRL, t.track, t.solid);
        self.add(r, Act::NameBox);
        let editing = self.editing();
        if self.name.is_empty() {
            p.text("Playlist name", Font::Body, rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, BOX_H), t.muted, Align::Left, true);
        }
        let Some(line) = p.g.line(self.name.units(), Font::Body, BOX_H) else { return };
        let caret = line.x(self.name.caret());
        p.clip(rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, BOX_H));
        p.line(&line, TEXT_X, y, t.text);
        if editing && self.search.caret {
            p.fill(rect(self.on_pixel(TEXT_X + caret), y + 6.0, 1.0, BOX_H - 12.0), 0.0, t.text, 1.0);
        }
        p.unclip();
        self.caret_at = editing.then_some((TEXT_X + caret, y + 6.0));
        p.text("Enter saves. Esc cancels.", Font::Small, rect(EDGE, y + BOX_H + 12.0, WIDTH - EDGE * 2.0, 20.0), t.muted, Align::Left, true);
    }

    fn on_pixel(&self, x: f32) -> f32 {
        (x * self.scale).round() / self.scale
    }

    fn header_album(&mut self, p: &Paint, t: &Theme) {
        let title = if self.opened.name.is_empty() { "Album".to_string() } else { self.opened.name.clone() };
        self.back_button(p, t);
        let cy = HEADER / 2.0;
        let shuffle = icon_box(ROW_END - ICON / 2.0, cy);
        let play = rect(shuffle.left - CTRL, shuffle.top, CTRL, CTRL);
        let save = rect(play.left - CTRL, play.top, CTRL, CTRL);
        let sort = rect(save.left - CTRL, save.top, CTRL, CTRL);
        p.text(&title, Font::Strong, rect(TEXT_X, 0.0, sort.left - 8.0 - TEXT_X, HEADER), t.text, Align::Left, true);
        self.button(p, t, sort, Act::Sort, true);
        p.icon(Icon::Sort, sort.left + CTRL / 2.0, cy, ICON, if self.hot(Act::Sort) || self.sort_open { t.text } else { t.muted });
        self.button(p, t, save, Act::SaveAlbum, true);
        p.icon(Icon::Heart, save.left + CTRL / 2.0, cy, ICON, if self.album_saved { t.accent_text } else if self.hot(Act::SaveAlbum) { t.text } else { t.muted });
        self.button(p, t, play, Act::PlayAll, true);
        p.icon(Icon::Play, play.left + CTRL / 2.0, cy, ICON, t.text);
        self.button(p, t, shuffle, Act::ShuffleAll, true);
        p.icon(Icon::Shuffle, shuffle.left + CTRL / 2.0, cy, ICON, if self.hot(Act::ShuffleAll) { t.text } else { t.muted });
    }

    fn sort_menu(&mut self, p: &Paint, t: &Theme) {
        let names = ["Custom order", "Title", "Artist", "Album", "Recently added", "Release date", "Duration", "Compact", "List"];
        let h = names.len() as f32 * 28.0 + 8.0;
        let r = rect(WIDTH - INSET - 168.0, HEADER + 4.0, 160.0, h);
        self.popover(p, t, r);
        self.pop = Some((r, self.hits.len()));
        for (i, name) in names.iter().enumerate() {
            let row = rect(r.left + 4.0, r.top + 4.0 + i as f32 * 28.0, r.right - r.left - 8.0, 28.0);
            let act = Act::SortPick(i as u8);
            self.wash(p, t, row, act);
            let on = if i < 7 { self.song_sort == i as u8 } else if i == 7 { self.song_compact } else { !self.song_compact };
            let label = if i < 7 && on && self.song_desc { format!("{name}, descending") } else if i < 7 && on { format!("{name}, ascending") } else { (*name).to_string() };
            p.text(&label, Font::Label, row, if on { t.text } else { t.muted }, Align::Left, true);
            self.add(row, act);
        }
    }

    fn saved_list(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        if self.saved_albums.is_empty() {
            self.note(p, t, "No saved albums.", top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let soft = self.clip_list(p, clip);
        for j in 0..self.saved_albums.len() {
            let y = top + INSET + j as f32 * SONG_ROW - self.scroll;
            let Some(hit) = self.saved_albums.get(j).cloned() else { break };
            let tr = Track { name: hit.name.clone(), artists: hit.artists.clone(), uri: hit.uri.clone(), img: hit.img.clone(), ..Default::default() };
            self.found_row(p, t, clip, y, Act::ArtistAlbum(j), &tr, &hit.artists, &hit.img, false);
        }
        p.unclip_soft(soft);
        self.scrollbar(p, t);
    }

    fn device_list(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        if self.devices.is_empty() {
            self.note(p, t, "No devices.", top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let devices = self.devices.clone();
        for (i, (name, _, active)) in devices.iter().enumerate() {
            let y = top + INSET + i as f32 * ROW - self.scroll;
            let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
            self.wash(p, t, row, Act::Device(i));
            let label = if *active { format!("{name}, playing here") } else { name.clone() };
            p.text(&label, Font::Body, rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, ROW), t.text, Align::Left, true);
            self.add(clip_rect(row, clip), Act::Device(i));
        }
        self.scrollbar(p, t);
    }

    /// Back, the playlist's name, then search, play and shuffle play, as icons like every other header's.
    fn header_songs(&mut self, p: &Paint, t: &Theme, i: usize) {
        let name = self.playlist(i).map(|p| p.name.clone()).unwrap_or_default();
        self.back_button(p, t);
        let cy = HEADER / 2.0;
        let shuffle = icon_box(ROW_END - ICON / 2.0, cy);
        let play = rect(shuffle.left - CTRL, shuffle.top, CTRL, CTRL);
        let mut first = play;
        if self.searchable() {
            first = rect(play.left - CTRL, play.top, CTRL, CTRL);
            self.button(p, t, first, Act::Search, true);
            p.icon(Icon::Search, first.left + CTRL / 2.0, cy, ICON, if self.hot(Act::Search) { t.text } else { t.muted });
        }
        first = rect(first.left - CTRL, first.top, CTRL, CTRL);
        self.button(p, t, first, Act::Sort, true);
        p.icon(Icon::Sort, first.left + CTRL / 2.0, cy, ICON, if self.hot(Act::Sort) || self.sort_open { t.text } else { t.muted });
        let own = self.playlist(i).is_some_and(|pl| pl.own && !is_liked(&pl.uri));
        p.text(&name, Font::Strong, rect(TEXT_X, 0.0, first.left - 8.0 - TEXT_X, HEADER), t.text, Align::Left, true);
        if own {
            self.add(rect(TEXT_X, 0.0, first.left - 8.0 - TEXT_X, HEADER), Act::Rename);
        }
        self.button(p, t, play, Act::PlayAll, true);
        p.icon(Icon::Play, play.left + CTRL / 2.0, cy, ICON, t.text);
        self.button(p, t, shuffle, Act::ShuffleAll, true);
        p.icon(Icon::Shuffle, shuffle.left + CTRL / 2.0, cy, ICON, if self.hot(Act::ShuffleAll) { t.text } else { t.muted });
    }

    /// Why the player stopped (or "The player went offline.") with Retry, above the list.
    /// Returns its height.
    fn banner(&mut self, p: &Paint, t: &Theme, top: f32) -> f32 {
        let msg = if self.status_msg.is_empty() { "The player went offline." } else { self.status_msg.as_str() }.to_string();
        let w = Self::outlined_w(p, "Retry");
        let tw = WIDTH - INSET * 2.0 - 8.0 - 6.0 - w - 8.0;
        let th = p.g.measure(&msg, Font::Small, tw).1.ceil();
        let h = (th + 20.0).max(ROW);
        let r = rect(INSET, top + INSET, WIDTH - INSET * 2.0, h);
        if self.sheet.is_some() {
            p.fill(r, R_CTRL, t.text, 0.08);
        } else {
            p.fill(r, R_CTRL, t.dock, 1.0);
            p.outline(r, R_CTRL, t.edge, 1.0, 1.0);
        }
        p.text(&msg, Font::Small, rect(r.left + 8.0, r.top + (h - th) / 2.0, tw, th + 2.0), t.text, Align::Left, false);
        let b = rect(r.right - 6.0 - w, r.top + (h - 28.0) / 2.0, w, 28.0);
        self.outlined(p, t, b, "Retry", Font::Label, Act::Retry);
        h
    }

    // ---- Lists ----------------------------------------------------------------------------------

    /// Grey placeholder rows while the playlists, a playlist's `songs` or a search load, shaped like
    /// the rows that will replace them: with `covers`, or a number in their place.
    fn skeleton(&self, p: &Paint, t: &Theme, top: f32, bottom: f32, songs: bool, covers: bool) {
        const W: [f32; 8] = [120.0, 90.0, 140.0, 100.0, 80.0, 130.0, 70.0, 110.0];
        let row = if songs { SONG_ROW } else { ROW };
        let mut y = top + INSET;
        let mut i = 0;
        while y + row <= bottom {
            let w = W[i % W.len()];
            if covers {
                p.fill(rect(EDGE, y + (row - SLOT) / 2.0, SLOT, SLOT), R_SMALL, t.track, t.solid);
            } else {
                p.fill(rect(EDGE + SLOT / 2.0 - 5.0, y + 18.0, 10.0, 8.0), R_SMALL, t.track, t.solid);
            }
            if songs {
                p.fill(rect(TEXT_X, y + 10.0, w, 9.0), R_SMALL, t.track, t.solid);
                p.fill(rect(TEXT_X, y + 27.0, w * 0.6, 8.0), R_SMALL, t.track, t.solid);
            } else {
                p.fill(rect(TEXT_X, y + 15.0, w, 10.0), R_SMALL, t.track, t.solid);
            }
            y += row;
            i += 1;
        }
    }

    /// The same status line as the header's Connecting: a dot and a word.
    fn waiting(&self, p: &Paint, t: &Theme, y: f32) {
        p.circle(EDGE + 3.5, y + 8.0, 3.5, t.warn, 1.0);
        p.text(WAITING, Font::Small, rect(EDGE + 13.0, y, WIDTH - EDGE * 2.0 - 13.0, 16.0), t.muted, Align::Left, true);
    }

    /// A short message where the rows would be.
    fn note(&self, p: &Paint, t: &Theme, msg: &str, top: f32) {
        p.text(msg, Font::Body, rect(EDGE, top + 14.0, WIDTH - EDGE * 2.0, 80.0), t.muted, Align::Left, false);
    }

    fn list(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        let signed = self.signed_in() || self.remembered;
        let n = self.playlists.as_ref().map(|l| l.len());
        if n.is_none() && self.player_count() == 0 && signed {
            if let Some(msg) = self.playlists_msg.clone() {
                self.note(p, t, &msg, top);
            } else if self.status == Status::Failed {
                self.note(p, t, "No playlists loaded yet.", top);
            } else {
                self.skeleton(p, t, top, bottom, false, true);
            }
            return;
        }
        if n == Some(0) && self.player_count() == 0 {
            self.note(p, t, "No playlists yet. Make one with +.", top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let soft = self.clip_list(p, clip);
        let from = top - self.scroll;
        if self.player_count() > 0 || self.back_to_aux() {
            Self::group_line(p, t, from + INSET, "Other players");
            let mut row_i = 0usize;
            if self.back_to_aux() {
                let y = from + INSET + HEAD_ROW;
                if y + SONG_ROW >= clip.top && y <= clip.bottom {
                    let row = rect(INSET, y, WIDTH - INSET * 2.0, SONG_ROW);
                    self.wash(p, t, row, Act::Aux);
                    let cover = rect(EDGE, y + (SONG_ROW - SLOT) / 2.0, SLOT, SLOT);
                    p.fill(cover, R_SMALL, t.track, t.solid);
                    p.icon(Icon::Note, cover.left + SLOT / 2.0, y + SONG_ROW / 2.0, 14.0, t.faint);
                    p.text("Aux", Font::Body, rect(TEXT_X, y + 5.5, WIDTH - TEXT_X - EDGE, 17.0), t.text, Align::Left, true);
                    p.text("Your Spotify playlists", Font::Small, rect(TEXT_X, y + 22.5, WIDTH - TEXT_X - EDGE, 16.0), t.muted, Align::Left, true);
                    self.add(clip_rect(row, clip), Act::Aux);
                }
                row_i = 1;
            }
            for i in 0..self.player_count() {
                let Some(pl) = self.player(i).cloned() else { break };
                let y = from + INSET + HEAD_ROW + (i + row_i) as f32 * SONG_ROW;
                if y + SONG_ROW < clip.top || y > clip.bottom {
                    continue;
                }
                let row = rect(INSET, y, WIDTH - INSET * 2.0, SONG_ROW);
                self.wash(p, t, row, Act::Player(i));
                let cover = rect(EDGE, y + (SONG_ROW - SLOT) / 2.0, SLOT, SLOT);
                match self.image(p, &pl.img, SLOT) {
                    Some(b) => p.image(&b, cover, R_SMALL),
                    None => {
                        p.fill(cover, R_SMALL, t.track, t.solid);
                        p.icon(Icon::Note, cover.left + SLOT / 2.0, y + SONG_ROW / 2.0, 14.0, t.faint);
                    }
                }
                let (title, sub) = pl.lines();
                let bars = self.following.as_deref() == Some(pl.id.as_str());
                let right = WIDTH - INSET - 8.0;
                let side = if bars {
                    p.icon(Icon::Bars, right - 6.0, y + SONG_ROW / 2.0, 12.0, t.accent_text);
                    12.0
                } else {
                    0.0
                };
                let tw = right - side - 12.0 - TEXT_X;
                p.text(&title, Font::Body, rect(TEXT_X, y + 5.5, tw, 17.0), t.text, Align::Left, true);
                p.text(&sub, Font::Small, rect(TEXT_X, y + 22.5, tw, 16.0), t.muted, Align::Left, true);
                self.add(clip_rect(row, clip), Act::Player(i));
            }
        }
        let lists_top = self.lists_top();
        if self.playlists_heading() > 0.0 {
            Self::group_line(p, t, from + INSET + self.players_block(), "Playlists");
        }
        if let Some(n) = n {
            for i in 0..n {
                let Some(pl) = self.playlist(i).cloned() else { break };
                let y = from + self.playlist_y(i);
                if y + ROW < clip.top || y > clip.bottom {
                    continue;
                }
                let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
                self.wash(p, t, row, Act::Playlist(i));
                let cover = rect(EDGE, y + (ROW - SLOT) / 2.0, SLOT, SLOT);
                match self.image(p, &pl.img, SLOT) {
                    Some(b) => p.image(&b, cover, R_SMALL),
                    None => {
                        p.fill(cover, R_SMALL, t.track, t.solid);
                        if is_liked(&pl.uri) {
                            p.icon(Icon::Heart, cover.left + SLOT / 2.0, y + ROW / 2.0, ICON, t.muted);
                        } else if pl.img.is_empty() {
                            p.icon(Icon::Note, cover.left + SLOT / 2.0, y + ROW / 2.0, 14.0, t.faint);
                        }
                    }
                }
                let playing = !self.following_other() && self.now.active && self.now.ctx == pl.uri;
                let liked = is_liked(&pl.uri);
                let pin = icon_box(row.right - 8.0 - ICON / 2.0, y + ROW / 2.0);
                let pinned = self.is_pinned(&pl.id);
                let right = if liked { row.right - 8.0 } else { pin.left - 4.0 };
                let side = if playing {
                    p.icon(Icon::Bars, right - 6.0, y + ROW / 2.0, 12.0, t.accent_text);
                    12.0
                } else if pl.count >= 0 {
                    let c = thousands(pl.count as u64);
                    let w = p.g.measure(&c, Font::Small, 100.0).0.ceil();
                    p.text(&c, Font::Small, rect(right - w - 2.0, y, w + 2.0, ROW), t.faint, Align::Right, true);
                    w
                } else {
                    0.0
                };
                p.text(&pl.name, Font::Body, rect(TEXT_X, y, right - side - 12.0 - TEXT_X, ROW), t.text, Align::Left, true);
                self.add(clip_rect(row, clip), Act::Playlist(i));
                if !liked {
                    self.button(p, t, pin, Act::Pin(i), true);
                    let ink = if pinned { t.accent_text } else if self.hot(Act::Pin(i)) { t.text } else { t.faint };
                    p.icon(Icon::Pin, pin.left + CTRL / 2.0, y + ROW / 2.0, 14.0, ink);
                }
            }
            if signed {
                let y = from + self.recent_y();
                if y + ROW >= clip.top && y <= clip.bottom {
                    let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
                    self.wash(p, t, row, Act::Recent);
                    let cover = rect(EDGE, y + (ROW - SLOT) / 2.0, SLOT, SLOT);
                    p.fill(cover, R_SMALL, t.track, t.solid);
                    p.icon(Icon::Note, cover.left + SLOT / 2.0, y + ROW / 2.0, 14.0, t.faint);
                    p.text("Recently played", Font::Body, rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, ROW), t.text, Align::Left, true);
                    self.add(clip_rect(row, clip), Act::Recent);
                }
                let y = from + self.saved_y();
                if y + ROW >= clip.top && y <= clip.bottom {
                    let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
                    self.wash(p, t, row, Act::Saved);
                    let cover = rect(EDGE, y + (ROW - SLOT) / 2.0, SLOT, SLOT);
                    p.fill(cover, R_SMALL, t.track, t.solid);
                    p.icon(Icon::Note, cover.left + SLOT / 2.0, y + ROW / 2.0, 14.0, t.faint);
                    p.text("Saved albums", Font::Body, rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, ROW), t.text, Align::Left, true);
                    self.add(clip_rect(row, clip), Act::Saved);
                }
            }
        } else if signed && self.player_count() > 0 {
            self.skeleton(p, t, top + lists_top, bottom, false, true);
        }
        if !signed {
            let y = from + lists_top + ROW + n.unwrap_or(0) as f32 * ROW;
            let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
            self.wash(p, t, row, Act::SignIn);
            p.text("Sign in to Spotify", Font::Body, rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, ROW), t.text, Align::Left, true);
            if row.bottom > clip.top && row.top < clip.bottom {
                self.add(clip_rect(row, clip), Act::SignIn);
            }
        }
        p.unclip_soft(soft);
        self.scrollbar(p, t);
    }

    /// Playlists a song can be added to.
    fn pick(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        let lists = self.pick_lists();
        if lists.is_empty() {
            self.note(p, t, "No playlists yet. Make one with +.", top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let soft = self.clip_list(p, clip);
        for (row_i, &i) in lists.iter().enumerate() {
            let Some(pl) = self.playlist(i).cloned() else { break };
            let y = top + INSET + row_i as f32 * ROW - self.scroll;
            if y + ROW < clip.top || y > clip.bottom {
                continue;
            }
            let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
            self.wash(p, t, row, Act::Pick(row_i));
            let cover = rect(EDGE, y + (ROW - SLOT) / 2.0, SLOT, SLOT);
            match self.image(p, &pl.img, SLOT) {
                Some(b) => p.image(&b, cover, R_SMALL),
                None => {
                    p.fill(cover, R_SMALL, t.track, t.solid);
                    if is_liked(&pl.uri) {
                        p.icon(Icon::Heart, cover.left + SLOT / 2.0, y + ROW / 2.0, ICON, t.muted);
                    } else if pl.img.is_empty() {
                        p.icon(Icon::Note, cover.left + SLOT / 2.0, y + ROW / 2.0, 14.0, t.faint);
                    }
                }
            }
            p.text(&pl.name, Font::Body, rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, ROW), t.text, Align::Left, true);
            self.add(clip_rect(row, clip), Act::Pick(row_i));
        }
        p.unclip_soft(soft);
        self.scrollbar(p, t);
    }

    fn songs(&mut self, p: &Paint, t: &Theme, i: usize, top: f32, bottom: f32) {
        let Some(pl) = self.playlist(i).cloned() else { return };
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        let liked = is_liked(&pl.uri);
        let Some(tracks) = self.tracks.get(&pl.id) else {
            self.skeleton(p, t, top, bottom, true, liked);
            return;
        };
        if tracks.loading && tracks.items.is_empty() {
            self.skeleton(p, t, top, bottom, true, liked);
            return;
        }
        let ask = tracks.ask;
        if let Some(msg) = songs_note(&pl, tracks) {
            self.note(p, t, &msg, top);
            let mut y = top + 14.0 + p.g.measure(&msg, Font::Body, WIDTH - EDGE * 2.0).1.ceil() + 14.0;
            if ask {
                self.outlined(p, t, rect(EDGE, y, Self::outlined_w(p, ALLOW), CTRL), ALLOW, Font::Label, Act::AllowLiked);
                if self.allowing {
                    self.waiting(p, t, y + CTRL + 14.0);
                }
                y += CTRL + 14.0;
            }
            if !liked {
                self.draw_drop(p, t, &pl, y);
            }
            return;
        }
        if self.song_rows() == 0 {
            self.note(p, t, self.no_hits(), top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let soft = self.clip_list(p, clip);
        let h = self.song_h();
        for at in self.songs_in_view() {
            let j = self.song_at(at);
            let Some((tr, current)) = self.song(j).map(|(tr, c)| (tr.clone(), c)) else { break };
            let y = top + INSET + at as f32 * h - self.scroll;
            // Liked Songs come from anywhere, so their albums' covers tell them apart, not numbers.
            if liked {
                self.found_row(p, t, clip, y, Act::Track(j), &tr, &tr.artists, &tr.img, current);
                continue;
            }
            let row = rect(INSET, y, WIDTH - INSET * 2.0, h);
            let playable = !tr.uri.is_empty();
            if playable {
                self.wash(p, t, row, Act::Track(j));
            }
            // The song playing shows the bars (as in the playlists list) in place of its number,
            // the one accent mark in the row.
            if current {
                p.icon(Icon::Bars, EDGE + SLOT / 2.0, y + h / 2.0, 12.0, t.accent_text);
            } else {
                p.text(&(at + 1).to_string(), Font::Small, rect(EDGE - 6.0, y, SLOT + 12.0, h), t.faint, Align::Center, true);
            }
            // The row first, then the icons: `hit` walks hits in reverse, so a later full-row hit
            // would steal the click from the heart, queue, add and remove.
            if playable && row.bottom > clip.top && row.top < clip.bottom {
                self.add(clip_rect(row, clip), Act::Track(j));
            }
            let extra = self.song_actions(p, t, clip, y, playable, Act::AddTrack(j), (pl.own || liked).then_some(Act::Remove(j)), Some(Act::QueueTrack(j)), Some(Act::LikeTrack(j)), &tr.uri);
            if self.song_compact {
                let right = WIDTH - INSET - 8.0 - extra;
                p.text(&tr.name, Font::Body, rect(TEXT_X, y, right - TEXT_X, h), if tr.uri.is_empty() { t.faint } else { t.text }, Align::Left, true);
            } else {
                Self::song_text(p, t, &tr, &tr.artists, y, false, extra);
            }
        }
        if !liked {
            let y = top + INSET + self.song_rows() as f32 * h - self.scroll;
            self.draw_drop(p, t, &pl, y);
        }
        p.unclip_soft(soft);
        self.scrollbar(p, t);
    }

    /// A song row's name, the line `under` it and its length, with the bars in place of the length
    /// when `bars`.
    fn song_text(p: &Paint, t: &Theme, tr: &Track, under: &str, y: f32, bars: bool, extra: f32) {
        let right = WIDTH - INSET - 8.0 - extra;
        let side = if bars {
            p.icon(Icon::Bars, right - 6.0, y + SONG_ROW / 2.0, 12.0, t.accent_text);
            12.0
        } else if tr.ms > 0 {
            let len = clock(tr.ms as f64);
            let w = p.g.measure(&len, Font::Small, 100.0).0.ceil();
            p.text(&len, Font::Small, rect(right - w - 2.0, y, w + 2.0, SONG_ROW), t.faint, Align::Right, true);
            w
        } else {
            0.0
        };
        let tw = right - side - 12.0 - TEXT_X;
        let ink = if tr.uri.is_empty() { t.faint } else { t.text };
        p.text(&tr.name, Font::Body, rect(TEXT_X, y + 5.5, tw, 17.0), ink, Align::Left, true);
        p.text(under, Font::Small, rect(TEXT_X, y + 22.5, tw, 16.0), t.muted, Align::Left, true);
    }

    /// What a search found: the songs in the user's own playlists, each with its playlist's cover
    /// and name, then Spotify's, each with its album's cover. The last results stay while the next
    /// search is on its way.
    fn found(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        if self.search.looked.is_empty() {
            self.note(p, t, if self.library_paused() { "Spotify has paused library reading for a while." } else { SEARCH_HINT }, top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let soft = self.clip_list(p, clip);
        let (own, line, found) = self.search.parts();
        let from = top - self.scroll;
        self.own_line(p, t, from + INSET, clip);
        let lists = self.search.lists.clone();
        for (n, i) in lists.into_iter().enumerate() {
            let y = from + INSET + HEAD_ROW + n as f32 * ROW;
            let Some(pl) = self.playlist(i).cloned() else { continue };
            if y + ROW < clip.top || y > clip.bottom {
                continue;
            }
            let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
            self.wash(p, t, row, Act::Playlist(i));
            p.text(&pl.name, Font::Body, rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, ROW), t.text, Align::Left, true);
            self.add(clip_rect(row, clip), Act::Playlist(i));
        }
        for j in 0..self.search.own_rows() {
            let y = from + own + j as f32 * SONG_ROW;
            let Some((pl, tr)) = self.search.own.get(j).and_then(|o| self.own_song(o)) else { break };
            let (tr, current) = (tr.clone(), self.plays_from(pl, tr));
            // The playlist first: it is where the song goes on from.
            let under = if tr.artists.is_empty() { pl.name.clone() } else { format!("{} \u{B7} {}", pl.name, tr.artists) };
            // Liked Songs has no cover of its own, so there each song has its album's.
            let img = if is_liked(&pl.uri) { tr.img.clone() } else { pl.img.clone() };
            self.found_row(p, t, clip, y, Act::Own(j), &tr, &under, &img, current);
        }
        Self::group_line(p, t, from + line, "Spotify");
        if let Some(msg) = self.search.note() {
            p.text(&msg, Font::Body, rect(EDGE, from + found + 6.0, WIDTH - EDGE * 2.0, 50.0), t.muted, Align::Left, false);
        } else if self.search.found.is_empty() {
            self.skeleton(p, t, from + found - INSET, bottom, true, true);
        }
        for j in 0..self.search.found.len() {
            let y = from + found + j as f32 * SONG_ROW;
            let Some((tr, current)) = self.song(j).map(|(tr, c)| (tr.clone(), c)) else { break };
            self.found_row(p, t, clip, y, Act::Track(j), &tr, &tr.artists, &tr.img, current);
        }
        let (albums, artists) = self.search.more_parts();
        if !self.search.albums.is_empty() {
            Self::group_line(p, t, from + albums - HEAD_ROW, "Albums");
        }
        for j in 0..self.search.albums.len() {
            let y = from + albums + j as f32 * SONG_ROW;
            let Some(hit) = self.search.albums.get(j).cloned() else { break };
            let tr = Track { name: hit.name.clone(), artists: hit.artists.clone(), uri: hit.uri.clone(), img: hit.img.clone(), ..Default::default() };
            self.found_row(p, t, clip, y, Act::AlbumHit(j), &tr, &hit.artists, &hit.img, false);
            let save = icon_box(WIDTH - INSET - 8.0 - ICON / 2.0, y + SONG_ROW / 2.0);
            self.button(p, t, save, Act::SaveAlbumHit(j), true);
            p.icon(Icon::Heart, save.left + CTRL / 2.0, y + SONG_ROW / 2.0, ICON, if self.hot(Act::SaveAlbumHit(j)) { t.text } else { t.muted });
        }
        if !self.search.artists.is_empty() {
            Self::group_line(p, t, from + artists - HEAD_ROW, "Artists");
        }
        for j in 0..self.search.artists.len() {
            let y = from + artists + j as f32 * SONG_ROW;
            let Some(hit) = self.search.artists.get(j).cloned() else { break };
            let tr = Track { name: hit.name.clone(), uri: hit.uri.clone(), img: hit.img.clone(), ..Default::default() };
            self.found_row(p, t, clip, y, Act::ArtistHit(j), &tr, "Artist", &hit.img, false);
        }
        let lists_y = artists + self.search.artists.len() as f32 * SONG_ROW;
        if !self.search.playlists.is_empty() {
            Self::group_line(p, t, from + lists_y, "Playlists");
        }
        for j in 0..self.search.playlists.len() {
            let y = from + lists_y + HEAD_ROW + j as f32 * SONG_ROW;
            let Some(hit) = self.search.playlists.get(j).cloned() else { break };
            let tr = Track { name: hit.name.clone(), artists: hit.artists.clone(), uri: hit.uri.clone(), img: hit.img.clone(), ..Default::default() };
            self.found_row(p, t, clip, y, Act::FollowHit(j), &tr, "Playlist", &hit.img, false);
        }
        p.unclip_soft(soft);
        self.scrollbar(p, t);
    }

    /// Recently played, or an album's songs.
    fn song_list(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32, loading: bool, msg: Option<String>) {
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        if loading && self.open_songs().is_empty() {
            self.skeleton(p, t, top, bottom, true, true);
            return;
        }
        if self.view == View::Recent && self.recent.ask {
            self.note(p, t, "Spotify needs your OK to show Aux recently played.", top);
            let y = top + 14.0 + 28.0;
            self.outlined(p, t, rect(EDGE, y, Self::outlined_w(p, ALLOW), CTRL), ALLOW, Font::Label, Act::AllowLiked);
            return;
        }
        if let Some(msg) = msg {
            self.note(p, t, &msg, top);
            return;
        }
        if self.open_songs().is_empty() {
            self.note(p, t, if self.view == View::Recent { "Nothing played lately." } else { "This album has no songs." }, top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let soft = self.clip_list(p, clip);
        let h = self.song_h();
        for at in 0..self.song_rows() {
            let j = self.song_at(at);
            let y = top + INSET + at as f32 * h - self.scroll;
            let Some((tr, current)) = self.song(j).map(|(tr, c)| (tr.clone(), c)) else { break };
            self.found_row(p, t, clip, y, Act::Track(j), &tr, &tr.artists, &tr.img, current);
        }
        p.unclip_soft(soft);
        self.scrollbar(p, t);
    }

    /// Albums of the artist open.
    fn album_list(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        if self.opened_albums.is_empty() {
            self.note(p, t, self.opened_songs.msg.clone().as_deref().unwrap_or("No albums to show."), top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let soft = self.clip_list(p, clip);
        for j in 0..self.opened_albums.len() {
            let y = top + INSET + j as f32 * SONG_ROW - self.scroll;
            let Some(hit) = self.opened_albums.get(j).cloned() else { break };
            let tr = Track { name: hit.name.clone(), artists: hit.artists.clone(), uri: hit.uri.clone(), img: hit.img.clone(), ..Default::default() };
            self.found_row(p, t, clip, y, Act::ArtistAlbum(j), &tr, &hit.artists, &hit.img, false);
        }
        p.unclip_soft(soft);
        self.scrollbar(p, t);
    }

    /// Playlists and Queue, under the header.
    fn tabs(&mut self, p: &Paint, t: &Theme, top: f32) {
        let w = (WIDTH - INSET * 2.0) / 2.0;
        for (i, (act, name)) in [(Act::Playlists, "Playlists"), (Act::Queue, "Queue")].into_iter().enumerate() {
            let r = rect(INSET + i as f32 * w, top, w, TAB);
            let on = (act == Act::Playlists && self.view == View::Main) || (act == Act::Queue && self.view == View::Queue);
            self.button(p, t, r, act, true);
            p.text(name, Font::Label, r, if on { t.text } else { t.muted }, Align::Center, true);
            if on {
                p.fill(rect(r.left + 24.0, r.bottom - 3.0, r.right - r.left - 48.0, 2.0), 1.0, t.accent, 1.0);
            }
        }
    }

    /// Now playing, then the songs Spotify will play next.
    fn queue_list(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        self.list_top = top;
        self.list_height = (bottom - top).max(0.0);
        self.keep_in_range();
        if self.queue.loading && self.queue.items.is_empty() && self.queue.now.is_none() {
            self.skeleton(p, t, top, bottom, true, true);
            return;
        }
        if let Some(msg) = self.queue.msg.clone() {
            self.note(p, t, &msg, top);
            return;
        }
        let clip = rect(0.0, top, WIDTH, self.list_height);
        let soft = self.clip_list(p, clip);
        let from = top - self.scroll;
        let mut head = INSET;
        if let Some(tr) = self.queue.now.clone() {
            Self::group_line(p, t, from + head, "Now playing");
            head += HEAD_ROW;
            let y = from + head;
            p.text(&tr.name, Font::Body, rect(TEXT_X, y + 5.5, WIDTH - TEXT_X - EDGE, 17.0), t.text, Align::Left, true);
            p.text(&tr.artists, Font::Small, rect(TEXT_X, y + 22.5, WIDTH - TEXT_X - EDGE, 16.0), t.muted, Align::Left, true);
            head += SONG_ROW;
        }
        Self::group_line(p, t, from + head, "Next up");
        if self.queue.items.is_empty() {
            self.note(p, t, "Nothing in the queue. Add a song with the queue button.", top + head + HEAD_ROW);
            p.unclip_soft(soft);
            return;
        }
        for j in 0..self.queue.items.len() {
            let y = from + head + HEAD_ROW + j as f32 * SONG_ROW;
            if y + SONG_ROW < clip.top || y > clip.bottom {
                continue;
            }
            let Some(tr) = self.queue.items.get(j).cloned() else { break };
            let current = self.now.active && !tr.uri.is_empty() && tr.uri == self.now.uri;
            self.found_row(p, t, clip, y, Act::QueueItem(j), &tr, &tr.artists, &tr.img, current);
        }
        p.unclip_soft(soft);
        self.scrollbar(p, t);
    }

    /// The line over a group of results.
    fn group_line(p: &Paint, t: &Theme, y: f32, name: &str) {
        p.text(name, Font::Label, rect(EDGE, y, WIDTH - EDGE * 2.0, HEAD_ROW), t.muted, Align::Left, true);
    }

    /// The line over the user's own songs: at its right, showing all of them when there are more, or
    /// how the search is going.
    fn own_line(&mut self, p: &Paint, t: &Theme, y: f32, clip: D2D_RECT_F) {
        Self::group_line(p, t, y, "Your playlists");
        let more = self.search.own.len() > self.search.own_rows();
        let word = if more { format!("Show all {}", thousands(self.search.own.len() as u64)) } else { self.own_note().to_string() };
        if word.is_empty() {
            return;
        }
        let w = p.g.measure(&word, Font::Small, 200.0).0.ceil();
        let r = rect(ROW_END - w - 8.0, y + 3.0, w + 16.0, HEAD_ROW - 6.0);
        if more {
            self.wash(p, t, r, Act::AllOwn);
            if r.bottom > clip.top && r.top < clip.bottom {
                self.add(clip_rect(r, clip), Act::AllOwn);
            }
        }
        let ink = if more && self.hot(Act::AllOwn) { t.text } else { t.muted };
        p.text(&word, Font::Small, r, ink, Align::Center, true);
    }

    /// A song's row with a cover (a note in its place when there is none), its text and its hit area.
    #[allow(clippy::too_many_arguments)]
    fn draw_drop(&mut self, p: &Paint, t: &Theme, pl: &Playlist, y: f32) {
        let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
        self.wash(p, t, row, Act::DropList);
        let label = if self.drop_ask { "Confirm" } else if pl.own { "Delete playlist" } else { "Unfollow playlist" };
        p.text(label, Font::Body, rect(TEXT_X, y, WIDTH - TEXT_X - EDGE, ROW), t.text, Align::Left, true);
        self.add(row, Act::DropList);
    }

    #[allow(clippy::too_many_arguments)]
    fn found_row(&mut self, p: &Paint, t: &Theme, clip: D2D_RECT_F, y: f32, a: Act, tr: &Track, under: &str, img: &str, current: bool) {
        let h = if matches!(self.view, View::Playlist(_) | View::Album) { self.song_h() } else { SONG_ROW };
        let compact = h < SONG_ROW;
        let row = rect(INSET, y, WIDTH - INSET * 2.0, h);
        if row.bottom <= clip.top || row.top >= clip.bottom {
            return;
        }
        let playable = !tr.uri.is_empty();
        if playable {
            self.wash(p, t, row, a);
        }
        let cover = rect(EDGE, y + (h - SLOT) / 2.0, SLOT, SLOT);
        match self.image(p, img, SLOT) {
            Some(b) => p.image(&b, cover, R_SMALL),
            None => {
                p.fill(cover, R_SMALL, t.track, t.solid);
                if img.is_empty() {
                    p.icon(Icon::Note, cover.left + SLOT / 2.0, y + h / 2.0, 14.0, t.muted);
                }
            }
        }
        let add = match a {
            Act::Track(j) => Some(Act::AddTrack(j)),
            Act::Own(j) => Some(Act::AddOwn(j)),
            _ => None,
        };
        let queue = match a {
            Act::Track(j) => Some(Act::QueueTrack(j)),
            Act::Own(j) => Some(Act::QueueOwn(j)),
            _ => None,
        };
        let like = match a {
            Act::Track(j) => Some(Act::LikeTrack(j)),
            Act::Own(j) => Some(Act::LikeOwn(j)),
            Act::QueueItem(j) => Some(Act::LikeQueue(j)),
            _ => None,
        };
        // Same order as a numbered song row: the row, then the icons on top of it.
        if playable {
            self.add(clip_rect(row, clip), a);
        }
        let extra = if let Some(act) = add {
            self.song_actions(p, t, clip, y, playable, act, None, queue, like, &tr.uri)
        } else if let Some(heart) = like {
            self.heart_only(p, t, clip, y, playable, heart, &tr.uri)
        } else {
            0.0
        };
        if compact {
            let right = WIDTH - INSET - 8.0 - extra;
            p.text(&tr.name, Font::Body, rect(TEXT_X, y, right - TEXT_X, h), if tr.uri.is_empty() { t.faint } else { t.text }, Align::Left, true);
        } else {
            Self::song_text(p, t, tr, under, y, current, extra);
        }
    }

    /// The + (and, on a playlist of the user's, remove) at the right of a song row. Returns the
    /// width they take from the song's text.
    #[allow(clippy::too_many_arguments)]
    fn song_actions(&mut self, p: &Paint, t: &Theme, clip: D2D_RECT_F, y: f32, playable: bool, add: Act, remove: Option<Act>, queue: Option<Act>, like: Option<Act>, uri: &str) -> f32 {
        if !playable {
            return 0.0;
        }
        let mut used = 0.0;
        let cy = y + (if matches!(self.view, View::Playlist(_) | View::Album) { self.song_h() } else { SONG_ROW }) / 2.0;
        if let Some(act) = remove {
            let r = icon_box(WIDTH - INSET - 8.0 - ICON / 2.0 - used, cy);
            used += CTRL;
            if r.bottom > clip.top && r.top < clip.bottom {
                self.button(p, t, r, act, true);
                p.icon(Icon::Clear, r.left + CTRL / 2.0, cy, 14.0, if self.hot(act) { t.text } else { t.muted });
            }
        }
        let r = icon_box(WIDTH - INSET - 8.0 - ICON / 2.0 - used, cy);
        used += CTRL;
        if r.bottom > clip.top && r.top < clip.bottom {
            self.button(p, t, r, add, true);
            p.icon(Icon::Plus, r.left + CTRL / 2.0, cy, ICON, if self.hot(add) { t.text } else { t.muted });
        }
        if let Some(act) = queue {
            let r = icon_box(WIDTH - INSET - 8.0 - ICON / 2.0 - used, cy);
            used += CTRL;
            if r.bottom > clip.top && r.top < clip.bottom {
                self.button(p, t, r, act, true);
                p.icon(Icon::Queue, r.left + CTRL / 2.0, cy, ICON, if self.hot(act) { t.text } else { t.muted });
            }
        }
        if let Some(act) = like {
            used += self.heart(p, t, clip, y, used, act, uri);
        }
        used
    }

    #[allow(clippy::too_many_arguments)]
    fn heart_only(&mut self, p: &Paint, t: &Theme, clip: D2D_RECT_F, y: f32, playable: bool, act: Act, uri: &str) -> f32 {
        if !playable { 0.0 } else { self.heart(p, t, clip, y, 0.0, act, uri) }
    }

    #[allow(clippy::too_many_arguments)]
    fn heart(&mut self, p: &Paint, t: &Theme, clip: D2D_RECT_F, y: f32, used: f32, act: Act, uri: &str) -> f32 {
        let cy = y + (if matches!(self.view, View::Playlist(_) | View::Album) { self.song_h() } else { SONG_ROW }) / 2.0;
        let r = icon_box(WIDTH - INSET - 8.0 - ICON / 2.0 - used, cy);
        if r.bottom > clip.top && r.top < clip.bottom {
            self.button(p, t, r, act, true);
            let on = self.song_liked(uri);
            p.icon(Icon::Heart, r.left + CTRL / 2.0, cy, ICON, if on { t.accent_text } else if self.hot(act) { t.text } else { t.muted });
        }
        CTRL
    }

    /// Clips to the list: on glass it fades out at both ends instead of being cut off.
    fn clip_list(&self, p: &Paint, clip: D2D_RECT_F) -> bool {
        if self.sheet.is_none() {
            p.clip(clip);
            return false;
        }
        p.clip_soft(clip, FADE, (self.scroll / FADE).min(1.0))
    }

    /// The flyout's glass, as a piece with corners of `radius`.
    fn glass(&self, t: &Theme, radius: f32) -> glass::Glass {
        glass::Glass {
            dark: t.dark,
            radius,
            tint: if t.dark { t.dock.mix(Rgb(0), 0.5) } else { t.dock.mix(Rgb(0xFFFFFF), 0.6) },
            frosted: self.frosted,
        }
    }

    /// The colours of what is on glass: whatever is passing behind takes some of their contrast.
    fn on_glass(t: &Theme) -> Theme {
        let ink = t.muted.mix(t.text, 0.5);
        // The dark theme's accents are no lighter than they need to be on its own background.
        let accent_text = if t.dark { t.accent_text.mix(t.text, 0.2) } else { t.accent_text };
        Theme { muted: ink, faint: ink, track: t.text, line: t.text, edge: t.text, solid: 0.14, accent_text, ..*t }
    }

    /// What floats above the rest (the volume pop-up and messages): glass too when the flyout is.
    fn popover(&self, p: &Paint, t: &Theme, r: D2D_RECT_F) {
        if self.sheet.is_none() || glass::draw(p, r, &self.glass(t, (r.bottom - r.top) / 2.0)).is_err() {
            popover(p, t, r);
        }
    }

    /// The scroll bar: thin at rest, wider under the pointer and while held.
    fn scrollbar(&self, p: &Paint, t: &Theme) {
        let Some((y, h)) = self.bar() else { return };
        let hot = self.grab.is_some() || self.hover == Some(Act::ScrollBar);
        let w = if hot { BAR_HOT } else { BAR };
        p.fill(rect(WIDTH - 2.0 - w, y, w, h), w / 2.0, t.muted, if self.grab.is_some() { 0.9 } else if hot { 0.65 } else { 0.4 });
    }

    // ---- The docked player ----------------------------------------------------------------------

    /// The player, top to bottom: the song (cover, title and artist, a plus when it isn't in the
    /// playlist it followed, and the speaker button that opens the volume pop-up); the seek bar with
    /// the times under it; then shuffle, previous, play or pause, next and repeat, spread across the
    /// width.
    fn dock(&mut self, p: &Paint, t: &Theme, y0: f32, now: Instant) {
        self.foot(p, t, y0);
        let live = self.now.active;
        let dur = self.now.dur_ms;
        let off = |c: Rgb| if live { c } else { c.mix(t.dock, 0.55) };
        let (left, right) = (EDGE, ROW_END);

        // 1. The song: the cover, the title and artist, and the speaker at the right edge.
        let cover = rect(left, y0 + 1.0 + 12.0, COVER, COVER);
        let dock_spotify = live && !self.following_other() && self.now.uri.starts_with("spotify:track:");
        let cy = cover.top + COVER / 2.0;
        let img = self.now.img.clone();
        match self.image(p, &img, COVER).filter(|_| live) {
            Some(b) => p.image(&b, cover, R_SMALL),
            None => {
                p.fill(cover, R_SMALL, t.track, t.solid);
                p.icon(Icon::Note, cover.left + COVER / 2.0, cy, ICON, t.faint);
            }
        }
        let (title, sub) = match self.status {
            _ if live => (self.now.name.as_str(), self.now.artists.as_str()),
            Status::Ready => ("Nothing playing", "Pick a playlist"),
            // The banner says why, or on the playlists the header says it is connecting.
            Status::Failed => ("Nothing playing", ""),
            _ if self.view == View::Main => ("Nothing playing", ""),
            _ => ("Connecting\u{2026}", ""),
        };
        // The speaker's icon ends on the right edge, like the counts in the list.
        let speaker = icon_box(right - ICON / 2.0, cy);
        let tx = cover.right + 10.0;
        let spotify = live && !self.following_other() && self.now.uri.starts_with("spotify:track:");
        let mut edge = speaker.left;
        let plus = self.add_to().is_some().then(|| {
            let r = rect(edge - CTRL, speaker.top, CTRL, CTRL);
            edge = r.left;
            r
        });
        let add_now = (spotify && plus.is_none()).then(|| {
            let r = rect(edge - CTRL, speaker.top, CTRL, CTRL);
            edge = r.left;
            r
        });
        let like = spotify.then(|| {
            let r = rect(edge - CTRL, speaker.top, CTRL, CTRL);
            edge = r.left;
            r
        });
        let devices = dock_spotify.then(|| {
            let r = rect(edge - CTRL, speaker.top, CTRL, CTRL);
            edge = r.left;
            r
        });
        let tw = edge - 6.0 - tx;
        let ty = if sub.is_empty() { cy - 8.5 } else { cy - 17.0 };
        p.text(title, Font::BodyMedium, rect(tx, ty, tw, 17.0), t.text, Align::Left, true);
        p.text(sub, Font::Small, rect(tx, cy + 1.0, tw, 16.0), t.muted, Align::Left, true);
        if dock_spotify && !self.now.album_id.is_empty() {
            self.add(cover, Act::DockAlbum);
        }
        if dock_spotify && !self.now.artist_id.is_empty() {
            self.add(rect(tx, cy + 1.0, tw, 16.0), Act::DockArtist);
        }
        if let Some(r) = devices {
            self.button(p, t, r, Act::Devices, true);
            p.icon(Icon::Queue, r.left + CTRL / 2.0, cy, ICON, if self.hot(Act::Devices) { t.text } else { t.muted });
        }
        if let Some(r) = plus {
            self.button(p, t, r, Act::AddSong, !self.adding);
            let ink = if self.adding { t.muted.mix(t.dock, 0.55) } else if self.hot(Act::AddSong) { t.text } else { t.muted };
            p.icon(Icon::Plus, r.left + CTRL / 2.0, cy, ICON, ink);
        }
        if let Some(r) = add_now {
            self.button(p, t, r, Act::AddNow, !self.adding);
            let ink = if self.adding { t.muted.mix(t.dock, 0.55) } else if self.hot(Act::AddNow) { t.text } else { t.muted };
            p.icon(Icon::Plus, r.left + CTRL / 2.0, cy, ICON, ink);
        }
        if let Some(r) = like {
            self.button(p, t, r, Act::Like, true);
            let on = self.liked == Some(true);
            let ink = if on { t.accent_text } else if self.hot(Act::Like) { t.text } else { t.muted };
            p.icon(Icon::Heart, r.left + CTRL / 2.0, cy, ICON, ink);
        }
        let vol = match self.drag {
            Some((Act::Volume, v)) => v,
            _ => self.volume,
        };
        if self.vol_open && !self.hot(Act::VolumeMenu) {
            wash(p, t, speaker, false);
        }
        let can_vol = self.allows(Act::VolumeMenu);
        self.button(p, t, speaker, Act::VolumeMenu, can_vol);
        let ink = if !can_vol { t.muted.mix(t.dock, 0.55) } else if self.vol_open || self.hot(Act::VolumeMenu) { t.text } else { t.muted };
        p.icon(if vol <= 0.001 { Icon::Mute } else { Icon::Volume }, speaker.left + CTRL / 2.0, cy, ICON, ink);

        // 2. Seek: the bar across the full width, the time so far and the song's length under it.
        // It can be clicked or dragged; under the pointer it shows its handle.
        let sy = cover.bottom + 14.0;
        let timed = live && dur > 0.0 && self.allows(Act::Seek);
        let pos = match self.drag {
            Some((Act::Seek, v)) => v as f64 * dur,
            _ => self.now.position(now),
        };
        let frac = if timed { (pos / dur).clamp(0.0, 1.0) as f32 } else { 0.0 };
        self.seek_bar = (left, right);
        self.slider(p, t, (left, right), sy, frac, timed && self.hot(Act::Seek));
        if timed {
            self.add(rect(left - 6.0, sy - 8.0, right - left + 12.0, 16.0), Act::Seek);
        }
        let (elapsed, total) = if timed { (clock(pos), clock(dur)) } else { ("-:--".to_string(), "-:--".to_string()) };
        let ty = sy + 6.0;
        let ink = off(t.faint);
        p.text(&elapsed, Font::Tiny, rect(left, ty, 60.0, 13.0), ink, Align::Left, true);
        p.text(&total, Font::Tiny, rect(right - 60.0, ty, 60.0, 13.0), ink, Align::Right, true);

        // 3. The controls, evenly spread: play in the middle, and shuffle and repeat with their
        // icons on the ends of the seek bar.
        let cy = ty + 13.0 + 4.0 + PLAY / 2.0;
        let mid = WIDTH / 2.0;
        let gap = (right - left - ICON) / 4.0;
        let (first, last) = (left + ICON / 2.0, right - ICON / 2.0);
        let play = rect(mid - PLAY / 2.0, cy - PLAY / 2.0, PLAY, PLAY);
        // Shuffle and repeat: when on, the accent and a dot under the icon.
        let repeat = if self.now.repeat == 2 { Icon::RepeatOne } else { Icon::Repeat };
        for (cx, act, icon, on) in [(first, Act::Shuffle, Icon::Shuffle, self.now.shuffle), (last, Act::Repeat, repeat, self.now.repeat > 0)] {
            let on_btn = live && self.allows(act);
            self.button(p, t, icon_box(cx, cy), act, on_btn);
            let on = on_btn && on;
            p.icon(icon, cx, cy, ICON, if on { t.accent_text } else { off(t.muted) });
            if on {
                p.circle(cx, cy + 12.0, 1.5, t.accent_text, 1.0);
            }
        }
        for (cx, act, icon) in [(mid - gap, Act::Prev, Icon::Prev), (mid + gap, Act::Next, Icon::Next)] {
            let on_btn = live && self.allows(act);
            self.button(p, t, icon_box(cx, cy), act, on_btn);
            p.icon(icon, cx, cy, ICON, if on_btn { off(t.text) } else { t.text.mix(t.dock, 0.55) });
        }
        let can_play = live && self.allows(Act::Toggle);
        let fill = if can_play { self.solid(t, t.dock, Act::Toggle) } else { t.text.mix(t.dock, 0.55) };
        // The one round control.
        p.circle(mid, cy, PLAY / 2.0, fill, 1.0);
        let glyph = if live && !self.now.paused { Icon::Pause } else { Icon::Play };
        p.icon(glyph, mid, cy, 14.0, t.dock);
        if can_play {
            self.add(play, Act::Toggle);
        }
    }

    /// The volume pop-up, above the player's speaker button: mute, the slider and the level.
    fn volume_menu(&mut self, p: &Paint, t: &Theme, dock: f32) {
        let r = rect(WIDTH - INSET - POP_W, dock - INSET - POP_H, POP_W, POP_H);
        self.popover(p, t, r);
        self.pop = Some((r, self.hits.len()));
        let cy = r.top + POP_H / 2.0;
        let vol = match self.drag {
            Some((Act::Volume, v)) => v,
            _ => self.volume,
        };
        let mute = icon_box(r.left + INSET + CTRL / 2.0, cy);
        self.button(p, t, mute, Act::Mute, self.allows(Act::Mute));
        p.icon(if vol <= 0.001 { Icon::Mute } else { Icon::Volume }, mute.left + CTRL / 2.0, cy, ICON, if self.hot(Act::Mute) { t.text } else { t.muted });
        let (v0, v1) = (mute.right + 6.0, r.right - 12.0 - 30.0 - 6.0);
        self.vol_bar = (v0, v1);
        self.slider(p, t, (v0, v1), cy, vol.clamp(0.0, 1.0), true);
        if self.allows(Act::Volume) {
            self.add(rect(v0 - 6.0, cy - 10.0, v1 - v0 + 12.0, 20.0), Act::Volume);
        }
        let level = format!("{}%", (vol.clamp(0.0, 1.0) * 100.0).round() as u32);
        p.text(&level, Font::Tiny, rect(r.right - 12.0 - 30.0, cy - 7.0, 30.0, 14.0), t.faint, Align::Right, true);
    }

    /// A slider from `x.0` to `x.1`, filled to `frac`, with its handle when `handle`.
    fn slider(&self, p: &Paint, t: &Theme, x: (f32, f32), cy: f32, frac: f32, handle: bool) {
        p.fill(rect(x.0, cy - 2.0, x.1 - x.0, 4.0), 2.0, t.track, t.solid);
        let fx = x.0 + (x.1 - x.0) * frac;
        if frac > 0.0 {
            p.fill(rect(x.0, cy - 2.0, (fx - x.0).max(4.0), 4.0), 2.0, t.accent, 1.0);
        }
        if handle {
            p.circle(fx.clamp(x.0 + 6.0, x.1 - 6.0), cy, 6.0, t.text, 1.0);
        }
    }

    // ---- Signed out -----------------------------------------------------------------------------

    /// The screen before the library: what signing in takes, waiting for the browser, the player
    /// starting or failing to. Laid out like the other screens: content from the top, under the
    /// header, and the one action pinned to the foot of the flyout.
    fn signin(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        let x = EDGE;
        let w = ROW_END - x;
        let mut y = top + 20.0;
        let para = |p: &Paint, y: &mut f32, text: &str, font: Font, ink: Rgb| {
            let h = p.g.measure(text, font, w).1.ceil();
            p.text(text, font, rect(x, *y, w, h + 4.0), ink, Align::Left, false);
            *y += h;
        };
        let failed_msg;
        // Signed out, the header's "Sign in" is the title.
        let (title, body, action): (&str, &str, Option<(&str, Act, bool)>) = match self.status {
            Status::Waiting => (
                "Finish in your browser",
                "Aux signs in by itself once you\u{2019}re done.",
                Some(("Cancel", Act::Cancel, false)),
            ),
            Status::Starting => ("Starting\u{2026}", "", None),
            Status::Failed => {
                failed_msg = if self.status_msg.is_empty() { "Something went wrong.".to_string() } else { self.status_msg.clone() };
                ("The player can\u{2019}t start", failed_msg.as_str(), Some(("Try again", Act::Retry, true)))
            }
            _ => ("", "", Some(("Sign in", Act::SignIn, true))),
        };
        if !title.is_empty() {
            p.text(title, Font::Title, rect(x, y, w, 22.0), t.text, Align::Left, true);
            y += 30.0;
            para(p, &mut y, body, Font::Body, t.muted);
        }

        if self.status == Status::SignedOut {
            // What it takes, as numbered steps like the browser page's.
            p.text("You\u{2019}ll need", Font::Small, rect(x, y, w, 16.0), t.faint, Align::Left, true);
            y += 26.0;
            let items = [
                ("Spotify Premium", "Free accounts can\u{2019}t play in Aux."),
                ("A Spotify app of your own", "Free. Your browser shows you how."),
            ];
            let (tx, tw) = (TEXT_X, ROW_END - TEXT_X);
            for (i, (head, note)) in items.iter().enumerate() {
                let n = rect(x, y - 3.0, SLOT, SLOT);
                p.fill(n, R_CTRL, t.track, t.solid);
                p.text(&(i + 1).to_string(), Font::Label, n, t.text, Align::Center, true);
                p.text(head, Font::BodyMedium, rect(tx, y, tw, 22.0), t.text, Align::Left, true);
                let nh = p.g.measure(note, Font::Small, tw).1.ceil();
                p.text(note, Font::Small, rect(tx, y + 23.0, tw, nh + 4.0), t.muted, Align::Left, false);
                y += 23.0 + nh + 16.0;
            }
            if !self.status_msg.is_empty() {
                y += 2.0;
                let msg = self.status_msg.clone();
                para(p, &mut y, &msg, Font::Small, t.bad);
            }
        }

        if let Some((label, act, solid)) = action {
            let r = rect(x, bottom - EDGE - 32.0, w, 32.0);
            if solid {
                p.fill(r, R_CTRL, self.solid(t, t.bg, act), 1.0);
                p.text(label, Font::Label, r, t.bg, Align::Center, true);
                self.add(r, act);
            } else {
                self.outlined(p, t, r, label, Font::Label, act);
            }
        }
    }

    // ---- Settings -------------------------------------------------------------------------------

    /// Two groups under one rule, as in AccountSwitcher: the look, then the
    /// options and the account. They are centred above the version and Quit, which are pinned to
    /// the foot of the flyout (as tall as on the playlists screen).
    fn settings(&mut self, p: &Paint, t: &Theme, top: f32, bottom: f32) {
        self.list_top = top;
        self.list_height = (bottom - HEADER - top).max(0.0);
        self.keep_in_range();
        let clip = rect(0.0, top, WIDTH, self.list_height);
        p.clip(clip);
        let account = self.account();
        let mut y = top + INSET - self.scroll;
        let label = |s: &str, y: f32, w: f32| p.text(s, Font::Body, rect(EDGE, y, w, SET_ROW), t.text, Align::Left, true);

        // Theme: the four words, the chosen one on a soft pill; no boxed track.
        label("Theme", y, 72.0);
        let names = ["System", "Light", "Dark", "Black"];
        let widths: Vec<f32> = names.iter().map(|n| p.g.measure(n, Font::Label, 100.0).0.ceil() + 12.0).collect();
        // The last word ends on the margin; its pill, like every hover fill, reaches 8 past it.
        const GAP: f32 = 2.0;
        let mut x = ROW_END + 8.0 - widths.iter().sum::<f32>() - GAP * 2.0;
        for (i, (name, w)) in names.iter().zip(&widths).enumerate() {
            let r = rect(x, y + (SET_ROW - 28.0) / 2.0, *w, 28.0);
            let act = Act::Theme(i as u8);
            let on = self.flags.theme == i as u8;
            if on {
                p.fill(r, R_CTRL, t.track, t.solid);
            } else {
                self.wash(p, t, r, act);
            }
            let ink = if on || self.hot(act) { t.text } else { t.muted };
            p.text(name, Font::Label, r, ink, Align::Center, true);
            self.add(r, act);
            x += w + GAP;
        }
        y += SET_ROW;

        // Accent: squares like the tick boxes under them, the chosen one ticked.
        label("Accent", y, 120.0);
        let n = gfx::ACCENTS.len();
        let step = 28.0;
        let cy = y + SET_ROW / 2.0;
        for (i, (c, _)) in gfx::ACCENTS.iter().enumerate() {
            let cx = ROW_END - 8.0 - (n - 1 - i) as f32 * step;
            let act = Act::Accent(i);
            let r = icon_box(cx, cy);
            self.wash(p, t, r, act);
            p.fill(rect(cx - 8.0, cy - 8.0, 16.0, 16.0), R_SMALL, *c, 1.0);
            if self.flags.accent == i {
                tick(p, cx, cy);
            }
            self.add(r, act);
        }
        y += SET_ROW;

        let tick_row = |ui: &mut Ui, y: f32, text: &str, act: Act, on: bool| {
            let row = rect(INSET, y, WIDTH - INSET * 2.0, SET_ROW);
            ui.wash(p, t, row, act);
            label(text, y, 200.0);
            tick_box(p, t, ROW_END, y + SET_ROW / 2.0, on, ui.hot(act));
            ui.add(row, act);
        };
        for (text, act, on) in [("Cover colour", Act::CoverColour, self.flags.cover_colour), ("Glass", Act::Glass, self.flags.glass)] {
            tick_row(self, y, text, act, on);
            y += SET_ROW;
        }

        y += INSET;
        p.fill(rect(EDGE, y, WIDTH - EDGE * 2.0, 1.0), 0.0, t.line, t.solid);
        y += 1.0 + INSET;

        let ticks = [
            // Short labels: "Song title" is the song's title on the taskbar widget.
            ("Song title", Act::BandText, self.flags.band_text),
            ("Scroll titles", Act::BandScroll, self.flags.band_scroll),
            ("Startup", Act::Startup, self.flags.startup),
            ("Media keys", Act::MediaKeys, self.flags.keys),
        ];
        for (text, act, on) in ticks {
            tick_row(self, y, text, act, on);
            y += SET_ROW;
        }

        label("Sort", y, 72.0);
        let names = ["Recent", "Custom"];
        let mut x = ROW_END + 8.0;
        for (i, name) in names.iter().enumerate().rev() {
            let w = p.g.measure(name, Font::Label, 100.0).0.ceil() + 12.0;
            x -= w;
            let r = rect(x, y + (SET_ROW - 28.0) / 2.0, w, 28.0);
            let act = Act::ListSort(i as u8);
            let on = self.list_sort == i as u8;
            if on {
                p.fill(r, R_CTRL, t.track, t.solid);
            } else {
                self.wash(p, t, r, act);
            }
            p.text(name, Font::Label, r, if on || self.hot(act) { t.text } else { t.muted }, Align::Center, true);
            self.add(r, act);
            x -= 2.0;
        }
        y += SET_ROW;

        // The keyboard shortcuts have a screen of their own, which the arrow says.
        let row = rect(INSET, y, WIDTH - INSET * 2.0, SET_ROW);
        self.wash(p, t, row, Act::Shortcuts);
        label(SHORTCUTS, y, 200.0);
        let ink = if self.hot(Act::Shortcuts) { t.text } else { t.muted };
        p.icon(Icon::Forward, ROW_END - ICON / 2.0, y + SET_ROW / 2.0, ICON, ink);
        self.add(row, Act::Shortcuts);
        y += SET_ROW;

        // The account: who is signed in, and Sign out as a quiet text button like Quit (not the
        // whole row, so a stray click on the name doesn't sign out).
        if account {
            // Spotify's own word for the plan, once it has said; Personal apps are often
            // not told.
            let mut plan = self.plan.clone();
            if let Some(c) = plan.get_mut(..1) {
                c.make_ascii_uppercase();
            }
            let who = if plan.is_empty() { "Spotify".to_string() } else { format!("Spotify {plan}") };
            let sw = 8.0 + p.g.measure("Sign out", Font::Label, 100.0).0.ceil() + 8.0;
            let b = rect(ROW_END + 8.0 - sw, y + (SET_ROW - 28.0) / 2.0, sw, 28.0);
            label(&who, y, b.left - 12.0 - EDGE);
            self.wash(p, t, b, Act::SignOut);
            let ink = if self.hot(Act::SignOut) { t.text } else { t.muted };
            p.text("Sign out", Font::Label, rect(b.left + 8.0, b.top, sw - 16.0 + 2.0, 28.0), ink, Align::Left, true);
            self.add(b, Act::SignOut);
            y += SET_ROW;
        }
        let row = rect(INSET, y, WIDTH - INSET * 2.0, SET_ROW);
        self.wash(p, t, row, Act::Uninstall);
            label(if self.uninstall_ask { "Confirm uninstall" } else { "Uninstall" }, y, 200.0);
        self.add(row, Act::Uninstall);
        p.unclip();
        self.scrollbar(p, t);
        // Footer: the version and Quit, on the same bar as the player on the other screens.
        let fy = bottom - HEADER;
        self.foot(p, t, fy - 1.0);
        // The version, which checks for an update when clicked (in the installed copy), with how
        // that went in its place.
        let version = match self.updates {
            Updates::Checking => "Checking\u{2026}".to_string(),
            Updates::UpToDate => concat!("Version ", env!("CARGO_PKG_VERSION"), ", up to date").to_string(),
            Updates::Off | Updates::Idle => concat!("Version ", env!("CARGO_PKG_VERSION")).to_string(),
        };
        let clickable = matches!(self.updates, Updates::Idle | Updates::UpToDate);
        let vw = p.g.measure(&version, Font::Small, 200.0).0.ceil();
        let vr = rect(EDGE - 8.0, fy + (HEADER - 28.0) / 2.0, vw + 16.0, 28.0);
        let hot = clickable && self.hot(Act::CheckUpdates);
        if clickable {
            self.wash(p, t, vr, Act::CheckUpdates);
        }
        p.text(&version, Font::Small, rect(EDGE, fy, vw + 2.0, HEADER), if hot { t.text } else { t.faint }, Align::Left, true);
        if clickable {
            self.add(vr, Act::CheckUpdates);
        }
        let qw = 8.0 + ICON + 6.0 + p.g.measure("Quit", Font::Label, 100.0).0.ceil() + 8.0;
        let quit = rect(ROW_END + 8.0 - qw, fy + (HEADER - 28.0) / 2.0, qw, 28.0);
        self.wash(p, t, quit, Act::Quit);
        // Quiet until under the pointer, like Sign out above.
        let ink = if self.hot(Act::Quit) { t.text } else { t.muted };
        p.icon(Icon::Power, quit.left + 8.0 + ICON / 2.0, fy + HEADER / 2.0, ICON, ink);
        p.text("Quit", Font::Label, rect(quit.left + 30.0, quit.top, qw - 30.0 - 8.0 + 2.0, 28.0), ink, Align::Left, true);
        self.add(quit, Act::Quit);
    }

    /// The user's own keyboard shortcuts: what each does and its keys, then a line on how to change
    /// them, or on what is wrong.
    fn shortcut_rows(&mut self, p: &Paint, t: &Theme, top: f32) {
        let mut y = top + INSET;
        for (i, name) in shortcuts::NAMES.iter().enumerate() {
            let act = Act::Shortcut(i);
            let row = rect(INSET, y, WIDTH - INSET * 2.0, ROW);
            let cy = y + ROW / 2.0;
            let waiting = self.shortcuts.waiting(i);
            if waiting && !self.hot(act) {
                wash(p, t, row, false);
            }
            self.wash(p, t, row, act);
            let w = p.g.measure(name, Font::Body, 200.0).0.ceil();
            p.text(name, Font::Body, rect(EDGE, y, w + 2.0, ROW), t.text, Align::Left, true);
            self.add(row, act);

            let caps = self.shortcuts.caps(i);
            let mut right = ROW_END;
            // The word, not a cross, which could be taken for cancelling. The keys held need its place.
            if waiting && caps.is_empty() && self.shortcuts.is_set(i) {
                let clear = Act::ClearShortcut(i);
                let cw = 8.0 + p.g.measure("Clear", Font::Label, 100.0).0.ceil() + 8.0;
                let b = rect(ROW_END + 8.0 - cw, cy - CTRL / 2.0, cw, CTRL);
                self.button(p, t, b, clear, true);
                p.text("Clear", Font::Label, b, if self.hot(clear) { t.text } else { t.muted }, Align::Center, true);
                right = b.left - 4.0;
            }
            let left = EDGE + w + 8.0;
            let word = |s: &str, right: f32, ink: Rgb| p.text(s, Font::Label, rect(left, y, right - left, ROW), ink, Align::Right, true);
            if waiting && caps.is_empty() {
                word("Press keys", right, t.accent_text);
            } else if waiting {
                // More to come after those held.
                word("\u{2026}", right, t.accent_text);
                key_caps(p, t, &caps, left, right - 16.0, cy, false);
            } else if caps.is_empty() {
                word("Add", right, if self.hot(act) { t.text } else { t.muted });
            } else {
                key_caps(p, t, &caps, left, right, cy, self.shortcuts.refused(i));
            }
            y += ROW;
        }
        let (note, bad) = self.shortcuts.note();
        p.text(&note, Font::Small, rect(EDGE, y + 10.0, WIDTH - EDGE * 2.0, 64.0), if bad { t.bad } else { t.muted }, Align::Left, false);
    }
}

/// The keys of a shortcut as caps ending at `right`, in red when Windows won't give them to Aux. If
/// they don't fit after `left`, one cap has them all, cut short.
fn key_caps(p: &Paint, t: &Theme, keys: &[String], left: f32, right: f32, cy: f32, bad: bool) {
    const H: f32 = 20.0;
    const PAD: f32 = 5.0;
    const GAP: f32 = 3.0;
    // Fainter behind red, which has to stay readable on it in the light theme.
    let (ink, a) = if bad { (t.bad, 0.04) } else { (t.text, 0.08) };
    let cap = |s: &str, x: f32, w: f32| {
        let r = rect(x, cy - H / 2.0, w, H);
        p.fill(r, R_SMALL, ink, if t.dark { 0.12 } else { a });
        p.text(s, Font::Small, r, ink, Align::Center, true);
    };
    // A letter's cap is as wide as it is high.
    let widths: Vec<f32> = keys.iter().map(|k| (p.g.measure(k, Font::Small, 200.0).0.ceil() + PAD * 2.0).max(H)).collect();
    let all = widths.iter().sum::<f32>() + GAP * (keys.len() - 1) as f32;
    if all > right - left {
        let name = keys.join("+");
        let w = (p.g.measure(&name, Font::Small, 400.0).0.ceil() + PAD * 2.0).min(right - left);
        return cap(&name, right - w, w);
    }
    let mut x = right - all;
    for (k, w) in keys.iter().zip(widths) {
        cap(k, x, w);
        x += w + GAP;
    }
}

/// The one hover fill, for rows and buttons on any surface, and its stronger one while pressed.
fn wash(p: &Paint, t: &Theme, r: D2D_RECT_F, held: bool) {
    let a = if t.dark { 0.07 } else { 0.06 };
    p.fill(r, R_CTRL, t.text, if held { a * 2.0 } else { a });
}

/// The square an icon button takes up, centred on (cx, cy).
fn icon_box(cx: f32, cy: f32) -> D2D_RECT_F {
    rect(cx - CTRL / 2.0, cy - CTRL / 2.0, CTRL, CTRL)
}

/// What floats above the rest (the volume pop-up and messages): a raised surface with an edge and
/// a soft shadow.
fn popover(p: &Paint, t: &Theme, r: D2D_RECT_F) {
    for s in 1..=4 {
        let s = s as f32 * 1.5;
        let shadow = D2D_RECT_F { left: r.left - s, top: r.top - s + 3.0, right: r.right + s, bottom: r.bottom + s + 3.0 };
        p.fill(shadow, R_POP + s, Rgb(0), if t.dark { 0.06 } else { 0.035 });
    }
    p.fill(r, R_POP, if t.dark { t.dock.mix(t.text, 0.05) } else { Rgb(0xFFFFFF) }, 1.0);
    p.outline(r, R_POP, t.edge.mix(t.text, 0.06), 1.0, 1.0);
}

/// The tick on a filled 16-unit square: dark, which reads on every accent.
fn tick(p: &Paint, cx: f32, cy: f32) {
    p.polyline(&[(cx - 3.8, cy + 0.2), (cx - 1.1, cy + 2.9), (cx + 3.8, cy - 2.7)], Rgb(0x111113), 1.75);
}

/// A tick box whose right edge is at `right`, centred on `cy`: filled with the accent and ticked
/// when on, an outline (darker under the pointer) when off.
fn tick_box(p: &Paint, t: &Theme, right: f32, cy: f32, on: bool, hot: bool) {
    let r = rect(right - 16.0, cy - 8.0, 16.0, 16.0);
    if on {
        p.fill(r, R_SMALL, t.accent, 1.0);
        tick(p, right - 8.0, cy);
    } else {
        let edge = if hot { t.muted } else { t.faint };
        p.outline(r, R_SMALL, edge, 1.0, 1.0);
    }
}

fn clip_rect(r: D2D_RECT_F, c: D2D_RECT_F) -> D2D_RECT_F {
    D2D_RECT_F { left: r.left, right: r.right, top: r.top.max(c.top), bottom: r.bottom.min(c.bottom) }
}

fn thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// m:ss, or h:mm:ss for an hour or more.
pub fn clock(ms: f64) -> String {
    let s = (ms.max(0.0) / 1000.0).floor() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, (s / 60) % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}
