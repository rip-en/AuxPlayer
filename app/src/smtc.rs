//! Controls whatever player is open through Windows' own media controls (the ones behind the
//! volume flyout), so any program that publishes to them works: no account, no network.
//!
//! One worker thread owns every WinRT and COM object. Windows' events only signal it, and what it
//! has to say is queued for the main window, which is told with a posted message: the UI never
//! waits for a player. Reading a song and its cover can hang with the player, so that happens on
//! a short-lived thread of its own.

use std::collections::{HashMap, VecDeque};
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use windows::core::{implement, Interface, BOOL, GUID, HSTRING, PCWSTR, PWSTR};
use windows::Foundation::TypedEventHandler;
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession as Session, GlobalSystemMediaTransportControlsSessionManager as Manager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus as Status,
};
use windows::Media::MediaPlaybackAutoRepeatMode as Repeat;
use windows::Storage::Streams::{Buffer, DataReader, IRandomAccessStreamReference, InputStreamOptions};
use windows::Win32::Foundation::{CloseHandle, FILETIME, HANDLE, HWND, LPARAM, PROPERTYKEY, WPARAM};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppPBGRA, IWICImagingFactory, WICBitmapDitherTypeNone,
    WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICRect,
};
use windows::Win32::Media::Audio::{
    eRender, AudioSessionDisconnectReason, AudioSessionState, AudioSessionStateActive, AudioSessionStateExpired, EDataFlow, ERole,
    IAudioSessionControl, IAudioSessionControl2, IAudioSessionEvents, IAudioSessionEvents_Impl, IAudioSessionManager2,
    IAudioSessionNotification, IAudioSessionNotification_Impl, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    ISimpleAudioVolume, MMDeviceEnumerator, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::Storage::Packaging::Appx::GetPackageFamilyName;
use windows::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, Process32FirstW, Process32NextW, PROCESSENTRY32W, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::{
    GetProcessTimes, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::buttons::{self, Found, Kind};
use crate::json::{self, Value};

/// Players announce one change as several events; they are answered together after this long.
const SETTLE: Duration = Duration::from_millis(40);
/// How long any single answer from a player is waited for.
const PATIENCE: Duration = Duration::from_millis(1500);
/// How long a state waits for the song that goes with it, so a new title never shows the old times.
const SONG_WAIT: Duration = Duration::from_millis(300);
/// A cover or title that isn't there yet is looked for once more after this long.
const LATE: Duration = Duration::from_millis(1000);
/// How long after a seek a position far from where it went is taken for a late one.
const SEEK_HOLD: i64 = 2000;
/// The UI counts on by itself: a position is sent again only when it is this far off (ms).
const DRIFT: i64 = 400;
/// How long before its end a song the engine repeats goes back to its start (ms). Any later and
/// the player may be on its next song already.
const LOOP_LEAD: i64 = 700;
/// How long a press of a player's own button may take.
const PRESS: Duration = Duration::from_secs(5);
const SIZE_MAX: u32 = 256;
const COVER_BYTES_MAX: u64 = 16 * 1024 * 1024;

// ---- The API the app uses ----------------------------------------------------------------------

struct Running {
    tx: Sender<Ev>,
    alive: Arc<AtomicBool>,
    done: Receiver<()>,
}

static INBOX: Mutex<VecDeque<String>> = Mutex::new(VecDeque::new());
static ENGINE: Mutex<Option<Running>> = Mutex::new(None);

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A debug copy with AUX_FAKE_PLAYERS lists a stand-in player instead of the real Windows sessions.
fn fake_wanted() -> bool {
    cfg!(debug_assertions) && std::env::var_os("AUX_FAKE_PLAYERS").is_some()
}

const FAKE_ID: &str = "fake:wmp";
const FAKE_NAME: &str = "Windows Media Player";
const FAKE_TITLE: &str = "Silent SMTC Check";
const FAKE_ARTISTS: &str = "Test";

fn fake_players(paused: bool) -> String {
    format!(
        "{{\"t\":\"players\",\"items\":[{{\"id\":{},\"name\":{},\"title\":{},\"artists\":{},\"img\":\"\",\"paused\":{}}}]}}",
        js(FAKE_ID),
        js(FAKE_NAME),
        js(FAKE_TITLE),
        js(FAKE_ARTISTS),
        paused
    )
}

fn fake_state(paused: bool) -> String {
    format!(
        "{{\"t\":\"state\",\"active\":true,\"pos\":0,\"ctx\":{},\"uri\":{},\"name\":{},\"artists\":{},\"img\":\"\",\"paused\":{},\"dur\":180000,\
\"shuffle\":false,\"repeat\":0,\"can\":{{\"toggle\":true,\"prev\":true,\"next\":true,\"seek\":false,\"shuffle\":false,\"repeat\":false,\"volume\":false}},\
\"by\":{{\"shuffle\":\"\",\"repeat\":\"\"}}}}",
        js(FAKE_ID),
        js(&format!("{FAKE_ID}|{FAKE_TITLE}|{FAKE_ARTISTS}")),
        js(FAKE_TITLE),
        js(FAKE_ARTISTS),
        paused
    )
}

/// Lists one stand-in player and answers select and toggle, so an e2e copy can follow it without
/// touching the real media sessions on this PC.
fn run_fake(out: Out, rx: Receiver<Ev>) {
    let mut selected = false;
    let mut paused = false;
    out.post(fake_players(paused));
    loop {
        match rx.recv() {
            Ok(Ev::Stop) | Err(_) => break,
            Ok(Ev::Cmd(text)) => {
                let Some(v) = json::parse(&text) else { continue };
                match v.get("t").and_then(Value::str).unwrap_or("") {
                    "watch" => out.post(fake_players(paused)),
                    "select" if v.get("id").and_then(Value::str) == Some(FAKE_ID) => {
                        selected = true;
                        out.post(fake_state(paused));
                    }
                    "toggle" if selected => {
                        paused = !paused;
                        out.post(fake_players(paused));
                        out.post(fake_state(paused));
                    }
                    _ => {}
                }
            }
            Ok(_) => {}
        }
    }
}

fn start_engine(notify: HWND, msg: u32, worker: impl FnOnce(Out, Sender<Ev>, Receiver<Ev>) + Send + 'static) {
    let (tx, rx) = channel();
    let (done_tx, done) = channel();
    let alive = Arc::new(AtomicBool::new(true));
    let out = Out { notify: notify.0 as usize, msg, alive: alive.clone() };
    let failed = out.clone();
    let worker_tx = tx.clone();
    let spawned = std::thread::Builder::new().name("engine".into()).spawn(move || {
        // Dropped when the thread ends, which is what `stop` waits for.
        let _done = done_tx;
        worker(out, worker_tx, rx);
    });
    match spawned {
        Ok(_) => *lock(&ENGINE) = Some(Running { tx, alive, done }),
        Err(_) => failed.failed("Couldn’t start the player engine."),
    }
}

/// Starts the engine. Its messages are announced to `notify` with `msg` and read with `next_message`.
pub fn start(notify: HWND, msg: u32) {
    stop();
    if fake_wanted() {
        start_engine(notify, msg, |out, _tx, rx| run_fake(out, rx));
        return;
    }
    start_engine(notify, msg, run);
}

/// Stops the engine. Nothing it still had to say arrives afterwards.
pub fn stop() {
    let Some(e) = lock(&ENGINE).take() else { return };
    let _ = e.tx.send(Ev::Stop);
    {
        let mut q = lock(&INBOX);
        e.alive.store(false, Ordering::Relaxed);
        q.clear();
    }
    // Normally a few ms. Never long: a quit mustn't wait for a stuck Windows service.
    let _ = e.done.recv_timeout(Duration::from_millis(500));
}

/// Sends a JSON command to the engine.
pub fn send(json: String) {
    if let Some(e) = &*lock(&ENGINE) {
        let _ = e.tx.send(Ev::Cmd(json));
    }
}

/// The next message from the engine, as JSON text.
pub fn next_message() -> Option<String> {
    lock(&INBOX).pop_front()
}

#[derive(Clone)]
struct Out {
    notify: usize,
    msg: u32,
    alive: Arc<AtomicBool>,
}

impl Out {
    fn post(&self, text: String) {
        let mut q = lock(&INBOX);
        // Checked under the queue's lock, so a stopped engine can't talk into the next one's queue.
        if self.alive.load(Ordering::Relaxed) {
            q.push_back(text);
            unsafe {
                let _ = PostMessageW(Some(HWND(self.notify as *mut _)), self.msg, WPARAM(0), LPARAM(0));
            }
        }
    }
    fn failed(&self, why: &str) {
        self.post(format!("{{\"t\":\"engineFailed\",\"msg\":{}}}", js(why)));
    }
    fn error(&self, why: &str) {
        self.post(format!("{{\"t\":\"error\",\"msg\":{}}}", js(why)));
    }
}

// ---- Pure helpers ------------------------------------------------------------------------------

/// `s` as a JSON string, quotes included.
fn js(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for chunk in data.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |n, (i, &b)| n | (b as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                out.push(ABC[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

/// Windows' clock in ms since 1601, the scale players' timelines use.
fn now_ms() -> i64 {
    const TO_1970: i64 = 11_644_473_600_000;
    SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64) + TO_1970
}

/// A player's own word on where the song is: position and when that was true (ms).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Report {
    pos: i64,
    at: i64,
}

/// Where the song is now. Many players report a position only now and then, and some never do:
/// BitChord says 0 whenever it is paused or resumed, and otherwise only how long each song is.
/// So the position is counted on from what is known, and a report is checked before it is believed.
#[derive(Clone, Copy, Debug, Default)]
struct Clock {
    pos: i64,
    at: i64,
    dur: i64,
    playing: bool,
    rate: f64,
    seen: Option<Report>,
    /// When the user last seeked, until the player confirms it.
    seeked: Option<i64>,
    /// When it was last paused or resumed, and when this song began as far as known.
    flipped: i64,
    began: i64,
    /// It has reported a position other than 0; or a 0 that can't have been true.
    honest: bool,
    mute: bool,
}

impl Clock {
    fn pos(&self, now: i64) -> i64 {
        let gone = if self.playing { ((now - self.at).max(0) as f64 * self.rate) as i64 } else { 0 };
        let p = self.pos.saturating_add(gone).max(0);
        if self.dur > 0 {
            p.min(self.dur)
        } else {
            p
        }
    }

    fn update(&mut self, report: Report, playing: bool, rate: f64, dur: i64, now: i64) {
        let est = self.pos(now);
        if playing != self.playing {
            self.flipped = now;
        }
        let fresh = self.seen != Some(report);
        let other_song = self.dur > 0 && (dur - self.dur).abs() > 1500;
        if fresh && self.hollow(report, playing, est, now) && !other_song {
            self.seen = Some(report);
            self.mute = true;
        } else if fresh {
            // Some players leave the time empty (the year 1601) or get it wrong: then it's true now.
            const DAY: i64 = 86_400_000;
            let at = if (now - DAY..=now).contains(&report.at) { report.at } else { now };
            let honest = self.honest || report.pos > 0;
            let began = at - report.pos;
            let mut new = Clock { pos: report.pos, at, dur, playing, rate, seen: Some(report), seeked: None, began, honest, ..*self };
            if new.outdated(now) {
                new.restart(now);
                new.mute = true;
            }
            let believed = match self.seeked {
                Some(t) if (new.pos(now) - est).abs() > 1500 => {
                    if at < t {
                        // From before the seek: never to be believed.
                        self.seen = Some(report);
                    }
                    at >= t && now - t > SEEK_HOLD
                }
                _ => true,
            };
            if believed {
                *self = new;
                return;
            }
        } else if other_song && now - report.at > 3000 {
            // Another song, though its position wasn't reported.
            *self = Clock { dur, playing, rate, mute: true, ..*self };
            self.restart(now);
            return;
        }
        self.dur = dur;
        if playing != self.playing || rate != self.rate {
            *self = Clock { pos: est, at: now, playing, rate, ..*self };
        }
    }

    /// A 0 that only comes with pausing or resuming, from a player that never said anything else.
    fn hollow(&self, r: Report, playing: bool, est: i64, now: i64) -> bool {
        // Played again from its end is the one time it is true.
        let replay = playing && est > self.dur - 3000;
        r.pos == 0 && !self.honest && self.seen.is_some() && self.dur > 0 && est > 1000 && !replay && now - self.flipped < 1000
    }

    /// The last report would put the song past its end, so it was about an earlier one.
    fn outdated(&self, now: i64) -> bool {
        self.seen.is_some_and(|r| {
            self.dur > 0 && self.playing && r.at > 0 && r.pos as f64 + (now - r.at) as f64 * self.rate > self.dur as f64 + 2000.0
        })
    }

    fn restart(&mut self, now: i64) {
        *self = Clock { pos: 0, at: now, began: now, seeked: None, ..*self };
    }

    /// The title changed. When a player doesn't report positions, that is all there is to tell a
    /// new song by if it is just as long as the last.
    fn new_song(&mut self, now: i64) {
        if (self.mute || self.outdated(now)) && now - self.began > 3000 {
            self.restart(now);
        }
    }

    fn seek(&mut self, to: i64, now: i64) {
        self.pos = to;
        self.at = now;
        self.seeked = Some(now);
    }
}

/// What choosing a player needs to know of it.
struct Candidate<'a> {
    id: &'a str,
    playing: bool,
    /// When it last started or stopped playing, as a running number.
    since: u64,
}

/// The player to control. `selected` is the user's choice and when it was made; it is cleared once
/// another player takes over, so that one stays when it is paused.
fn choose(all: &[Candidate], selected: &mut Option<(String, u64)>, current: Option<&str>, windows: Option<&str>) -> Option<String> {
    let open = |id: &str| all.iter().find(|c| c.id == id);
    // Equal when both were already playing at the start: then Windows' choice counts.
    let latest = all.iter().filter(|c| c.playing).max_by_key(|c| (c.since, Some(c.id) == windows));
    if let Some((id, when)) = selected {
        match open(id) {
            Some(s) if s.playing || latest.is_none_or(|l| l.since <= s.since.max(*when)) => return Some(id.clone()),
            _ => *selected = None,
        }
    }
    latest
        .or_else(|| current.and_then(open))
        .or_else(|| windows.and_then(open))
        .or(all.first())
        .map(|c| c.id.to_string())
}

/// Whether this media session belongs to Aux's own hidden Spotify player.
/// Windows often names that session after Edge's WebView2 (`msedgewebview2.exe`), not Aux,
/// and the song title is the hidden page's title, "Aux player".
fn ours(aumid: &str) -> bool {
    let a = aumid.to_ascii_lowercase();
    a.contains("auxplayer") || a.contains("aux.localhost")
}

fn ours_session(aumid: &str, title: &str) -> bool {
    ours(aumid) || (aumid.to_ascii_lowercase().contains("msedgewebview2") && title.eq_ignore_ascii_case("Aux player"))
}

fn webview2(aumid: &str) -> bool {
    aumid.to_ascii_lowercase().contains("msedgewebview2")
}

/// The last part of an app id, without ".exe".
fn last_part(aumid: &str) -> &str {
    let last = aumid.rsplit(['\\', '/', '!']).next().unwrap_or(aumid);
    match last.len().checked_sub(4).and_then(|n| Some((last.get(..n)?, last.get(n..)?))) {
        Some((stem, ext)) if ext.eq_ignore_ascii_case(".exe") && !stem.is_empty() => stem,
        _ => last.rsplit('.').next().unwrap_or(last),
    }
}

fn is_exe(aumid: &str) -> bool {
    aumid.to_ascii_lowercase().ends_with(".exe")
}

/// The first letter in upper case, unless the program's name mixes cases on purpose ("iTunes").
fn capital(name: &str) -> String {
    let mut c = name.chars();
    match c.next() {
        Some(f) if !name.chars().any(char::is_uppercase) => f.to_uppercase().chain(c).collect(),
        _ => name.to_string(),
    }
}

/// The names (lower case, without ".exe") a player's program may have, going by its app id:
/// "Chrome" and "Chrome.UserData.Profile1" are chrome.exe, "com.squirrel.Discord.Discord" discord.exe.
fn exe_names(aumid: &str) -> Vec<String> {
    let mut names = vec![last_part(aumid).to_lowercase()];
    if !is_exe(aumid) {
        names.extend(aumid.split('.').next().map(str::to_lowercase));
    }
    names
}

/// How many processes up from `pid` the wanted player is; `hit` says whether a process is the
/// wanted player (true) or another open one (false), which then owns what it started.
fn distance(mut pid: u32, parent: impl Fn(u32) -> Option<u32>, hit: impl Fn(u32) -> Option<bool>) -> Option<u32> {
    for d in 0..16 {
        match hit(pid) {
            Some(true) => return Some(d),
            Some(false) => return None,
            None => pid = parent(pid)?,
        }
    }
    None
}

/// The part of a cover to show, as x, y and side: its middle square. Spotify's desktop program
/// frames the cover and puts its logo below it, so there only the cover itself is taken.
fn crop(aumid: &str, w: u32, h: u32) -> (u32, u32, u32) {
    let spotify = aumid.eq_ignore_ascii_case("spotify.exe") || aumid.starts_with("SpotifyAB.");
    if spotify && (w, h) == (300, 300) {
        return (33, 0, 234);
    }
    let side = w.min(h);
    ((w - side) / 2, (h - side) / 2, side)
}

// ---- Events ------------------------------------------------------------------------------------

enum Ev {
    Stop,
    Cmd(String),
    /// Players came or went.
    Sessions,
    /// Windows' own choice of player changed.
    Current,
    /// Of the player bound as this number: its song, or its playback or timeline.
    Song(u64),
    Playback(u64),
    Fetched(u64, Fetched),
    /// The shuffle and repeat buttons in a player's window.
    Buttons(u64, Found),
    /// The command with this number was accepted or refused.
    Done(u64, bool),
    Volume,
    /// The sound sessions, or the devices they are on, changed.
    Sounds,
    Devices,
}

/// Waits for a WinRT operation, but not for long: players hang, or go while they are asked.
macro_rules! wait {
    ($op:expr) => {
        $op.ok().and_then(|op| {
            let (tx, rx) = channel();
            let asked = op.when(move |_| {
                let _ = tx.send(());
            });
            if asked.is_ok() && rx.recv_timeout(PATIENCE).is_ok() {
                op.GetResults().ok()
            } else {
                let _ = op.Cancel();
                None
            }
        })
    };
}

// ---- Reading a song, on its own thread ---------------------------------------------------------

/// Who a player is: found out once, with its first song.
struct Identity {
    name: String,
    exes: Vec<String>,
    /// The package's family name, for a packaged app.
    family: Option<String>,
}

struct Song {
    title: String,
    artists: String,
    cover: Option<Vec<u8>>,
}

struct Fetched {
    who: Option<Identity>,
    song: Option<Song>,
}

fn fetch(session: &Session, aumid: &str, who: bool) -> Fetched {
    let song = wait!(session.TryGetMediaPropertiesAsync()).map(|p| {
        let text = |s: windows::core::Result<HSTRING>| s.map(|s| s.to_string_lossy()).unwrap_or_default();
        let mut artists = text(p.Artist());
        if artists.is_empty() {
            artists = text(p.AlbumArtist());
        }
        Song { title: text(p.Title()), artists, cover: p.Thumbnail().ok().and_then(|t| read_cover(&t)) }
    });
    Fetched { who: who.then(|| identify(aumid)), song }
}

fn read_cover(from: &IRandomAccessStreamReference) -> Option<Vec<u8>> {
    let stream = wait!(from.OpenReadAsync())?;
    let size = stream.Size().ok().filter(|s| (1..=COVER_BYTES_MAX).contains(s))? as u32;
    let mut out = Vec::new();
    while (out.len() as u32) < size {
        let left = size - out.len() as u32;
        let part = Buffer::Create(left).ok().and_then(|b| wait!(stream.ReadAsync(&b, left, InputStreamOptions::None)))?;
        let mut bytes = vec![0; part.Length().ok()?.min(left) as usize];
        if bytes.is_empty() {
            // Cut short: half a cover isn't worth showing.
            return None;
        }
        DataReader::FromBuffer(&part).ok()?.ReadBytes(&mut bytes).ok()?;
        out.append(&mut bytes);
    }
    let _ = stream.Close();
    Some(out)
}

fn identify(aumid: &str) -> Identity {
    let mut exes = exe_names(aumid);
    // The Start menu knows packaged apps, and programs whose id says nothing (Firefox's is a number).
    let mut shown = None;
    if !is_exe(aumid) {
        let path = HSTRING::from(format!("shell:AppsFolder\\{aumid}"));
        if let Ok(item) = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem2>(&path, None) } {
            shown = unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY) }.ok().and_then(take_pwstr);
            /// PKEY_Link_TargetParsingPath: the program a Start menu entry opens.
            const TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
            if let Some(target) = unsafe { item.GetString(&TARGET) }.ok().and_then(take_pwstr) {
                let stem = last_part(&target).to_lowercase();
                // Everything the user starts is Explorer's child.
                if is_exe(&target) && stem != "explorer" {
                    exes.push(stem);
                }
            }
        }
    }
    let name = shown
        .or_else(|| {
            let pid = processes().into_iter().find(|(_, p)| exes.contains(&p.exe))?.0;
            describe(&with_process(pid, image_path)?)
        })
        .unwrap_or_else(|| last_part(aumid).to_string());
    Identity { name: capital(&name), exes, family: aumid.split_once('!').map(|(family, _)| family.to_string()) }
}

/// Takes over a string Windows allocated; nothing if it is blank.
fn take_pwstr(p: PWSTR) -> Option<String> {
    if p.is_null() {
        return None;
    }
    let s = String::from_utf16_lossy(unsafe { p.as_wide() });
    unsafe { CoTaskMemFree(Some(p.0 as *const c_void)) };
    Some(s.trim().to_string()).filter(|s| !s.is_empty())
}

/// A program's description, or its product name, from its version information.
fn describe(path: &str) -> Option<String> {
    unsafe {
        let path = HSTRING::from(path);
        let len = GetFileVersionInfoSizeW(&path, None);
        if len == 0 {
            return None;
        }
        // u32s, for the alignment.
        let mut data = vec![0u32; (len as usize).div_ceil(4)];
        GetFileVersionInfoW(&path, None, len, data.as_mut_ptr() as *mut c_void).ok()?;
        let query = |what: &str| -> Option<(*const u16, usize)> {
            let (mut p, mut n) = (std::ptr::null_mut(), 0u32);
            let ok = VerQueryValueW(data.as_ptr() as *const c_void, &HSTRING::from(what), &mut p, &mut n);
            (ok.as_bool() && !p.is_null() && n > 0).then_some((p as *const u16, n as usize))
        };
        // The first language it is in, given in bytes; US English if it doesn't say.
        let lang = match query("\\VarFileInfo\\Translation") {
            Some((p, n)) if n >= 4 => (p.read_unaligned(), p.add(1).read_unaligned()),
            _ => (0x0409, 0x04b0),
        };
        ["FileDescription", "ProductName"].iter().find_map(|field| {
            let (p, n) = query(&format!("\\StringFileInfo\\{:04x}{:04x}\\{field}", lang.0, lang.1))?;
            let text = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let text = text.split('\0').next()?.trim();
            (!text.is_empty()).then(|| text.to_string())
        })
    }
}

// ---- Processes ---------------------------------------------------------------------------------

struct Process {
    parent: u32,
    /// Lower case, without ".exe".
    exe: String,
}

fn processes() -> HashMap<u32, Process> {
    let mut all = HashMap::new();
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return all };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more {
            let len = e.szExeFile.iter().position(|&c| c == 0).unwrap_or(e.szExeFile.len());
            let exe = String::from_utf16_lossy(&e.szExeFile[..len]).to_lowercase();
            let exe = exe.strip_suffix(".exe").unwrap_or(&exe).to_string();
            all.insert(e.th32ProcessID, Process { parent: e.th32ParentProcessID, exe });
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
    }
    all
}

fn with_process<T>(pid: u32, f: impl FnOnce(HANDLE) -> Option<T>) -> Option<T> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let r = f(h);
        let _ = CloseHandle(h);
        r
    }
}

pub fn exe_path(pid: u32) -> Option<String> {
    with_process(pid, image_path)
}

fn image_path(h: HANDLE) -> Option<String> {
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    unsafe { QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len) }.ok()?;
    Some(String::from_utf16_lossy(buf.get(..len as usize)?))
}

fn family(h: HANDLE) -> Option<String> {
    let mut buf = [0u16; 256];
    let mut len = buf.len() as u32;
    // The length counts the closing zero.
    let ok = unsafe { GetPackageFamilyName(h, &mut len, Some(PWSTR(buf.as_mut_ptr()))) }.is_ok();
    ok.then(|| buf.get(..(len as usize).checked_sub(1)?).map(String::from_utf16_lossy)).flatten()
}

fn born(h: HANDLE) -> Option<u64> {
    let mut t = [FILETIME::default(); 4];
    let [created, exited, kernel, user] = &mut t;
    unsafe { GetProcessTimes(h, created, exited, kernel, user) }.ok()?;
    Some((t[0].dwHighDateTime as u64) << 32 | t[0].dwLowDateTime as u64)
}

// ---- Volume ------------------------------------------------------------------------------------

#[implement(IAudioSessionEvents)]
struct SoundEvents(Sender<Ev>);

impl IAudioSessionEvents_Impl for SoundEvents_Impl {
    fn OnDisplayNameChanged(&self, _: &PCWSTR, _: *const GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnIconPathChanged(&self, _: &PCWSTR, _: *const GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnSimpleVolumeChanged(&self, _: f32, _: BOOL, _: *const GUID) -> windows::core::Result<()> {
        let _ = self.0.send(Ev::Volume);
        Ok(())
    }
    fn OnChannelVolumeChanged(&self, _: u32, _: *const f32, _: u32, _: *const GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnGroupingParamChanged(&self, _: *const GUID, _: *const GUID) -> windows::core::Result<()> {
        Ok(())
    }
    fn OnStateChanged(&self, state: AudioSessionState) -> windows::core::Result<()> {
        if state == AudioSessionStateExpired {
            let _ = self.0.send(Ev::Sounds);
        }
        Ok(())
    }
    fn OnSessionDisconnected(&self, _: AudioSessionDisconnectReason) -> windows::core::Result<()> {
        let _ = self.0.send(Ev::Sounds);
        Ok(())
    }
}

#[implement(IAudioSessionNotification)]
struct SoundCreated(Sender<Ev>);

impl IAudioSessionNotification_Impl for SoundCreated_Impl {
    fn OnSessionCreated(&self, _: windows::core::Ref<IAudioSessionControl>) -> windows::core::Result<()> {
        let _ = self.0.send(Ev::Sounds);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct DeviceEvents(Sender<Ev>);

impl DeviceEvents_Impl {
    fn changed(&self) -> windows::core::Result<()> {
        let _ = self.0.send(Ev::Devices);
        Ok(())
    }
}

impl IMMNotificationClient_Impl for DeviceEvents_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> windows::core::Result<()> {
        self.changed()
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> windows::core::Result<()> {
        self.changed()
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> windows::core::Result<()> {
        self.changed()
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, _: ERole, _: &PCWSTR) -> windows::core::Result<()> {
        // Programs that follow it open a new session, which is announced by itself.
        Ok(())
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> windows::core::Result<()> {
        Ok(())
    }
}

/// A playing device, watched for new sound sessions.
struct Device {
    manager: IAudioSessionManager2,
    created: IAudioSessionNotification,
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe {
            let _ = self.manager.UnregisterSessionNotification(&self.created);
        }
    }
}

/// One of the controlled player's sound sessions.
struct Sound {
    control: IAudioSessionControl,
    volume: ISimpleAudioVolume,
    events: IAudioSessionEvents,
}

impl Drop for Sound {
    fn drop(&mut self) {
        unsafe {
            let _ = self.control.UnregisterAudioSessionNotification(&self.events);
        }
    }
}

struct Audio {
    enumerator: IMMDeviceEnumerator,
    events: IMMNotificationClient,
    devices: Vec<Device>,
}

impl Drop for Audio {
    fn drop(&mut self) {
        unsafe {
            let _ = self.enumerator.UnregisterEndpointNotificationCallback(&self.events);
        }
    }
}

impl Audio {
    fn new(tx: &Sender<Ev>) -> windows::core::Result<Audio> {
        unsafe {
            let enumerator: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let events: IMMNotificationClient = DeviceEvents(tx.clone()).into();
            enumerator.RegisterEndpointNotificationCallback(&events)?;
            let mut audio = Audio { enumerator, events, devices: Vec::new() };
            // Every device, not just the default one: a program can play to another.
            let all = audio.enumerator.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
            for i in 0..all.GetCount()? {
                let Ok(manager) = all.Item(i).and_then(|d| d.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)) else { continue };
                let created: IAudioSessionNotification = SoundCreated(tx.clone()).into();
                let _ = manager.RegisterSessionNotification(&created);
                audio.devices.push(Device { manager, created });
            }
            Ok(audio)
        }
    }

    /// The sound sessions that belong to `wanted`, those making sound first. Players often play
    /// from a child process; the nearest ones up the tree count.
    fn sounds(&self, wanted: &Identity, others: &[&Identity], tx: &Sender<Ev>) -> Vec<Sound> {
        let procs = processes();
        let is = |who: &Identity, pid: u32| match &who.family {
            Some(f) => with_process(pid, family).is_some_and(|p| p == *f),
            None => procs.get(&pid).is_some_and(|p| who.exes.contains(&p.exe)),
        };
        let hit = |pid: u32| {
            if is(wanted, pid) {
                Some(true)
            } else {
                others.iter().any(|o| is(o, pid)).then_some(false)
            }
        };
        let parent = |pid: u32| {
            let up = procs.get(&pid)?.parent;
            // A parent that ended may have left its number to a newer process.
            (with_process(up, born)? <= with_process(pid, born)?).then_some(up)
        };
        let mut found: Vec<(u32, bool, IAudioSessionControl)> = Vec::new();
        for device in &self.devices {
            unsafe {
                let Ok(list) = device.manager.GetSessionEnumerator() else { continue };
                for i in 0..list.GetCount().unwrap_or(0) {
                    let Ok(control) = list.GetSession(i) else { continue };
                    let state = control.GetState().unwrap_or(AudioSessionStateExpired);
                    let pid = control.cast::<IAudioSessionControl2>().and_then(|c| c.GetProcessId()).unwrap_or(0);
                    if pid == 0 || state == AudioSessionStateExpired {
                        continue;
                    }
                    if let Some(d) = distance(pid, parent, hit) {
                        found.push((d, state != AudioSessionStateActive, control));
                    }
                }
            }
        }
        found.sort_by_key(|(d, silent, _)| (*d, *silent));
        let nearest = found.first().map_or(0, |f| f.0);
        found
            .into_iter()
            .take_while(|f| f.0 == nearest)
            .filter_map(|(_, _, control)| {
                let volume = control.cast().ok()?;
                let events: IAudioSessionEvents = SoundEvents(tx.clone()).into();
                unsafe { control.RegisterAudioSessionNotification(&events) }.ok()?;
                Some(Sound { control, volume, events })
            })
            .collect()
    }
}

// ---- Covers ------------------------------------------------------------------------------------

/// Decodes a cover to `size`×`size` premultiplied BGRA.
fn decode(bytes: &[u8], aumid: &str, size: u32) -> windows::core::Result<Vec<u8>> {
    unsafe {
        let wic: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_ALL)?;
        let stream = wic.CreateStream()?;
        stream.InitializeFromMemory(bytes)?;
        let frame = wic.CreateDecoderFromStream(&stream, std::ptr::null(), WICDecodeMetadataCacheOnDemand)?.GetFrame(0)?;
        let (mut w, mut h) = (0, 0);
        frame.GetSize(&mut w, &mut h)?;
        // A tiny file can claim to be enormous.
        if !(1..=8192).contains(&w) || !(1..=8192).contains(&h) {
            return Err(windows::Win32::Foundation::E_INVALIDARG.into());
        }
        // Premultiplied before scaling, so transparent pixels don't bleed their colour.
        let bgra = wic.CreateFormatConverter()?;
        bgra.Initialize(&frame, &GUID_WICPixelFormat32bppPBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)?;
        let (x, y, side) = crop(aumid, w, h);
        let square = wic.CreateBitmapClipper()?;
        square.Initialize(&bgra, &WICRect { X: x as i32, Y: y as i32, Width: side as i32, Height: side as i32 })?;
        let scaled = wic.CreateBitmapScaler()?;
        scaled.Initialize(&square, size, size, WICBitmapInterpolationModeHighQualityCubic)?;
        let mut px = vec![0; (size * size * 4) as usize];
        scaled.CopyPixels(std::ptr::null(), size * 4, &mut px)?;
        Ok(px)
    }
}

// ---- Players -----------------------------------------------------------------------------------

/// A session with the events it is watched with, which end with it.
struct Bound {
    /// Tells this binding's events and answers from those of an earlier one.
    number: u64,
    session: Session,
    song: Option<i64>,
    playback: Option<i64>,
    timeline: Option<i64>,
}

impl Bound {
    fn new(number: u64, session: Session, tx: &Sender<Ev>) -> Bound {
        let (a, b, c) = (tx.clone(), tx.clone(), tx.clone());
        let song = session.MediaPropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = a.send(Ev::Song(number));
            Ok(())
        }));
        let playback = session.PlaybackInfoChanged(&TypedEventHandler::new(move |_, _| {
            let _ = b.send(Ev::Playback(number));
            Ok(())
        }));
        let timeline = session.TimelinePropertiesChanged(&TypedEventHandler::new(move |_, _| {
            let _ = c.send(Ev::Playback(number));
            Ok(())
        }));
        Bound { number, song: song.ok(), playback: playback.ok(), timeline: timeline.ok(), session }
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        let s = &self.session;
        let _ = self.song.map(|t| s.RemoveMediaPropertiesChanged(t));
        let _ = self.playback.map(|t| s.RemovePlaybackInfoChanged(t));
        let _ = self.timeline.map(|t| s.RemoveTimelinePropertiesChanged(t));
    }
}

struct Cover {
    key: String,
    bytes: Vec<u8>,
}

#[derive(Default, Clone, Copy)]
struct Can {
    play: bool,
    pause: bool,
    toggle: bool,
    prev: bool,
    next: bool,
    seek: bool,
    shuffle: bool,
    repeat: bool,
}

struct Player {
    id: String,
    aumid: String,
    bound: Bound,
    who: Option<Identity>,
    title: String,
    artists: String,
    cover: Option<Cover>,
    /// How many covers it has had, to tell their keys apart.
    covers: u32,
    /// Its song has been asked for once; until then it isn't shown.
    known: bool,
    fetching: Option<Instant>,
    /// The song changed again while it was being read.
    again: bool,
    /// When to look again for a title or cover that was missing, and whether that was done.
    late: Option<Instant>,
    looked_again: bool,
    clock: Clock,
    /// Where the timeline starts, and the range that can be seeked to (100 ns).
    start: i64,
    seekable: (i64, i64),
    since: u64,
    can: Can,
    shuffle: bool,
    repeat: u8,
    /// The playback info or timeline changed.
    stale: bool,
    /// The buttons in its window, for what it doesn't offer Windows.
    buttons: Found,
    /// The engine repeats its song, as it has no way to.
    looped: bool,
}

/// How shuffle or repeat is done, as the UI is told: "set" to a value, by a "press" of the
/// player's own button, a "blind" one if that doesn't tell its state, or "one" song by the engine.
type Way = Option<&'static str>;

impl Player {
    /// Reads playback and timeline. False if the player no longer answers.
    fn refresh(&mut self, seq: u64) -> bool {
        self.stale = false;
        let s = &self.bound.session;
        let Ok(info) = s.GetPlaybackInfo() else { return false };
        let was = self.clock.playing;
        let playing = match info.PlaybackStatus() {
            Ok(Status::Playing) => true,
            // Between songs: neither a stop nor a new start.
            Ok(Status::Changing | Status::Opened) => was,
            _ => false,
        };
        if playing != was {
            self.since = seq;
        }
        self.can = info.Controls().map_or(Can::default(), |c| Can {
            play: c.IsPlayEnabled().unwrap_or(false),
            pause: c.IsPauseEnabled().unwrap_or(false),
            toggle: c.IsPlayPauseToggleEnabled().unwrap_or(false),
            prev: c.IsPreviousEnabled().unwrap_or(false),
            next: c.IsNextEnabled().unwrap_or(false),
            seek: c.IsPlaybackPositionEnabled().unwrap_or(false),
            shuffle: c.IsShuffleEnabled().unwrap_or(false),
            repeat: c.IsRepeatEnabled().unwrap_or(false),
        });
        self.shuffle = info.IsShuffleActive().and_then(|v| v.Value()).unwrap_or(false);
        self.repeat = match info.AutoRepeatMode().and_then(|v| v.Value()) {
            Ok(Repeat::List) => 1,
            Ok(Repeat::Track) => 2,
            _ => 0,
        };
        let rate = info.PlaybackRate().and_then(|v| v.Value()).ok().filter(|r| (0.1..=16.0).contains(r)).unwrap_or(1.0);
        let mut report = Report { pos: 0, at: 0 };
        let mut dur = 0;
        if let Ok(t) = s.GetTimelineProperties() {
            let span = |s: windows::core::Result<windows::Foundation::TimeSpan>| s.map_or(0, |s| s.Duration);
            self.start = span(t.StartTime());
            dur = (span(t.EndTime()).saturating_sub(self.start) / 10_000).max(0);
            self.seekable = (span(t.MinSeekTime()), span(t.MaxSeekTime()));
            report.pos = (span(t.Position()).saturating_sub(self.start) / 10_000).max(0);
            report.at = t.LastUpdatedTime().map_or(0, |t| t.UniversalTime / 10_000);
        }
        self.can.seek &= dur > 0;
        self.clock.update(report, playing, rate, dur, now_ms());
        true
    }

    fn shuffle(&self) -> (Way, bool) {
        match self.buttons.shuffle {
            _ if self.can.shuffle => (Some("set"), self.shuffle),
            Some(b) => (Some(if b.state.is_some() { "press" } else { "blind" }), b.state.is_some_and(|s| s > 0)),
            None => (None, false),
        }
    }

    fn repeat(&self) -> (Way, u8) {
        match self.buttons.repeat {
            _ if self.can.repeat => (Some("set"), self.repeat),
            Some(b) => (Some(if b.state.is_some() { "press" } else { "blind" }), b.state.unwrap_or(0)),
            // Only where the position is known: it is what tells when to go back.
            None if self.can.seek && self.clock.honest => (Some("one"), if self.looped { 2 } else { 0 }),
            None => (None, 0),
        }
    }

    /// How long until the song it repeats has to go back (ms).
    fn loops_in(&self, now: i64) -> Option<i64> {
        let on = self.looped && self.clock.playing && self.repeat().0 == Some("one") && self.clock.dur > LOOP_LEAD * 4;
        on.then(|| ((self.clock.dur - LOOP_LEAD - self.clock.pos(now)) as f64 / self.clock.rate) as i64)
    }

    fn can_toggle(&self) -> bool {
        self.can.toggle || if self.clock.playing { self.can.pause } else { self.can.play }
    }

    /// Its processes and their names, unless it is a browser.
    fn pids(&self) -> Option<(Vec<u32>, Vec<String>)> {
        let exes = &self.who.as_ref()?.exes;
        let own = |p: &Process| exes.contains(&p.exe);
        (!exes.iter().any(|e| buttons::is_browser(e))).then(|| (processes().into_iter().filter(|(_, p)| own(p)).map(|(pid, _)| pid).collect(), exes.clone()))
    }

    fn name(&self) -> &str {
        self.who.as_ref().map_or(last_part(&self.aumid), |w| &w.name)
    }

    fn img(&self) -> &str {
        self.cover.as_ref().map_or("", |c| &c.key)
    }

    /// Takes in what was read of its song.
    fn take(&mut self, got: Fetched) {
        self.known = true;
        self.who = got.who.or(self.who.take());
        let Some(song) = got.song else {
            self.look_again();
            return;
        };
        if song.title.is_empty() && !self.title.is_empty() && self.look_again() {
            // Some players clear the song before they set the next one.
            return;
        }
        if (&song.title, &song.artists) != (&self.title, &self.artists) {
            self.looked_again = false;
            if !self.title.is_empty() {
                self.clock.new_song(now_ms());
            }
        }
        self.title = song.title;
        self.artists = song.artists;
        match song.cover {
            Some(bytes) => {
                self.late = None;
                self.looked_again = false;
                if self.cover.as_ref().is_none_or(|c| c.bytes != bytes) {
                    self.covers += 1;
                    let key = format!("{}|{}|{}|{}", self.id, self.title, self.artists, self.covers);
                    self.cover = Some(Cover { key, bytes });
                }
            }
            // The old cover stays for that moment: less of a flicker than none.
            None if self.look_again() => {}
            None => self.cover = None,
        }
    }

    /// Plans one more look at the song. False if there has been one already.
    fn look_again(&mut self) -> bool {
        let first = !self.looked_again;
        if first {
            self.looked_again = true;
            self.late = Some(Instant::now() + LATE);
        }
        first
    }
}

/// Runs `f` on a thread of its own, ready for COM.
fn with_com(name: &str, f: impl FnOnce() + Send + 'static) -> bool {
    let run = move || unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        f();
        CoUninitialize();
    };
    std::thread::Builder::new().name(name.into()).spawn(run).is_ok()
}

/// A command the player hasn't answered yet.
struct Pending {
    number: u64,
    player: u64,
    until: Instant,
    cancel: Box<dyn Fn()>,
    /// The clock before a seek, for when it is refused.
    undo: Option<Clock>,
}

/// The state last sent: everything but the position, then the position and when that was.
struct Sent {
    state: String,
    pos: i64,
    at: i64,
}

enum End {
    Stop,
    /// Windows' media service went away.
    Lost,
    Failed,
}

struct Worker<'a> {
    out: &'a Out,
    tx: &'a Sender<Ev>,
    manager: Manager,
    players: Vec<Player>,
    /// Numbers everything that needs an order or an identity.
    seq: u64,
    selected: Option<(String, u64)>,
    current: Option<String>,
    windows: Option<String>,
    audio: Option<Audio>,
    sounds: Vec<Sound>,
    pending: Vec<Pending>,
    /// When to answer the events of this moment.
    due: Option<Instant>,
    /// When to say the state again, in case a command that was accepted did nothing.
    resync: Option<Instant>,
    sessions_stale: bool,
    sounds_stale: bool,
    volume_stale: bool,
    sent_players: String,
    sent: Option<Sent>,
    sent_volume: Option<f32>,
    /// The flyout is open: only then is a player's window looked at.
    watched: bool,
}

fn run(out: Out, tx: Sender<Ev>, rx: Receiver<Ev>) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    loop {
        match serve(&out, &tx, &rx) {
            End::Stop => break,
            End::Failed => {
                out.failed("Windows media controls aren't available.");
                break;
            }
            End::Lost => {
                // Windows starts the service again by itself.
                let until = Instant::now() + Duration::from_secs(2);
                let stopped = loop {
                    match rx.recv_timeout(until.saturating_duration_since(Instant::now())) {
                        Ok(Ev::Stop) | Err(RecvTimeoutError::Disconnected) => break true,
                        Ok(_) => {}
                        Err(RecvTimeoutError::Timeout) => break false,
                    }
                };
                if stopped {
                    break;
                }
            }
        }
    }
    unsafe { CoUninitialize() };
}

fn serve(out: &Out, tx: &Sender<Ev>, rx: &Receiver<Ev>) -> End {
    let Some(manager) = wait!(Manager::RequestAsync()) else { return End::Failed };
    let (a, b) = (tx.clone(), tx.clone());
    let sessions = manager.SessionsChanged(&TypedEventHandler::new(move |_, _| {
        let _ = a.send(Ev::Sessions);
        Ok(())
    }));
    let current = manager.CurrentSessionChanged(&TypedEventHandler::new(move |_, _| {
        let _ = b.send(Ev::Current);
        Ok(())
    }));
    out.post("{\"t\":\"status\",\"s\":\"ready\"}".into());
    let mut w = Worker {
        out,
        tx,
        manager: manager.clone(),
        players: Vec::new(),
        seq: 0,
        selected: None,
        current: None,
        windows: None,
        audio: None,
        sounds: Vec::new(),
        pending: Vec::new(),
        due: Some(Instant::now()),
        resync: None,
        sessions_stale: true,
        sounds_stale: false,
        volume_stale: false,
        sent_players: String::new(),
        sent: None,
        sent_volume: None,
        watched: false,
    };
    let end = w.run(rx);
    drop(w);
    let _ = sessions.map(|t| manager.RemoveSessionsChanged(t));
    let _ = current.map(|t| manager.RemoveCurrentSessionChanged(t));
    end
}

impl Worker<'_> {
    fn run(&mut self, rx: &Receiver<Ev>) -> End {
        loop {
            // Asleep until something happens, unless something was put off.
            let ev = match self.next_wake() {
                None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                Some(at) => rx.recv_timeout(at.saturating_duration_since(Instant::now())),
            };
            match ev {
                Ok(Ev::Stop) | Err(RecvTimeoutError::Disconnected) => return End::Stop,
                Ok(ev) => self.on_event(ev),
                Err(RecvTimeoutError::Timeout) => {}
            }
            if self.on_time().is_none() {
                return End::Lost;
            }
        }
    }

    fn next_wake(&self) -> Option<Instant> {
        let song = self.controlled().and_then(|p| p.fetching).map(|t| t + SONG_WAIT).filter(|t| *t > Instant::now());
        let late = self.players.iter().filter_map(|p| p.late);
        let pending = self.pending.iter().map(|p| p.until);
        let now = now_ms();
        let loops = self.players.iter().filter_map(|p| p.loops_in(now)).map(|ms| Instant::now() + Duration::from_millis(ms.max(0) as u64));
        late.chain(loops).chain(pending).chain(self.due).chain(self.resync).chain(song).min()
    }

    fn next(&mut self) -> u64 {
        self.seq += 1;
        self.seq
    }

    fn controlled(&self) -> Option<&Player> {
        let id = self.current.as_ref()?;
        self.players.iter().find(|p| p.id == *id)
    }

    fn bound(&mut self, number: u64) -> Option<&mut Player> {
        self.players.iter_mut().find(|p| p.bound.number == number)
    }

    fn soon(&mut self) {
        self.due.get_or_insert_with(|| Instant::now() + SETTLE);
    }

    fn on_event(&mut self, ev: Ev) {
        match ev {
            Ev::Stop => {}
            // At once: the user is waiting for these.
            Ev::Cmd(text) => {
                if let Some(v) = json::parse(&text) {
                    self.on_command(&v);
                }
            }
            Ev::Sessions => {
                self.sessions_stale = true;
                self.soon();
            }
            Ev::Current => {
                self.windows = self.windows_choice();
                self.soon();
            }
            Ev::Song(n) => {
                if let Some(i) = self.players.iter().position(|p| p.bound.number == n) {
                    self.read_song(i);
                }
            }
            Ev::Playback(n) => {
                if let Some(p) = self.bound(n) {
                    p.stale = true;
                    self.soon();
                }
            }
            Ev::Fetched(n, got) => {
                if let Some(i) = self.players.iter().position(|p| p.bound.number == n) {
                    let p = &mut self.players[i];
                    p.fetching = None;
                    p.take(got);
                    // Aux's own hidden player is already the dock. Windows lists it as Edge's
                    // WebView2, so it is dropped once its title is known.
                    if ours_session(&p.aumid, &p.title) {
                        self.players.remove(i);
                    } else if webview2(&p.aumid) && p.title.is_empty() {
                        // Wait for the title before listing a WebView2 session, or Aux's own
                        // player would flash up as Microsoft Edge.
                        p.known = false;
                        if std::mem::take(&mut p.again) {
                            self.read_song(i);
                        }
                    } else if std::mem::take(&mut p.again) {
                        self.read_song(i);
                    }
                    self.soon();
                }
            }
            Ev::Buttons(n, found) => {
                if let Some(p) = self.bound(n) {
                    p.buttons = found;
                    self.soon();
                }
            }
            Ev::Done(n, accepted) => {
                if let Some(i) = self.pending.iter().position(|p| p.number == n) {
                    let p = self.pending.swap_remove(i);
                    if !accepted {
                        self.refused(p);
                    }
                }
            }
            Ev::Volume => {
                self.volume_stale = true;
                self.soon();
            }
            Ev::Sounds => {
                self.sounds_stale = true;
                self.soon();
            }
            Ev::Devices => {
                self.sounds.clear();
                self.audio = None;
                self.sounds_stale = true;
                self.soon();
            }
        }
    }

    /// Does what is due by now. None if Windows' media service is gone.
    fn on_time(&mut self) -> Option<()> {
        let now = Instant::now();
        for i in 0..self.players.len() {
            if self.players[i].late.is_some_and(|t| t <= now) {
                self.players[i].late = None;
                self.read_song(i);
            }
        }
        while let Some(i) = self.pending.iter().position(|p| p.until <= now) {
            let p = self.pending.swap_remove(i);
            (p.cancel)();
            self.refused(p);
        }
        let at = now_ms();
        for i in 0..self.players.len() {
            if self.players[i].loops_in(at).is_some_and(|ms| ms <= 0) {
                self.command(i, "seek", 0);
            }
        }
        if self.resync.is_some_and(|t| t <= now) {
            self.resync = None;
            self.sent = None;
            if let Some(id) = self.current.clone() {
                self.players.iter_mut().filter(|p| p.id == id).for_each(|p| p.stale = true);
            }
            self.due = Some(now);
        }
        if self.due.is_some_and(|t| t <= now) {
            self.due = None;
            if self.sessions_stale {
                self.sessions_stale = false;
                self.bind().ok()?;
            }
            let seq = self.next();
            let mut gone = false;
            for p in self.players.iter_mut().filter(|p| p.stale) {
                gone |= !p.refresh(seq);
            }
            if gone {
                // Looked into at the next round: the player closed, or the service did.
                self.sessions_stale = true;
                self.soon();
            }
            self.tell();
        } else if self.due.is_none() && self.controlled().is_some_and(|p| p.fetching.is_some_and(|t| t.elapsed() >= SONG_WAIT)) {
            // The song is taking its time: say the rest.
            self.tell();
        }
        Some(())
    }

    /// Matches the players with the sessions Windows has now. All are bound afresh, as a program
    /// that was restarted has a new session under its old id.
    fn bind(&mut self) -> windows::core::Result<()> {
        let list = self.manager.GetSessions()?;
        let seq = self.next();
        let mut open: Vec<String> = Vec::new();
        for i in 0..list.Size()? {
            let Ok(session) = list.GetAt(i) else { continue };
            let Ok(aumid) = session.SourceAppUserModelId() else { continue };
            let aumid = aumid.to_string_lossy();
            // Aux's own Spotify player is already the docked player; listing it again would
            // show the same song twice and fight the Web Playback SDK for the controls.
            if ours(&aumid) {
                continue;
            }
            // Two sessions of one program: both can be controlled, so both need an id.
            let twins = self.players.iter().filter(|p| p.aumid == aumid && open.contains(&p.id)).count();
            let id = if twins == 0 { aumid.clone() } else { format!("{aumid}#{}", twins + 1) };
            let number = self.next();
            let bound = Bound::new(number, session, self.tx);
            let at = self.players.iter().position(|p| p.id == id).unwrap_or(self.players.len());
            if let Some(p) = self.players.get_mut(at) {
                p.bound = bound;
                p.fetching = None;
                p.again = false;
            } else {
                self.players.push(Player {
                    id: id.clone(),
                    aumid,
                    bound,
                    who: None,
                    title: String::new(),
                    artists: String::new(),
                    cover: None,
                    covers: 0,
                    known: false,
                    fetching: None,
                    again: false,
                    late: None,
                    looked_again: false,
                    clock: Clock::default(),
                    start: 0,
                    seekable: (0, 0),
                    since: seq,
                    can: Can::default(),
                    shuffle: false,
                    repeat: 0,
                    stale: false,
                    buttons: Found::default(),
                    looped: false,
                });
            }
            // One that doesn't answer is closing.
            if self.players[at].refresh(seq) {
                open.push(id);
                self.read_song(at);
            }
        }
        self.players.retain(|p| open.contains(&p.id));
        self.windows = self.windows_choice();
        Ok(())
    }

    /// With two sessions of one program this can be the wrong one of them; it only breaks ties.
    fn windows_choice(&self) -> Option<String> {
        self.manager.GetCurrentSession().and_then(|s| s.SourceAppUserModelId()).ok().map(|s| s.to_string_lossy())
    }

    /// Reads a player's song on a thread of its own, one at a time for each player.
    fn read_song(&mut self, i: usize) {
        let p = &mut self.players[i];
        if p.fetching.is_some() {
            p.again = true;
            return;
        }
        p.fetching = Some(Instant::now());
        let (n, session, aumid, who, tx) = (p.bound.number, p.bound.session.clone(), p.aumid.clone(), p.who.is_none(), self.tx.clone());
        let spawned = with_com("song", move || {
            let got = fetch(&session, &aumid, who);
            drop(session);
            let _ = tx.send(Ev::Fetched(n, got));
        });
        if !spawned {
            let _ = self.tx.send(Ev::Fetched(n, Fetched { who: None, song: None }));
        }
    }

    /// Sends what changed: the players, the controlled one's state, its volume.
    fn tell(&mut self) {
        let known: Vec<Candidate> = self
            .players
            .iter()
            .filter(|p| p.known && !ours_session(&p.aumid, &p.title))
            .map(|p| Candidate { id: &p.id, playing: p.clock.playing, since: p.since })
            .collect();
        if known.is_empty() && !self.players.is_empty() {
            // About to be known.
            return;
        }
        let chosen = choose(&known, &mut self.selected, self.current.as_deref(), self.windows.as_deref());
        if chosen != self.current {
            self.current = chosen;
            self.sounds_stale = true;
            self.sent_volume = None;
            if self.watched {
                self.look();
            }
        }
        if std::mem::take(&mut self.sounds_stale) {
            self.find_sounds();
            self.volume_stale = true;
        }

        let items: Vec<String> = self
            .players
            .iter()
            .filter(|p| p.known && !ours_session(&p.aumid, &p.title))
            .map(|p| {
                format!(
                    "{{\"id\":{},\"name\":{},\"title\":{},\"artists\":{},\"img\":{},\"paused\":{}}}",
                    js(&p.id),
                    js(p.name()),
                    js(&p.title),
                    js(&p.artists),
                    js(p.img()),
                    !p.clock.playing
                )
            })
            .collect();
        let players = format!("{{\"t\":\"players\",\"items\":[{}]}}", items.join(","));
        if players != self.sent_players {
            self.out.post(players.clone());
            self.sent_players = players;
        }
        self.tell_state();
        if std::mem::take(&mut self.volume_stale) {
            if let Some(v) = self.volume() {
                if self.sent_volume.is_none_or(|s| (s - v).abs() > 0.002) {
                    self.sent_volume = Some(v);
                    self.out.post(format!("{{\"t\":\"volume\",\"v\":{v}}}"));
                }
            }
        }
    }

    /// Looks for the controlled player's own shuffle and repeat buttons, if it needs them.
    fn look(&mut self) {
        let Some(p) = self.controlled().filter(|p| !p.can.shuffle || !p.can.repeat) else { return };
        let (n, Some((pids, exes))) = (p.bound.number, p.pids()) else { return };
        let tx = self.tx.clone();
        with_com("look", move || {
            let _ = tx.send(Ev::Buttons(n, buttons::look(&pids, &exes, None).0));
        });
    }

    fn tell_state(&mut self) {
        let now = now_ms();
        let Some(p) = self.controlled() else {
            if self.sent.as_ref().is_none_or(|s| !s.state.is_empty()) {
                self.sent = Some(Sent { state: String::new(), pos: 0, at: now });
                self.out.post("{\"t\":\"state\",\"active\":false}".into());
            }
            return;
        };
        if p.fetching.is_some_and(|t| t.elapsed() < SONG_WAIT) {
            return;
        }
        let ((shuffle_by, shuffle), (repeat_by, repeat)) = (p.shuffle(), p.repeat());
        let state = format!(
            "\"ctx\":{},\"uri\":{},\"name\":{},\"artists\":{},\"img\":{},\"paused\":{},\"dur\":{},\"shuffle\":{},\"repeat\":{},\
\"can\":{{\"toggle\":{},\"prev\":{},\"next\":{},\"seek\":{},\"shuffle\":{},\"repeat\":{},\"volume\":{}}},\"by\":{{\"shuffle\":\"{}\",\"repeat\":\"{}\"}}",
            js(&p.id),
            js(&format!("{}|{}|{}", p.id, p.title, p.artists)),
            js(&p.title),
            js(&p.artists),
            js(p.img()),
            !p.clock.playing,
            p.clock.dur,
            shuffle,
            repeat,
            p.can_toggle(),
            p.can.prev,
            p.can.next,
            p.can.seek,
            shuffle_by.is_some(),
            repeat_by.is_some(),
            !self.sounds.is_empty(),
            shuffle_by.unwrap_or(""),
            repeat_by.unwrap_or("")
        );
        let pos = p.clock.pos(now);
        let same = self.sent.as_ref().is_some_and(|s| {
            // Where the UI has got to by itself since.
            let shown = s.pos + if p.clock.playing { now - s.at } else { 0 };
            let shown = if p.clock.dur > 0 { shown.min(p.clock.dur) } else { shown };
            s.state == state && (shown - pos).abs() < DRIFT
        });
        if !same {
            self.out.post(format!("{{\"t\":\"state\",\"active\":true,\"pos\":{pos},{state}}}"));
            self.sent = Some(Sent { state, pos, at: now });
        }
    }

    // ---- Volume ----

    fn find_sounds(&mut self) {
        self.sounds.clear();
        if self.controlled().is_none() {
            self.audio = None;
        } else if self.audio.is_none() {
            self.audio = Audio::new(self.tx).ok();
        }
        let (Some(p), Some(audio)) = (self.controlled(), &self.audio) else { return };
        let Some(who) = &p.who else { return };
        let others: Vec<&Identity> = self.players.iter().filter(|o| o.aumid != p.aumid).filter_map(|o| o.who.as_ref()).collect();
        self.sounds = audio.sounds(who, &others, self.tx);
    }

    fn volume(&self) -> Option<f32> {
        let v = &self.sounds.first()?.volume;
        unsafe {
            if v.GetMute().is_ok_and(|m| m.as_bool()) {
                return Some(0.0);
            }
            v.GetMasterVolume().ok().filter(|v| v.is_finite())
        }
    }

    fn set_volume(&mut self, v: f32) {
        let mut done = false;
        for s in &self.sounds {
            unsafe {
                done |= s.volume.SetMasterVolume(v, std::ptr::null()).is_ok();
                if v > 0.0 {
                    let _ = s.volume.SetMute(false, std::ptr::null());
                }
            }
        }
        if done {
            // The UI set it, so it isn't told when Windows announces the change.
            self.sent_volume = Some(v);
        } else {
            self.out.error("Couldn’t change this player’s volume.");
            self.sounds_stale = true;
            self.soon();
        }
    }

    // ---- Commands ----

    fn on_command(&mut self, v: &Value) {
        let number = |k: &str| v.get(k).and_then(Value::f64).filter(|n| n.is_finite());
        let text = |k: &str| v.get(k).and_then(Value::str).unwrap_or("");
        match text("t") {
            "image" => {
                let size = number("size").map_or(0, |s| s.clamp(0.0, SIZE_MAX as f64) as u32);
                self.image(text("key"), size);
            }
            "select" => {
                let id = text("id");
                if self.players.iter().any(|p| p.id == id) {
                    let seq = self.next();
                    self.selected = Some((id.to_string(), seq));
                    self.due = Some(Instant::now());
                }
            }
            "watch" => {
                self.watched = v.get("on").and_then(Value::bool).unwrap_or(false);
                if self.watched {
                    self.look();
                }
            }
            "volume" => {
                if let Some(v) = number("v") {
                    self.set_volume(v.clamp(0.0, 1.0) as f32);
                }
            }
            kind @ ("toggle" | "prev" | "next" | "seek" | "shuffle" | "repeat") => {
                let to = match kind {
                    "seek" => number("ms").map(|n| n.max(0.0) as i64),
                    "shuffle" => v.get("on").and_then(Value::bool).map(i64::from),
                    "repeat" => number("mode").map(|n| n as i64),
                    _ => Some(0),
                };
                let at = self.current.as_ref().and_then(|id| self.players.iter().position(|p| p.id == *id));
                if let (Some(to), Some(at)) = (to, at) {
                    self.command(at, kind, to);
                }
            }
            _ => {}
        }
    }

    /// Presses the player's own button.
    fn press(&mut self, at: usize, kind: Kind) {
        let number = self.next();
        let p = &self.players[at];
        let (player, pids, tx) = (p.bound.number, p.pids(), self.tx.clone());
        self.pending.push(Pending { number, player, until: Instant::now() + PRESS, cancel: Box::new(|| {}), undo: None });
        with_com("press", move || {
            let (found, pressed) = pids.map(|(pids, exes)| buttons::look(&pids, &exes, Some(kind))).unwrap_or_default();
            let _ = tx.send(Ev::Buttons(player, found));
            let _ = tx.send(Ev::Done(number, pressed));
        });
    }

    fn command(&mut self, at: usize, kind: &str, to: i64) {
        let way = match kind {
            "shuffle" => self.players[at].shuffle().0,
            "repeat" => self.players[at].repeat().0,
            _ => Some("set"),
        };
        match way {
            Some("set") => {}
            Some("one") => {
                self.players[at].looped = to != 0;
                self.soon();
                return;
            }
            Some(_) => return self.press(at, if kind == "shuffle" { Kind::Shuffle } else { Kind::Repeat }),
            None => return,
        }
        let number = self.next();
        let p = &mut self.players[at];
        // What it is doing this very moment, not when its last event was answered.
        p.refresh(number);
        let mut undo = None;
        let s = &p.bound.session;
        let asked = match kind {
            // The plain ones first: a toggle can cross with a change on the way.
            "toggle" if p.clock.playing && p.can.pause => s.TryPauseAsync(),
            "toggle" if !p.clock.playing && p.can.play => s.TryPlayAsync(),
            "toggle" => s.TryTogglePlayPauseAsync(),
            "prev" => s.TrySkipPreviousAsync(),
            "next" => s.TrySkipNextAsync(),
            "shuffle" => s.TryChangeShuffleActiveAsync(to != 0),
            "repeat" => s.TryChangeAutoRepeatModeAsync(match to {
                1 => Repeat::List,
                2 => Repeat::Track,
                _ => Repeat::None,
            }),
            _ => {
                let to = to.min(p.clock.dur);
                let mut target = p.start.saturating_add(to.saturating_mul(10_000));
                let (low, high) = p.seekable;
                if high > low {
                    target = target.clamp(low, high);
                }
                undo = Some(p.clock);
                p.clock.seek((target - p.start) / 10_000, now_ms());
                s.TryChangePlaybackPositionAsync(target)
            }
        };
        let player = p.bound.number;
        let mut pending = Pending { number, player, until: Instant::now() + PATIENCE, cancel: Box::new(|| {}), undo };
        let Ok(op) = asked else {
            self.refused(pending);
            return;
        };
        let tx = self.tx.clone();
        // `when` answers at once, on this thread, if the player already has: that goes through the
        // channel all the same.
        let waiting = op.when(move |r| {
            let _ = tx.send(Ev::Done(number, r.unwrap_or(false)));
        });
        if waiting.is_err() {
            self.refused(pending);
            return;
        }
        pending.cancel = Box::new(move || {
            let _ = op.Cancel();
        });
        self.pending.push(pending);
        // Past the time a seek is held for, so that a player that ignored it is believed again.
        let wait = if kind == "seek" { SEEK_HOLD as u64 + 100 } else { 1000 };
        self.resync = Some(Instant::now() + Duration::from_millis(wait));
        self.soon();
    }

    /// Says so, and sends the real state after it, which replaces what the UI guessed.
    fn refused(&mut self, p: Pending) {
        let mut name = String::from("The player");
        if let Some(player) = self.bound(p.player) {
            name = player.name().to_string();
            player.stale = true;
            // Or it would be asked again at once, and refuse again.
            player.looped &= p.undo.is_none();
            if let Some(clock) = p.undo.filter(|c| c.dur == player.clock.dur) {
                player.clock = clock;
            }
        }
        self.out.error(&format!("{name} didn’t accept that."));
        self.sent = None;
        self.due = Some(Instant::now());
    }

    fn image(&self, key: &str, size: u32) {
        let px = self
            .players
            .iter()
            .find_map(|p| p.cover.as_ref().filter(|c| c.key == key).map(|c| (c, &p.aumid)))
            .filter(|_| size > 0)
            .and_then(|(c, aumid)| decode(&c.bytes, aumid, size).ok());
        let size = if px.is_some() { size } else { 0 };
        self.out.post(format!(
            "{{\"t\":\"image\",\"key\":{},\"size\":{size},\"px\":\"{}\"}}",
            js(key),
            base64(&px.unwrap_or_default())
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: i64 = 13_400_000_000_000;

    fn clock(pos: i64, at: i64, playing: bool) -> Clock {
        let mut c = Clock::default();
        c.update(Report { pos, at }, playing, 1.0, 200_000, T);
        c
    }

    #[test]
    fn position_counts_on() {
        let c = clock(10_000, T - 5_000, true);
        assert_eq!(c.pos(T), 15_000);
        assert_eq!(c.pos(T + 1_000), 16_000);
        assert_eq!(c.pos(T + 900_000), 200_000);
        assert_eq!(clock(10_000, T - 5_000, false).pos(T + 1_000), 10_000);
        // The year 1601, or the future: true from now on.
        assert_eq!(clock(10_000, 0, true).pos(T + 1_000), 11_000);
        assert_eq!(clock(10_000, T + 60_000, true).pos(T + 1_000), 11_000);
    }

    #[test]
    fn position_survives_a_player_that_never_reports() {
        let start = Report { pos: 0, at: T };
        let mut c = clock(0, T, true);
        c.update(start, false, 1.0, 200_000, T + 30_000);
        assert_eq!(c.pos(T + 90_000), 30_000);
        c.update(start, true, 1.0, 200_000, T + 90_000);
        assert_eq!(c.pos(T + 91_000), 31_000);
        c.update(start, true, 2.0, 200_000, T + 91_000);
        assert_eq!(c.pos(T + 92_000), 33_000);
    }

    #[test]
    fn position_starts_over_with_each_song() {
        // As BitChord does: one report when it opened, then only each song's length.
        let old = Report { pos: 0, at: T - 1_000_000 };
        let mut c = Clock::default();
        c.update(old, true, 1.0, 200_000, T);
        assert_eq!(c.pos(T + 5_000), 5_000);
        c.update(old, true, 1.0, 180_000, T + 60_000);
        assert_eq!(c.pos(T + 61_000), 1_000);
        // Its title, a moment later, changes nothing; one as long as the last does.
        c.new_song(T + 60_500);
        assert_eq!(c.pos(T + 61_000), 1_000);
        c.new_song(T + 90_000);
        assert_eq!(c.pos(T + 91_000), 1_000);
        // Seeked and paused by us, it still counts right.
        c.seek(100_000, T + 92_000);
        c.update(old, true, 1.0, 180_000, T + 92_100);
        c.update(old, false, 1.0, 180_000, T + 93_000);
        assert_eq!(c.pos(T + 99_000), 101_000);
        // A length that comes late, or a title touched up mid-song, isn't a new song.
        let mut c = Clock::default();
        c.update(Report { pos: 0, at: T }, true, 1.0, 0, T);
        c.update(Report { pos: 0, at: T }, true, 1.0, 200_000, T + 10_000);
        c.new_song(T + 10_000);
        assert_eq!(c.pos(T + 10_000), 10_000);
    }

    #[test]
    fn position_survives_a_zero_at_each_pause() {
        let mut c = clock(0, T, true);
        c.update(Report { pos: 0, at: T + 60_000 }, false, 1.0, 200_000, T + 60_040);
        assert_eq!(c.pos(T + 70_000), 60_040);
        // The report can come a little after the pause itself.
        c.update(Report { pos: 0, at: T + 60_000 }, true, 1.0, 200_000, T + 80_000);
        c.update(Report { pos: 0, at: T + 80_100 }, true, 1.0, 200_000, T + 80_140);
        assert_eq!(c.pos(T + 81_000), 61_040);
        // The same length but another title: a new song.
        c.new_song(T + 90_000);
        assert_eq!(c.pos(T + 90_000), 0);
        // Another length, picked while paused.
        c.update(Report { pos: 0, at: T + 100_000 }, false, 1.0, 200_000, T + 100_000);
        c.update(Report { pos: 0, at: T + 120_000 }, true, 1.0, 150_000, T + 120_000);
        assert_eq!(c.pos(T + 121_000), 1_000);
        // Without a pause, or from the end, it is a restart.
        c.update(Report { pos: 0, at: T + 150_000 }, true, 1.0, 150_000, T + 150_000);
        assert_eq!(c.pos(T + 151_000), 1_000);
        let mut c = clock(0, T, true);
        c.update(Report { pos: 0, at: T }, false, 1.0, 200_000, T + 199_900);
        c.update(Report { pos: 0, at: T + 210_000 }, true, 1.0, 200_000, T + 210_000);
        assert_eq!(c.pos(T + 211_000), 1_000);
        // From a player that does report positions, it is what it says.
        let mut c = clock(5_000, T, true);
        c.update(Report { pos: 0, at: T + 60_000 }, false, 1.0, 200_000, T + 60_000);
        assert_eq!(c.pos(T + 60_000), 0);
    }

    #[test]
    fn seek_ignores_late_reports() {
        let mut c = clock(10_000, T, true);
        c.seek(100_000, T + 1_000);
        // From before the seek.
        c.update(Report { pos: 10_900, at: T + 900 }, true, 1.0, 200_000, T + 1_100);
        assert_eq!(c.pos(T + 1_100), 100_100);
        // Stamped after it, but still the old place.
        c.update(Report { pos: 11_200, at: T + 1_200 }, true, 1.0, 200_000, T + 1_200);
        assert_eq!(c.pos(T + 1_200), 100_200);
        // The player got there.
        c.update(Report { pos: 100_050, at: T + 1_300 }, true, 1.0, 200_000, T + 1_300);
        assert_eq!(c.pos(T + 1_300), 100_050);
        assert!(c.seeked.is_none());
        // One that never went there is believed in the end.
        c.seek(50_000, T + 2_000);
        c.update(Report { pos: 101_000, at: T + 2_300 }, true, 1.0, 200_000, T + 4_100);
        assert_eq!(c.pos(T + 4_100), 102_800);
    }

    #[test]
    fn chooses_the_player() {
        let c = |id, playing, since| Candidate { id, playing, since };
        let mut none = None;
        assert_eq!(choose(&[], &mut none, Some("a"), None), None);
        let pick = |all: &[Candidate], cur, win| choose(all, &mut None, cur, win).unwrap_or_default();
        assert_eq!(pick(&[c("a", true, 1), c("b", true, 2)], Some("a"), None), "b");
        assert_eq!(pick(&[c("a", true, 1), c("b", true, 1)], None, Some("a")), "a");
        assert_eq!(pick(&[c("a", false, 1), c("b", false, 2)], Some("a"), Some("b")), "a");
        assert_eq!(pick(&[c("a", false, 1), c("b", false, 2)], Some("gone"), Some("b")), "b");

        // Chosen: stays, playing or not, while nothing else starts.
        let mut sel = Some(("a".to_string(), 5));
        assert_eq!(choose(&[c("a", true, 1), c("b", true, 7)], &mut sel, None, None).unwrap(), "a");
        assert_eq!(choose(&[c("a", false, 8), c("b", true, 7)], &mut sel, None, None).unwrap(), "a");
        // Another starts while it is paused: followed, and kept once that one is paused.
        assert_eq!(choose(&[c("a", false, 8), c("b", true, 9)], &mut sel, Some("a"), None).unwrap(), "b");
        assert!(sel.is_none());
        assert_eq!(choose(&[c("a", false, 8), c("b", false, 10)], &mut sel, Some("b"), None).unwrap(), "b");
        // Closed: forgotten.
        let mut sel = Some(("x".to_string(), 5));
        assert_eq!(choose(&[c("a", false, 1)], &mut sel, None, None).unwrap(), "a");
        assert!(sel.is_none());
    }

    #[test]
    fn json_strings_come_back_whole() {
        let mut s: String = (0..0x20u8).map(char::from).collect();
        s.push_str("\"\\/\u{7f}\u{2028}\u{2029}ñ日本\u{1f3b5}\u{feff}");
        assert_eq!(json::parse(&js(&s)), Some(Value::Str(s)));
        assert_eq!(js("a\"b\n"), "\"a\\\"b\\u000a\"");
    }

    #[test]
    fn base64_pads() {
        for (raw, coded) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg==")] {
            assert_eq!(base64(raw.as_bytes()), coded);
        }
        assert_eq!(base64(&[0xfb, 0xff, 0xfe]), "+//+");
    }

    #[test]
    fn names_from_ids() {
        for (id, name) in [
            ("bitchord.exe", "Bitchord"),
            ("Spotify.EXE", "Spotify"),
            ("C:\\Apps\\foo.bar.exe", "Foo.bar"),
            ("Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic", "ZuneMusic"),
            ("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", "Spotify"),
            ("com.squirrel.Discord.Discord", "Discord"),
            ("ñ.exe", "Ñ"),
            (".exe", "Exe"),
            ("", ""),
        ] {
            assert_eq!(capital(last_part(id)), name, "{id}");
        }
        assert_eq!(exe_names("bitchord.exe"), ["bitchord"]);
        assert!(exe_names("Chrome.UserData.Profile1").contains(&"chrome".to_string()));
    }

    #[test]
    fn aux_own_webview_is_not_another_player() {
        assert!(ours_session("auxplayer.exe", "Song"));
        assert!(ours_session("msedgewebview2.exe", "Aux player"));
        assert!(ours_session("MSEdgeWebView2.EXE", "aux player"));
        assert!(!ours_session("msedgewebview2.exe", "A video"));
        assert!(!ours_session("msedge.exe", "Aux player"));
        assert!(!ours_session("OperaSoftware.OperaGXWebBrowser.1", "A song"));
    }

    #[test]
    fn sound_belongs_to_the_nearest_player() {
        // 1 the player, 2 its web view, 3 that one's sound process; 4 a browser it opened.
        let parent = |p| match p {
            2 | 4 => Some(1),
            3 => Some(2),
            _ => None,
        };
        let hit = |p| match p {
            1 => Some(true),
            4 => Some(false),
            _ => None,
        };
        assert_eq!(distance(1, parent, hit), Some(0));
        assert_eq!(distance(3, parent, hit), Some(2));
        assert_eq!(distance(4, parent, hit), None);
        assert_eq!(distance(9, parent, hit), None);
        assert_eq!(distance(5, |_| Some(5), |_| None), None);
    }

    #[test]
    fn covers_are_cropped() {
        assert_eq!(crop("Spotify.exe", 300, 300), (33, 0, 234));
        assert_eq!(crop("SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify", 300, 300), (33, 0, 234));
        assert_eq!(crop("Spotify.exe", 640, 640), (0, 0, 640));
        assert_eq!(crop("bitchord.exe", 300, 300), (0, 0, 300));
        assert_eq!(crop("Chrome", 1280, 720), (280, 0, 720));
    }
}
