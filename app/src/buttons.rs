//! A player's own shuffle and repeat buttons, found and pressed the way a screen reader does it
//! (UI Automation). For players that don't offer the two through Windows' media controls.

use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use windows::core::BOOL;
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::{CoCreateInstance, CLSCTX_ALL};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId, IsWindowVisible};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Shuffle,
    Repeat,
}

/// A button that was found, and its state when it tells: 0 off, 1 on, 2 the third one.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Button {
    pub state: Option<u8>,
}

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Found {
    pub shuffle: Option<Button>,
    pub repeat: Option<Button>,
}

/// Any page could have a button by these names, and reading a browser's pages slows it down.
pub fn is_browser(exe: &str) -> bool {
    ["chrome", "msedge", "firefox", "brave", "opera", "opera_gx", "vivaldi", "chromium", "zen", "librewolf", "waterfox", "arc"].contains(&exe)
}

fn is(name: &str, kind: Kind) -> bool {
    let words: &[&str] = match kind {
        Kind::Shuffle => &["shuffle", "aleatori", "aleatóri"],
        Kind::Repeat => &["repeat", "repetir", "repetic", "loop", "bucle"],
    };
    words.iter().any(|w| name.contains(w))
}

fn is_skip(name: &str) -> bool {
    let first = ["next", "previous", "skip", "siguiente", "anterior", "próxim"];
    let last = [" siguiente", " anterior"];
    first.iter().any(|w| name.starts_with(w)) || last.iter().any(|w| name.ends_with(w))
}

/// Which of a window's buttons, in order, is the player's own. A playlist or a song can carry the
/// same name, so it has to be beside Previous or Next.
fn pick(names: &[String], kind: Kind) -> Option<usize> {
    const BESIDE: usize = 2;
    let names: Vec<String> = names.iter().map(|n| n.to_lowercase()).collect();
    let near = |i: usize| names.iter().enumerate().filter(|(j, n)| *j != i && is_skip(n)).map(|(j, _)| i.abs_diff(j)).min();
    let own = (0..names.len()).filter(|&i| is(&names[i], kind)).filter_map(|i| near(i).map(|d| (d, i)));
    own.filter(|(d, _)| *d <= BESIDE).min().map(|(_, i)| i)
}

/// Spotifast names its repeat button after what a press does next, which tells what it is now.
/// Only for it: elsewhere the same names can say what is on.
fn spotifast_repeat(name: &str) -> Option<u8> {
    match name.to_lowercase().as_str() {
        "repeat" | "repetir" => Some(0),
        "repeat one" | "repetir una canción" => Some(1),
        "repeat off" | "desactivar repetición" => Some(2),
        _ => None,
    }
}

fn saved_repeat(settings: &str) -> Option<u8> {
    let value = settings.split_once("\"repeat\": \"")?.1;
    ["off\"", "all\"", "one\""].iter().position(|v| value.starts_with(v)).map(|i| i as u8)
}

/// BitChord's button doesn't tell its state, but its settings file does. That is saved while its
/// window draws, 30 seconds apart at the least: until then, presses are counted from there.
// shortcut: a change made in BitChord itself shows once it is saved; read its button if it ever tells.
fn bitchord_repeat(pids: &[u32], pressed: bool) -> Option<u8> {
    static PRESSED: Mutex<Option<(SystemTime, u8)>> = Mutex::new(None);
    let exe = pids.iter().find_map(|&p| crate::smtc::exe_path(p))?;
    let file = std::path::Path::new(&exe).parent()?.join("data").join("app.ron");
    let at = std::fs::metadata(&file).ok()?.modified().ok()?;
    let mut last = PRESSED.lock().ok()?;
    let mut state = match *last {
        Some((when, state)) if at < when + Duration::from_secs(1) => state,
        _ => saved_repeat(&std::fs::read_to_string(&file).ok()?)?,
    };
    if pressed {
        state = (state + 1) % 3;
        *last = Some((SystemTime::now(), state));
    }
    Some(state)
}

fn windows_of(pids: &[u32]) -> Vec<HWND> {
    unsafe extern "system" fn each(h: HWND, all: LPARAM) -> BOOL {
        unsafe {
            if IsWindowVisible(h).as_bool() {
                (*(all.0 as *mut Vec<HWND>)).push(h);
            }
        }
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut all as *mut _ as isize));
    }
    all.retain(|h| {
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(*h, Some(&mut pid)) };
        pids.contains(&pid)
    });
    all
}

// The names are Windows'.
#[allow(non_upper_case_globals)]
fn state(e: &IUIAutomationElement) -> Option<u8> {
    let toggle: IUIAutomationTogglePattern = unsafe { e.GetCurrentPatternAs(UIA_TogglePatternId) }.ok()?;
    match unsafe { toggle.CurrentToggleState() }.ok()? {
        ToggleState_Off => Some(0),
        ToggleState_On => Some(1),
        _ => Some(2),
    }
}

fn press(e: &IUIAutomationElement) -> bool {
    unsafe {
        if let Ok(t) = e.GetCurrentPatternAs::<IUIAutomationTogglePattern>(UIA_TogglePatternId) {
            return t.Toggle().is_ok();
        }
        e.GetCurrentPatternAs::<IUIAutomationInvokePattern>(UIA_InvokePatternId).is_ok_and(|p| p.Invoke().is_ok())
    }
}

/// Looks for the buttons in the windows of these processes, and presses one if asked to. Returns
/// what there is, and whether the press was taken. The player answers this: never on a thread
/// that others wait for.
pub fn look(pids: &[u32], exes: &[String], wanted: Option<Kind>) -> (Found, bool) {
    look_in(pids, exes, wanted).unwrap_or_default()
}

fn look_in(pids: &[u32], exes: &[String], wanted: Option<Kind>) -> windows::core::Result<(Found, bool)> {
    unsafe {
        let uia: IUIAutomation2 = CoCreateInstance(&CUIAutomation8, None, CLSCTX_ALL)?;
        // Of a player that hangs: Windows' own limit is many seconds.
        uia.SetConnectionTimeout(1000)?;
        uia.SetTransactionTimeout(1000)?;
        // A press would otherwise bring the player to the front, which closes the flyout.
        uia.SetAutoSetFocus(false)?;
        let kind = |id: UIA_CONTROLTYPE_ID| uia.CreatePropertyCondition(UIA_ControlTypePropertyId, &VARIANT::from(id.0));
        let buttons = uia.CreateOrCondition(&kind(UIA_ButtonControlTypeId)?, &kind(UIA_CheckBoxControlTypeId)?)?;
        // The names come along with the search, instead of one question to the player for each.
        let names = uia.CreateCacheRequest()?;
        names.AddProperty(UIA_NamePropertyId)?;
        for window in windows_of(pids) {
            let Ok(list) = uia.ElementFromHandle(window).and_then(|w| w.FindAllBuildCache(TreeScope_Descendants, &buttons, &names)) else { continue };
            let all: Vec<IUIAutomationElement> = (0..list.Length()?).filter_map(|i| list.GetElement(i).ok()).collect();
            let names: Vec<String> = all.iter().map(|e| e.CachedName().map(|n| n.to_string()).unwrap_or_default()).collect();
            let at = |k| pick(&names, k).map(|i| &all[i]);
            let (shuffle, repeat) = (at(Kind::Shuffle), at(Kind::Repeat));
            if shuffle.is_none() && repeat.is_none() {
                continue;
            }
            let target = wanted.and_then(|k| if k == Kind::Shuffle { shuffle } else { repeat });
            let pressed = target.is_some_and(press);
            if pressed {
                // The player shows the change with its next frame.
                std::thread::sleep(Duration::from_millis(200));
            }
            let button = |e: &IUIAutomationElement| Button { state: state(e) };
            let mut found = Found { shuffle: shuffle.map(button), repeat: repeat.map(button) };
            if let (Some(b), Some(e)) = (&mut found.repeat, repeat) {
                b.state = b.state.or_else(|| match exes.first()?.as_str() {
                    "spotifast" => spotifast_repeat(&e.CurrentName().ok()?.to_string()),
                    "bitchord" => bitchord_repeat(pids, pressed && wanted == Some(Kind::Repeat)),
                    _ => None,
                });
            }
            return Ok((found, pressed));
        }
        Ok(Default::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(names: &[&str], kind: Kind) -> Option<usize> {
        pick(&names.iter().map(|n| n.to_string()).collect::<Vec<_>>(), kind)
    }

    #[test]
    fn picks_the_players_own_buttons() {
        // BitChord's, whose shuffle also says "next", and a song called Loop.
        let bitchord = ["Shuffle up next", "Previous", "Pause", "Next", "Repeat", "Loop", "Up next"];
        assert_eq!(at(&bitchord, Kind::Shuffle), Some(0));
        assert_eq!(at(&bitchord, Kind::Repeat), Some(4));
        let spanish = ["Aleatorio", "Anterior", "Pausar", "Siguiente", "Repetir una canción"];
        assert_eq!(at(&spanish, Kind::Shuffle), Some(0));
        assert_eq!(at(&spanish, Kind::Repeat), Some(4));
    }

    #[test]
    fn reads_spotifasts_repeat() {
        assert_eq!(["Repetir", "Repeat one", "Desactivar repetición", "Wiederholen"].map(spotifast_repeat), [Some(0), Some(1), Some(2), None]);
    }

    #[test]
    fn reads_bitchords_repeat() {
        let of = |v: &str| saved_repeat(&format!("{{\n    \"volume\": \"1\",\n    \"repeat\": \"{v}\",\n}}"));
        assert_eq!(["off", "all", "one", "other"].map(of), [Some(0), Some(1), Some(2), None]);
        assert_eq!(saved_repeat("{}"), None);
    }

    #[test]
    fn leaves_other_buttons_alone() {
        // A playlist's own, far from the player's.
        let page = ["Shuffle", "Play", "Like", "Share", "Previous", "Pause", "Next"];
        assert_eq!(at(&page, Kind::Shuffle), None);
        assert_eq!(at(&["Shuffle", "Repeat"], Kind::Shuffle), None);
        assert_eq!(at(&[], Kind::Repeat), None);
        assert_eq!(at(&["Shuffle up next"], Kind::Shuffle), None);
    }
}
