use super::audio_output::Devices;
use crate::{
    media_hud::{controller::*, labels, types::*, Request},
    settings::Settings,
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicU32, Ordering},
        mpsc::Receiver,
        Arc,
    },
    thread,
};
use tauri::{AppHandle, Emitter};
use windows::{
    core::{Interface, Result as Win},
    Foundation::TypedEventHandler,
    Media::{Control::*, MediaPlaybackAutoRepeatMode as Mode},
    Storage::Streams::DataReader,
    Win32::{System::Com::*, UI::Input::KeyboardAndMouse::*},
};
use windows_sys::Win32::{System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*};
type Manager = GlobalSystemMediaTransportControlsSessionManager;
type Session = GlobalSystemMediaTransportControlsSession;
type Status = GlobalSystemMediaTransportControlsSessionPlaybackStatus;
const EVENT: u32 = WM_APP + 132;
pub fn signal(id: u32, event: usize) {
    if id != 0 {
        unsafe {
            PostThreadMessageW(id, EVENT, event, 0);
        }
    }
}
pub fn start(
    app: AppHandle,
    s: Settings,
    rx: Receiver<Request>,
) -> (impl Fn() + Send + Sync, thread::JoinHandle<()>) {
    let id = Arc::new(AtomicU32::new(0));
    let wake = id.clone();
    let j = thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let tid = GetCurrentThreadId();
        let mut msg = std::mem::zeroed();
        PeekMessageW(&mut msg, std::ptr::null_mut(), 0, 0, PM_NOREMOVE);
        id.store(tid, Ordering::Release);
        signal(tid, 0);
        run(app, s, tid, rx);
        CoUninitialize();
    });
    (move || signal(wake.load(Ordering::Acquire), 0), j)
}
fn shortcut(s: &Settings) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    if !s.media_hotkey_enabled {
        return None;
    }
    let upper = s.media_hotkey.to_ascii_uppercase();
    let mut parts = upper.split('+');
    let key = parts.next_back()?.trim().as_bytes();
    if key.len() != 1 || !key[0].is_ascii_alphanumeric() {
        return None;
    }
    let mut mods = MOD_NOREPEAT;
    for p in parts {
        mods |= match p.trim() {
            "CTRL" => MOD_CONTROL,
            "ALT" => MOD_ALT,
            "SHIFT" => MOD_SHIFT,
            "WIN" => MOD_WIN,
            _ => return None,
        }
    }
    (mods != MOD_NOREPEAT).then_some((mods, key[0] as u32))
}
fn run(app: AppHandle, mut s: Settings, id: u32, rx: Receiver<Request>) {
    let mut engine = s.media_enabled.then(|| Engine::new(id));
    let mut hot = None;
    let mut initial = true;
    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
        if msg.message == WM_HOTKEY {
            let _ = app.emit(
                "media:toggle",
                if s.bar_enabled {
                    "bar"
                } else if s.dock_enabled {
                    "dock"
                } else {
                    ""
                },
            );
            continue;
        }
        if msg.message != EVENT && msg.message != WM_TIMER {
            unsafe {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            continue;
        }
        let mut event = if msg.message == WM_TIMER {
            5
        } else {
            msg.wParam
        };
        if event == 0 {
            let mut changed = std::mem::take(&mut initial);
            while let Ok(r) = rx.try_recv() {
                match r {
                    Request::Exit => {
                        drop(engine);
                        unsafe {
                            let _ = UnregisterHotKey(None, 13);
                        }
                        return;
                    }
                    Request::Configure(next) => {
                        changed |= s.media_enabled != next.media_enabled
                            || s.media_show_album_art != next.media_show_album_art
                            || s.media_excluded_apps != next.media_excluded_apps
                            || s.media_auto_switch_session != next.media_auto_switch_session
                            || s.media_smart_loop_fallback != next.media_smart_loop_fallback
                            || s.media_hotkey_enabled != next.media_hotkey_enabled
                            || s.media_hotkey != next.media_hotkey;
                        let disabled = s.media_enabled && !next.media_enabled;
                        s = *next;
                        if disabled {
                            engine = None;
                            let _ = app.emit("media:state", serde_json::json!({"sessions":[]}));
                            let _ = app.emit("media:outputs", Vec::<String>::new());
                            let _ = app.emit("media:volume", &Volume::default());
                        } else if s.media_enabled && engine.is_none() {
                            engine = Some(Engine::new(id))
                        }
                    }
                    Request::Action(a, expected_session, tx) => {
                        changed = true;
                        event = match a {
                            Action::Refresh => 0,
                            Action::Switch(_) => 2,
                            Action::Volume(_) | Action::Mute | Action::Up | Action::Down => 3,
                            _ => 1,
                        };
                        let result = engine
                            .as_mut()
                            .ok_or_else(|| "Media is disabled".to_string())
                            .and_then(|e| e.action(a, expected_session, &s));
                        if let Some(e) = &engine {
                            if e.announce {
                                let _ = app.emit("media:error", "Smart loop active");
                            }
                        }
                        let _ = tx.send(result);
                    }
                    Request::QueryPlaying(tx) => {
                        let playing = engine.as_ref().is_some_and(|e| e.is_any_playing());
                        let _ = tx.send(playing);
                    }
                    Request::CallPause(tx) => {
                        let paused_id = engine.as_mut().and_then(|e| e.pause_if_playing());
                        if paused_id.is_some() {
                            changed = true;
                            event = 1;
                        }
                        let _ = tx.send(paused_id);
                    }
                    Request::CallResume(session_id, tx) => {
                        let resumed = engine
                            .as_mut()
                            .is_some_and(|e| e.resume_if_paused(session_id));
                        if resumed {
                            changed = true;
                            event = 1;
                        }
                        let _ = tx.send(resumed);
                    }
                }
            }
            if !changed && hot == shortcut(&s).filter(|_| s.media_enabled) {
                continue;
            }
        }
        let wanted = shortcut(&s).filter(|_| s.media_enabled);
        if wanted != hot {
            unsafe {
                let _ = UnregisterHotKey(None, 13);
                if let Some((m, k)) = wanted {
                    if RegisterHotKey(None, 13, m, k).is_err() {
                        let _ = app.emit("media:error", "Shortcut unavailable");
                    }
                }
            }
            hot = wanted
        }
        if let Some(e) = &mut engine {
            e.publish(&app, &s, event);
        }
    }
}
type Remove = Box<dyn FnOnce()>;
#[derive(Default)]
struct Tokens(Vec<Remove>);
impl Drop for Tokens {
    fn drop(&mut self) {
        for f in self.0.drain(..) {
            f()
        }
    }
}
macro_rules! listen {
    ($tokens:expr,$obj:expr,$add:ident,$remove:ident,$tid:expr,$event:expr) => {{
        let tid = $tid;
        if let Ok(token) = $obj.$add(&TypedEventHandler::new(move |_, _| {
            signal(tid, $event);
            Ok(())
        })) {
            let owner = $obj.clone();
            $tokens.0.push(Box::new(move || {
                let _ = owner.$remove(token);
            }));
        }
    }};
}
struct Engine {
    id: u32,
    manager: Option<Manager>,
    _tokens: Tokens,
    subscriptions: HashMap<usize, Tokens>,
    headphones: bool,
    audio: Option<Devices>,
    sessions: Vec<(Session, Track)>,
    selected: Option<usize>,
    manual: bool,
    announce: bool,
    smart: Option<(usize, String)>,
    guard: EndGuard,
    timer: usize,
    pending_shuffle: Option<(usize, bool, std::time::Instant)>,
    shuffle_timer: usize,
    pending_repeat: Option<(usize, String, Repeat, std::time::Instant)>,
    repeat_timer: usize,
}
impl Drop for Engine {
    fn drop(&mut self) {
        self.cancel_timer();
        self.cancel_shuffle_timer();
        self.cancel_repeat_timer();
    }
}
fn key(s: &Session) -> usize {
    // Keep interface addresses out of the WebView and stay within JS integer precision.
    use std::hash::{Hash, Hasher};
    let mut hash = std::collections::hash_map::DefaultHasher::new();
    s.as_raw().hash(&mut hash);
    (hash.finish() & ((1_u64 << 53) - 1)) as usize
}
fn artwork(p: &GlobalSystemMediaTransportControlsSessionMediaProperties) -> Win<Option<String>> {
    let stream = p.Thumbnail()?.OpenReadAsync()?.join()?;
    let n = stream.Size()?;
    if n == 0 || n > labels::LIMIT as u64 {
        return Ok(None);
    }
    let reader = DataReader::CreateDataReader(&stream.GetInputStreamAt(0)?)?;
    if reader.LoadAsync(n as u32)?.join()? != n as u32 {
        return Ok(None);
    }
    let mut b = vec![0; n as usize];
    reader.ReadBytes(&mut b)?;
    Ok(labels::thumbnail(&b))
}
fn timestamp() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
fn read(session: &Session, t: &mut Track, metadata: bool, art: bool) {
    if metadata {
        if let Ok(p) = session.TryGetMediaPropertiesAsync().and_then(|a| a.join()) {
            t.title = labels::clean(&p.Title().unwrap_or_default().to_string());
            t.artist = labels::clean(&p.Artist().unwrap_or_default().to_string());
            t.art = if art {
                artwork(&p).ok().flatten()
            } else {
                None
            };
        }
    }
    if let Ok(p) = session.GetPlaybackInfo() {
        t.playing = p.PlaybackStatus() == Ok(Status::Playing);
        t.playback_rate = p.PlaybackRate().and_then(|r| r.Value()).unwrap_or(1.);
        t.shuffle = if p.IsShuffleActive().and_then(|r| r.Value()).unwrap_or(false) {
            Shuffle::On
        } else {
            Shuffle::Off
        };
        t.repeat = match p.AutoRepeatMode().and_then(|r| r.Value()) {
            Ok(Mode::List) => Repeat::All,
            Ok(Mode::Track) => Repeat::One,
            _ => Repeat::Off,
        };
        if let Ok(c) = p.Controls() {
            t.can_shuffle = c.IsShuffleEnabled().unwrap_or(false);
            t.can_repeat = c.IsRepeatEnabled().unwrap_or(false);
            t.can_seek = c.IsPlaybackPositionEnabled().unwrap_or(false);
        } else {
            t.can_shuffle = false;
            t.can_repeat = false;
            t.can_seek = false;
        }
    }
    if let Ok(p) = session.GetTimelineProperties() {
        t.duration_ms = (p.EndTime().unwrap_or_default().Duration / 10000).max(0);
        t.position_ms = (p.Position().unwrap_or_default().Duration / 10000).max(0);
        t.last_updated_ms = p
            .LastUpdatedTime()
            .map(|d| d.UniversalTime / 10000 - 11644473600000)
            .unwrap_or_default();
    }
}
pub(super) fn media_key(v: VIRTUAL_KEY) -> bool {
    unsafe {
        let input = |flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: v,
                    dwFlags: flags,
                    ..Default::default()
                },
            },
        };
        SendInput(
            &[input(KEYBD_EVENT_FLAGS(0)), input(KEYEVENTF_KEYUP)],
            std::mem::size_of::<INPUT>() as i32,
        ) == 2
    }
}
impl Engine {
    fn new(id: u32) -> Self {
        let manager = Manager::RequestAsync().and_then(|a| a.join()).ok();
        let mut tokens = Tokens::default();
        if let Some(m) = &manager {
            listen!(tokens, m, SessionsChanged, RemoveSessionsChanged, id, 1);
            listen!(
                tokens,
                m,
                CurrentSessionChanged,
                RemoveCurrentSessionChanged,
                id,
                1
            );
        }
        Self {
            id,
            manager,
            _tokens: tokens,
            subscriptions: HashMap::new(),
            headphones: false,
            audio: Devices::new(id).ok(),
            sessions: vec![],
            selected: None,
            manual: false,
            announce: false,
            smart: None,
            guard: EndGuard::default(),
            timer: 0,
            pending_shuffle: None,
            shuffle_timer: 0,
            pending_repeat: None,
            repeat_timer: 0,
        }
    }
    fn cancel_timer(&mut self) {
        if self.timer != 0 {
            unsafe {
                KillTimer(std::ptr::null_mut(), self.timer);
            }
            self.timer = 0
        }
    }
    fn cancel_shuffle_timer(&mut self) {
        if self.shuffle_timer != 0 {
            unsafe {
                KillTimer(std::ptr::null_mut(), self.shuffle_timer);
            }
            self.shuffle_timer = 0
        }
    }
    fn cancel_repeat_timer(&mut self) {
        if self.repeat_timer != 0 {
            unsafe {
                KillTimer(std::ptr::null_mut(), self.repeat_timer);
            }
            self.repeat_timer = 0
        }
    }
    fn publish(&mut self, app: &AppHandle, s: &Settings, event: usize) {
        let mut unplug = false;
        if matches!(event, 0 | 2 | 3) {
            if let Some(a) = &mut self.audio {
                if event != 3 {
                    a.bind();
                    if let Ok(outputs) = a.outputs() {
                        let personal = outputs.iter().any(|o| {
                            o.active && matches!(o.icon, "headphones" | "headset" | "bluetooth")
                        });
                        unplug = self.headphones && !personal;
                        self.headphones = personal;
                        let _ = app.emit("media:outputs", &outputs);
                    }
                }
                let _ = app.emit("media:volume", &a.volume(None).unwrap_or_default());
            }
        }
        if unplug && s.media_unplug_autopause {
            if let Some(id) = self.pause_if_playing() {
                crate::usage_receipt::add(app, crate::usage_receipt::Metric::Paused, 1);
                let _ = app.emit_to("notch", "power-tools:unplug", id.to_string());
            }
        }
        if matches!(event, 2 | 3) {
            let mut tracks = self
                .sessions
                .iter()
                .map(|(_, t)| t.clone())
                .collect::<Vec<_>>();
            if let Some((id, _)) = &self.smart {
                if let Some(t) = tracks.iter_mut().find(|r| r.id == *id) {
                    t.repeat = Repeat::One
                }
            } else if let Some((id, _, wanted, _)) = &self.pending_repeat {
                if let Some(t) = tracks.iter_mut().find(|r| r.id == *id) {
                    t.repeat = *wanted
                }
            }
            let _ = app.emit(
                "media:state",
                serde_json::json!({"sessions":tracks,"selected":self.selected}),
            );
            return;
        }
        self.cancel_timer();
        let mut rows = vec![];
        let mut current = None;
        if let Some(m) = &self.manager {
            current = m.GetCurrentSession().ok().as_ref().map(key);
            if let Ok(list) = m.GetSessions() {
                for i in 0..list.Size().unwrap_or_default() {
                    let Ok(session) = list.GetAt(i) else { continue };
                    let id = key(&session);
                    let app_id = session
                        .SourceAppUserModelId()
                        .unwrap_or_default()
                        .to_string();
                    let source = labels::label(&app_id);
                    if s.media_excluded_apps
                        .iter()
                        .any(|n| n.eq_ignore_ascii_case(&app_id) || n.eq_ignore_ascii_case(&source))
                    {
                        continue;
                    }
                    let new = !self.subscriptions.contains_key(&id);
                    if new {
                        let mut tokens = Tokens::default();
                        listen!(
                            tokens,
                            session,
                            MediaPropertiesChanged,
                            RemoveMediaPropertiesChanged,
                            self.id,
                            4
                        );
                        listen!(
                            tokens,
                            session,
                            PlaybackInfoChanged,
                            RemovePlaybackInfoChanged,
                            self.id,
                            1
                        );
                        listen!(
                            tokens,
                            session,
                            TimelinePropertiesChanged,
                            RemoveTimelinePropertiesChanged,
                            self.id,
                            1
                        );
                        self.subscriptions.insert(id, tokens);
                    }
                    let mut t = self
                        .sessions
                        .iter()
                        .find(|(_, t)| t.id == id && t.app_id == app_id)
                        .map(|(_, t)| t.clone())
                        .unwrap_or(Track {
                            id,
                            app_id,
                            source,
                            ..Default::default()
                        });
                    read(
                        &session,
                        &mut t,
                        new || matches!(event, 0 | 4),
                        s.media_show_album_art,
                    );
                    rows.push((session, t))
                }
            }
        }
        self.subscriptions
            .retain(|id, _| rows.iter().any(|(_, t)| t.id == *id));
        if !rows.iter().any(|(_, t)| Some(t.id) == self.selected) {
            self.manual = false
        }
        self.sessions = rows;
        let mut tracks = self
            .sessions
            .iter()
            .map(|(_, t)| t.clone())
            .collect::<Vec<_>>();
        self.selected = pick(
            &tracks,
            self.selected,
            current,
            s.media_auto_switch_session && !self.manual,
        );
        if !s.media_smart_loop_fallback {
            self.smart = None
        }
        if let Some((id, title, wanted, at)) = self.pending_repeat.clone() {
            match tracks.iter_mut().find(|r| r.id == id) {
                None => {
                    self.pending_repeat = None;
                    self.cancel_repeat_timer();
                }
                Some(t) if t.repeat == wanted => {
                    self.pending_repeat = None;
                    self.cancel_repeat_timer();
                }
                Some(t) if at.elapsed() >= std::time::Duration::from_millis(600) => {
                    self.pending_repeat = None;
                    self.cancel_repeat_timer();
                    if s.media_smart_loop_fallback
                        && t.duration_ms > 0
                        && matches!(wanted, Repeat::All | Repeat::One)
                    {
                        self.guard = EndGuard::default();
                        self.smart = Some((id, title));
                        t.repeat = Repeat::One;
                        let _ = app.emit("media:error", "Smart loop active");
                    } else {
                        let source = t.source.clone();
                        let _ = app.emit("media:error", format!("{source} didn't apply repeat"));
                    }
                }
                Some(t) => {
                    t.repeat = wanted;
                }
            }
        }
        if let Some((id, title)) = &self.smart {
            if let Some(t) = tracks.iter_mut().find(|t| t.id == *id && t.title == *title) {
                t.repeat = Repeat::One;
                let elapsed = if t.playing && t.last_updated_ms > 0 {
                    ((timestamp() - t.last_updated_ms).max(0) as f64 * t.playback_rate) as i64
                } else {
                    0
                };
                let pos = t.position_ms.saturating_add(elapsed);
                if self.guard.update(pos, t.duration_ms, t.playing) {
                    if let Some((session, _)) = self.sessions.iter().find(|(_, r)| r.id == t.id) {
                        if session
                            .TryChangePlaybackPositionAsync(0)
                            .and_then(|a| a.join())
                            .unwrap_or(false)
                        {
                            if !t.playing {
                                let _ = session.TryPlayAsync().and_then(|a| a.join());
                            }
                            t.position_ms = 0;
                            t.last_updated_ms = timestamp();
                        } else if self
                            .sessions
                            .iter()
                            .any(|(_, track)| track.id == t.id && track.repeat != Repeat::One)
                        {
                            self.smart = None;
                            t.repeat = Repeat::Off;
                            let _ = app.emit(
                                "media:error",
                                "Player doesn't support seeking for smart loop",
                            );
                        }
                    }
                } else if t.playing && t.duration_ms - end_edge(t.duration_ms) > pos {
                    self.timer = unsafe {
                        SetTimer(
                            std::ptr::null_mut(),
                            0,
                            (((t.duration_ms - pos - end_edge(t.duration_ms)).max(0) as f64
                                / t.playback_rate.max(0.1)) as u32)
                                .max(50),
                            None,
                        )
                    }
                }
            } else {
                self.smart = None
            }
        }
        if let Some((id, wanted, at)) = self.pending_shuffle {
            match tracks.iter().find(|r| r.id == id) {
                None => {
                    self.pending_shuffle = None;
                    self.cancel_shuffle_timer();
                }
                Some(t) if matches!(t.shuffle, Shuffle::On) == wanted => {
                    self.pending_shuffle = None;
                    self.cancel_shuffle_timer();
                }
                Some(t) if at.elapsed() >= std::time::Duration::from_millis(700) => {
                    let source = t.source.clone();
                    self.pending_shuffle = None;
                    self.cancel_shuffle_timer();
                    let _ = app.emit("media:error", format!("{source} didn't apply shuffle"));
                }
                _ => {}
            }
        }
        let _ = app.emit(
            "media:state",
            serde_json::json!({"sessions":tracks,"selected":self.selected}),
        );
    }
    fn action(
        &mut self,
        a: Action,
        expected_session: Option<usize>,
        s: &Settings,
    ) -> Result<(), String> {
        self.announce = false;
        use Action::*;
        match a {
            Refresh => return Ok(()),
            Select(id) => {
                self.manual = true;
                self.selected = Some(id);
                return Ok(());
            }
            Sound => {
                return std::process::Command::new("explorer.exe")
                    .arg("ms-settings:sound")
                    .spawn()
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            Switch(_) | Up | Down | Mute | Volume(_) => {
                if self.audio.is_none() {
                    self.audio = Devices::new(self.id).ok();
                }
                let audio = self.audio.as_mut().ok_or("Audio unavailable")?;
                if let Volume(n) = a {
                    return audio.set_volume(n).map(|_| ());
                }
                if let Switch(id) = a {
                    if !s.media_output_switcher_enabled {
                        return Err("Output switching disabled".into());
                    }
                    return audio.switch(&id, s.media_switch_all_roles);
                }
                return audio
                    .volume(Some(
                        i32::from(s.media_volume_step)
                            * match a {
                                Up => 1,
                                Down => -1,
                                _ => 0,
                            },
                    ))
                    .map(|_| ());
            }
            _ => (),
        }
        let target_id = expected_session.or(self.selected);
        let (session, t) = self
            .sessions
            .iter()
            .find(|(_, t)| Some(t.id) == target_id)
            .map(|(s, t)| (s.clone(), t.clone()))
            .ok_or_else(|| {
                if expected_session.is_some() {
                    "Selected media session is no longer active".to_string()
                } else {
                    "No active media session".to_string()
                }
            })?;
        // Never fire a global media key when multiple sessions exist and a specific session
        // was targeted, so stale clicks or failed controls cannot skip a different player.
        let allow_global_key =
            s.media_key_fallback && (expected_session.is_none() || self.sessions.len() <= 1);
        let ok = |r: Win<bool>| r.unwrap_or(false);
        let success = match a {
            Play | Next | Prev => {
                let (done, v) = match a {
                    Next => (
                        ok(session.TrySkipNextAsync().and_then(|r| r.join())),
                        VK_MEDIA_NEXT_TRACK,
                    ),
                    Prev => (
                        ok(session.TrySkipPreviousAsync().and_then(|r| r.join())),
                        VK_MEDIA_PREV_TRACK,
                    ),
                    _ => {
                        let playing = session
                            .GetPlaybackInfo()
                            .and_then(|p| p.PlaybackStatus())
                            .is_ok_and(|p| p == Status::Playing);
                        (
                            ok(if playing {
                                session.TryPauseAsync()
                            } else {
                                session.TryPlayAsync()
                            }
                            .and_then(|r| r.join()))
                                || ok(session.TryTogglePlayPauseAsync().and_then(|r| r.join())),
                            VK_MEDIA_PLAY_PAUSE,
                        )
                    }
                };
                done || (allow_global_key && media_key(v))
            }
            Seek(ms) if t.duration_ms > 0 => ok(session
                .TryChangePlaybackPositionAsync(ms.clamp(0, t.duration_ms) * 10000)
                .and_then(|r| r.join())),
            Shuffle => {
                if !t.can_shuffle {
                    return Err(format!("Unsupported by {}", t.source));
                }
                let active: bool = next_shuffle(t.shuffle);
                let accepted = ok(session
                    .TryChangeShuffleActiveAsync(active)
                    .and_then(|r| r.join()));
                let _ = shuffle_result(accepted)?;
                let id = t.id;
                self.pending_shuffle = Some((id, active, std::time::Instant::now()));
                self.cancel_shuffle_timer();
                self.shuffle_timer = unsafe { SetTimer(std::ptr::null_mut(), 0, 750, None) };
                true
            }
            Loop => {
                self.pending_repeat = None;
                self.cancel_repeat_timer();
                let was_smart = self.smart.as_ref().is_some_and(|(id, _)| *id == t.id);
                if was_smart {
                    self.smart = None;
                    self.guard = EndGuard::default();
                    let _ = session
                        .TryChangeAutoRepeatModeAsync(Mode::None)
                        .and_then(|r| r.join());
                    true
                } else if !t.can_repeat {
                    if s.media_smart_loop_fallback && t.duration_ms > 0 {
                        self.guard = EndGuard::default();
                        self.smart = Some((t.id, t.title.clone()));
                        self.announce = true;
                        true
                    } else {
                        return Err("Player doesn't support repeat".into());
                    }
                } else {
                    let requested = next_repeat(t.repeat);
                    let mode = match requested {
                        Repeat::Off => Mode::None,
                        Repeat::All => Mode::List,
                        Repeat::One => Mode::Track,
                    };
                    let accepted = ok(session
                        .TryChangeAutoRepeatModeAsync(mode)
                        .and_then(|r| r.join()));
                    let fallback = loop_result(
                        requested,
                        accepted,
                        s.media_smart_loop_fallback && t.duration_ms > 0,
                    )?;
                    self.guard = EndGuard::default();
                    if fallback {
                        self.smart = Some((t.id, t.title.clone()));
                        self.announce = true;
                    } else if matches!(requested, Repeat::All | Repeat::One) {
                        let id = t.id;
                        let title = t.title.clone();
                        self.pending_repeat =
                            Some((id, title, requested, std::time::Instant::now()));
                        self.repeat_timer = unsafe { SetTimer(std::ptr::null_mut(), 0, 650, None) };
                    }
                    true
                }
            }
            _ => false,
        };
        success
            .then_some(())
            .ok_or_else(|| "Player declined this control".into())
    }

    fn is_any_playing(&self) -> bool {
        self.sessions.iter().any(|(session, _)| {
            session
                .GetPlaybackInfo()
                .and_then(|p| p.PlaybackStatus())
                .is_ok_and(|p| p == Status::Playing)
        })
    }

    fn pause_if_playing(&mut self) -> Option<usize> {
        let target = self
            .sessions
            .iter()
            .find(|(session, t)| {
                Some(t.id) == self.selected
                    && session
                        .GetPlaybackInfo()
                        .and_then(|p| p.PlaybackStatus())
                        .is_ok_and(|p| p == Status::Playing)
            })
            .or_else(|| {
                self.sessions.iter().find(|(session, _)| {
                    session
                        .GetPlaybackInfo()
                        .and_then(|p| p.PlaybackStatus())
                        .is_ok_and(|p| p == Status::Playing)
                })
            })
            .map(|(s, t)| (s.clone(), t.id));
        let (session, sid) = target?;
        let paused = session
            .TryPauseAsync()
            .and_then(|r| r.join())
            .unwrap_or(false);
        paused.then_some(sid)
    }

    fn resume_if_paused(&mut self, session_id: usize) -> bool {
        let target = self
            .sessions
            .iter()
            .find(|(session, t)| {
                t.id == session_id
                    && session
                        .GetPlaybackInfo()
                        .and_then(|p| p.PlaybackStatus())
                        .is_ok_and(|p| p == Status::Paused)
            })
            .map(|(s, _)| s.clone());
        let Some(session) = target else {
            return false;
        };
        session
            .TryPlayAsync()
            .and_then(|r| r.join())
            .unwrap_or(false)
    }
}
