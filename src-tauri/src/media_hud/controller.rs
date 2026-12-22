use super::types::*;
pub fn pick(
    rows: &[Track],
    selected: Option<usize>,
    current: Option<usize>,
    auto: bool,
) -> Option<usize> {
    let old = rows.iter().find(|t| Some(t.id) == selected);
    let cur = rows.iter().find(|t| Some(t.id) == current);
    if auto && old.is_none_or(|t| !t.playing) {
        cur.filter(|t| t.playing)
            .or_else(|| rows.iter().find(|t| t.playing))
    } else {
        None
    }
    .or(old)
    .or(cur)
    .or(rows.first())
    .map(|t| t.id)
}
pub fn end_edge(total: i64) -> i64 {
    (total / 25).clamp(1, 350)
}
#[derive(Default)]
pub struct EndGuard {
    armed: bool,
    fired: bool,
    was_playing: bool,
}
impl EndGuard {
    pub fn update(&mut self, pos: i64, total: i64, playing: bool) -> bool {
        if total <= 0 {
            *self = Self::default();
            return false;
        }
        let edge = end_edge(total);
        if self.fired && pos > total / 3 {
            self.was_playing = playing;
            return false;
        }
        if playing && pos < total {
            self.fired = false;
            self.armed = true;
        }
        let natural_end = !playing && self.was_playing && pos >= total.saturating_sub(5);
        let fire = self.armed && ((playing && pos >= total - edge) || natural_end);
        if fire {
            self.fired = true;
            self.armed = false;
        } else if !playing {
            // Manually pausing near the end must disarm Smart Loop so the track stays paused.
            self.armed = false;
        }
        self.was_playing = playing;
        fire
    }
}
pub fn next_repeat(old: Repeat) -> Repeat {
    match old {
        Repeat::Off => Repeat::All,
        Repeat::All => Repeat::One,
        Repeat::One => Repeat::Off,
    }
}
pub fn shuffle_result(accepted: bool) -> Result<bool, String> {
    if accepted {
        Ok(true)
    } else {
        Err("Player doesn't support shuffle".into())
    }
}
pub fn next_shuffle(old: Shuffle) -> bool {
    matches!(old, Shuffle::Off)
}
pub fn loop_result(mode: Repeat, accepted: bool, fallback: bool) -> Result<bool, String> {
    if accepted {
        Ok(false)
    } else if fallback && matches!(mode, Repeat::All | Repeat::One) {
        Ok(true)
    } else {
        Err("Player doesn't support repeat".into())
    }
}
#[test]
fn controls() {
    assert!(matches!(next_repeat(Repeat::Off), Repeat::All));
    assert!(matches!(next_repeat(Repeat::All), Repeat::One));
    assert!(matches!(next_repeat(Repeat::One), Repeat::Off));
    assert!(shuffle_result(false).is_err());
    assert!(next_shuffle(Shuffle::Off));
    assert!(!next_shuffle(Shuffle::On));
    assert!(loop_result(Repeat::All, false, false).is_err());
    assert!(!loop_result(Repeat::One, true, true).unwrap());
    assert!(loop_result(Repeat::One, false, true).unwrap());
    assert!(loop_result(Repeat::All, false, true).unwrap());
    let mut g = EndGuard::default();
    assert!(!g.update(97500, 100000, true));
    assert!(g.update(99650, 100000, true));
    assert!(!g.update(99650, 100000, true));
    assert!(!g.update(100000, 100000, false));
    assert!(!g.update(0, 100000, true));
    assert!(g.update(100000, 100000, false));
}
#[test]
fn end_once() {
    let mut g = EndGuard::default();
    assert!(!g.update(0, 0, true));
    assert!(!g.update(500, 2000, true));
    assert!(g.update(1999, 2000, false));
    assert!(!g.update(2000, 2000, false));
}

#[test]
fn smart_loop_rejects_manual_pause_near_end() {
    let mut g = EndGuard::default();
    // Playing mid-track arms the guard.
    assert!(!g.update(50_000, 100_000, true));
    // User manually pauses 120ms before the end -> must NOT trigger Smart Loop / Play.
    assert!(!g.update(99_880, 100_000, false));
    // Staying paused near the end must continue to NOT fire.
    assert!(!g.update(99_950, 100_000, false));
    assert!(!g.update(100_000, 100_000, false));
    // Resuming and naturally reaching the exact end fires once.
    assert!(!g.update(90_000, 100_000, true));
    assert!(g.update(100_000, 100_000, false));
    assert!(!g.update(100_000, 100_000, false));
}

pub fn switch_roles(
    old: &[String],
    id: &str,
    mut set: impl FnMut(usize, &str) -> Result<(), String>,
) -> Result<(), String> {
    for i in 0..old.len() {
        if let Err(e) = set(i, id) {
            for j in (0..i).rev() {
                if !old[j].is_empty() && set(j, &old[j]).is_err() {
                    return Err(format!("{e}. Could not restore previous output"));
                }
            }
            return Err(e);
        }
    }
    Ok(())
}
#[test]
fn rollback() {
    let mut calls = vec![];
    assert!(switch_roles(&["old".into(), "old".into()], "new", |i, n| {
        calls.push(n.to_string());
        if i == 1 {
            Err("failed".into())
        } else {
            Ok(())
        }
    })
    .is_err());
    assert_eq!(calls, ["new", "new", "old"]);
}

#[test]
fn timeline_contract() {
    fn time(ms: i64) -> String {
        let n = ms.unsigned_abs() / 1000;
        let prefix = if ms < 0 { "-" } else { "" };
        if n >= 3600 {
            format!("{prefix}{}:{:02}:{:02}", n / 3600, n / 60 % 60, n % 60)
        } else {
            format!("{prefix}{}:{:02}", n / 60, n % 60)
        }
    }
    assert_eq!(time(84000), "1:24");
    assert_eq!(time(3601000), "1:00:01");
    assert_eq!(time(-141000), "-2:21");
    assert_eq!(time(0), "0:00");
    let seek = |now: u64, locked: u64, actual: u64| if now < 1200 { locked } else { actual };
    assert_eq!(seek(1199, 0, 5000), 0);
    assert_eq!(seek(1200, 0, 5000), 5000);
}
#[test]
fn seek_angles() {
    for (degrees, want) in [
        (0_f64, 0.),
        (90., 0.25),
        (180., 0.5),
        (270., 0.75),
        (360., 0.),
    ] {
        let (x, y) = degrees.to_radians().sin_cos();
        let actual = (x.atan2(y) / std::f64::consts::TAU + 1.) % 1.;
        assert!((actual - want).abs() < 1e-9)
    }
}
#[test]
fn follow_playback() {
    let tracks = [
        Track {
            id: 1,
            ..Default::default()
        },
        Track {
            id: 2,
            playing: true,
            ..Default::default()
        },
    ];
    assert_eq!(pick(&tracks, Some(1), Some(2), true), Some(2));
    assert_eq!(pick(&tracks, Some(1), Some(2), false), Some(1));
    assert_eq!(pick(&[], Some(1), None, true), None);
}
