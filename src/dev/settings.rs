//! Parse developer input before creating a window, opening saves or scheduling a capture.
use super::*;

type Setting = &'static str;
type Parsed<T> = Result<T, Setting>;

pub(super) fn tower(s: &str) -> Option<TowerKind> {
    let i = s.parse::<usize>().ok()?.checked_sub(1)?;
    TOWERS.get(i).map(|t| t.kind)
}

fn number(s: &str, low: f32, high: f32, name: Setting) -> Parsed<f32> {
    s.parse()
        .ok()
        .filter(|x| (low..=high).contains(x))
        .ok_or(name)
}

fn fields<const N: usize>(s: &str, name: Setting) -> Parsed<[&str; N]> {
    s.split(':')
        .collect::<Vec<_>>()
        .try_into()
        .map_err(|_| name)
}

impl Dev {
    pub fn from_env() -> Parsed<Self> {
        Self::parse(|name| match std::env::var(name) {
            Ok(value) => Ok(value),
            Err(std::env::VarError::NotPresent) => Ok(String::new()),
            Err(_) => Err(name),
        })
    }

    fn parse(read: impl Fn(Setting) -> Parsed<String>) -> Parsed<Self> {
        let get = |name| {
            let value = read(name)?;
            if value.len() > 4096 {
                return Err(name);
            }
            Ok(value)
        };
        let flag = |name| match get(name)?.as_str() {
            "1" => Ok(true),
            "0" | "" => Ok(false),
            _ => Err(name),
        };
        let mut dev = Dev {
            tag: get("SKARN_TAG")?,
            then: get("SKARN_THEN")?,
            ui: get("SKARN_UI")?,
            hold: flag("SKARN_HOLD")?,
            bare: flag("SKARN_BARE")?,
            scratch: flag("SKARN_SAVE")?,
            log_sound: flag("SKARN_SOUNDLOG")?,
            ..default()
        };
        if dev.tag.len() > 64
            || !dev
                .tag
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
        {
            return Err("SKARN_TAG");
        }
        if dev.tag.is_empty() {
            dev.tag = "shot".into();
        }
        let name = "SKARN_BOT";
        let bot = get(name)?;
        if !bot.is_empty() {
            let [map, level, speed] = fields(&bot, name)?;
            let map = map
                .parse::<usize>()
                .ok()
                .filter(|i| *i < MAPS.len())
                .ok_or(name)?;
            let level = *Difficulty::ALL
                .get(level.parse::<usize>().map_err(|_| name)?)
                .ok_or(name)?;
            dev.bot = Some((map, level, number(speed, 1.0, 12.0, name)?));
        }
        if !dev.then.is_empty()
            && (dev.bot.is_none()
                || !matches!(dev.then.as_str(), "menu" | "next" | "retry" | "endless"))
        {
            return Err("SKARN_THEN");
        }
        if !matches!(
            dev.ui.as_str(),
            "" | "select" | "place" | "mines" | "wire" | "strike" | "pause" | "about"
        ) && dev.ui.strip_prefix("select").and_then(tower).is_none()
        {
            return Err("SKARN_UI");
        }
        let name = "SKARN_SHOTS";
        let shots = get(name)?;
        for s in shots.split_terminator(',') {
            if let Some(delay) = s.strip_prefix('e') {
                if dev.bot.is_none() {
                    return Err(name);
                }
                dev.end_shots.push(number(delay, 0.0, 3600.0, name)?);
            } else {
                dev.shots.push(number(s, 0.0, 3600.0, name)?);
            }
        }
        if dev.shots.len() + dev.end_shots.len() > 128 {
            return Err(name);
        }
        dev.shots.sort_by(f32::total_cmp);
        dev.end_shots.sort_by(f32::total_cmp);
        let name = "SKARN_FILM";
        let film = get(name)?;
        if !film.is_empty() {
            if dev.bot.is_none() {
                return Err(name);
            }
            let [wave, delay, duration] = fields(&film, name)?;
            let wave = wave
                .parse::<usize>()
                .ok()
                .filter(|n| (1..=1000).contains(n))
                .ok_or(name)?;
            dev.film = Some(Film {
                wave,
                delay: number(delay, 0.0, 3600.0, name)?,
                frames: (number(duration, 1.0 / FPS, 300.0, name)? * FPS).round() as u32,
                shot: 0,
            });
        }
        let name = "SKARN_CAM";
        for s in get(name)?.split_terminator(',') {
            dev.cam.push(number(s, -1000.0, 1000.0, name)?);
        }
        if !dev.cam.is_empty() && (!(4..=5).contains(&dev.cam.len()) || dev.cam[3] <= 0.0) {
            return Err(name);
        }
        let name = "SKARN_SKIP";
        dev.plan = PLAN.to_vec();
        for s in get(name)?.split([',', ':']).filter(|s| !s.is_empty()) {
            let skip = tower(s).ok_or(name)?;
            dev.plan.retain(|kind| *kind != skip);
        }
        let name = "SKARN_SET";
        for record in get(name)?.split_terminator(',') {
            let [kind, x, y, level] = fields(record, name)?;
            let kind = tower(kind).ok_or(name)?;
            let x = x
                .parse()
                .ok()
                .filter(|x| (0..COLS).contains(x))
                .ok_or(name)?;
            let y = y
                .parse()
                .ok()
                .filter(|y| (0..ROWS).contains(y))
                .ok_or(name)?;
            let level = level
                .parse()
                .ok()
                .filter(|l| (1..=kind.def().cost.len()).contains(l))
                .ok_or(name)?;
            dev.set.push((kind, IVec2::new(x, y), level));
        }
        if flag("SKARN_FRAMELOG")? {
            // Films drive a synthetic clock. Stills and continuations change the workload.
            if dev.bot.is_none()
                || dev.filming()
                || !dev.shots.is_empty()
                || !dev.end_shots.is_empty()
                || !dev.then.is_empty()
            {
                return Err("SKARN_FRAMELOG");
            }
            dev.frame_log = Some(Vec::new());
        }
        if dev.scratch && !dev.active() {
            return Err("SKARN_SAVE");
        }
        if !dev.active() && (dev.bare || !dev.ui.is_empty() || !dev.cam.is_empty() || dev.log_sound)
        {
            return Err("SKARN_BOT or SKARN_SHOTS");
        }
        if dev.ui == "pause"
            && (dev.shots.is_empty() || !dev.end_shots.is_empty() || !dev.then.is_empty())
        {
            return Err("SKARN_UI");
        }
        Ok(dev)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config(values: &[(&str, &str)]) -> Parsed<Dev> {
        Dev::parse(|key| {
            Ok(values
                .iter()
                .find(|pair| pair.0 == key)
                .map_or("", |pair| pair.1)
                .into())
        })
    }
    #[test]
    fn rejects_bad_indices_nonfinite_times_and_paths_before_startup() {
        for (key, value) in [
            ("SKARN_BOT", "3:0:1"),
            ("SKARN_BOT", "1:600:3"),
            ("SKARN_BOT", "0:1:NaN"),
            ("SKARN_BOT", "1:1:13"),
            ("SKARN_SET", "0:4:2:1"),
            ("SKARN_SET", "1:26:2:1"),
            ("SKARN_SET", "1:3:2:4"),
            ("SKARN_SKIP", "0"),
            ("SKARN_UI", "select99"),
            ("SKARN_TAG", "../bad"),
            ("SKARN_TAG", "/tmp/file"),
            ("SKARN_SHOTS", "eNaN"),
            ("SKARN_SHOTS", "inf"),
            ("SKARN_FILM", "3:0:99999"),
            ("SKARN_CAM", "0,0,0,0"),
            ("SKARN_THEN", "unknown"),
            ("SKARN_SAVE", "maybe"),
        ] {
            assert_eq!(
                config(&[(key, value), ("SKARN_BOT", "0:1:3")]).err(),
                Some(key)
            );
        }
        assert!(config(&[("SKARN_SAVE", "1")]).is_err());
        assert!(config(&[("SKARN_SHOTS", "e1")]).is_err());
    }

    #[test]
    fn frame_log_requires_a_real_time_bot_run() {
        let bot = ("SKARN_BOT", "0:1:3");
        let log = ("SKARN_FRAMELOG", "1");
        assert!(config(&[bot]).unwrap().frame_log.is_none());
        assert_eq!(config(&[bot, log]).unwrap().frame_log, Some(vec![]));
        assert_eq!(config(&[log]).err(), Some(log.0));
        for other in [
            ("SKARN_FILM", "1:0:2"),
            ("SKARN_SHOTS", "10"),
            ("SKARN_SHOTS", "e1"),
            ("SKARN_THEN", "menu"),
        ] {
            assert_eq!(config(&[bot, log, other]).err(), Some(log.0));
        }
    }

    #[test]
    fn supported_capture_options_and_normal_startup_are_distinct() {
        let normal = config(&[]).unwrap();
        assert!(!normal.active() && !normal.scratch);
        let dev = config(&[
            ("SKARN_BOT", "2:1:5"),
            ("SKARN_SET", "9:4:3:2,1:7:5:1"),
            ("SKARN_SKIP", "9"),
            ("SKARN_TAG", "guide-01"),
            ("SKARN_UI", "select9"),
            ("SKARN_SAVE", "1"),
            ("SKARN_SHOTS", "30,5,e1"),
            ("SKARN_THEN", "menu"),
        ])
        .unwrap();
        assert!(dev.active() && dev.scratch);
        assert_eq!(dev.shots, [5.0, 30.0]);
        assert_eq!(dev.end_shots, [1.0]);
        assert_eq!(dev.set.len(), 2);
        assert!(!dev.plan.contains(&TOWERS[8].kind));
    }
}
