//! Independent, versioned files. The last successful write is the retry boundary.
use std::{
    collections::BTreeMap,
    fs::{self, File},
    io::{self, Read, Write},
    path::{Path, PathBuf},
};

use super::*;
use crate::ui::RebuildUi;
use serde::{Deserialize, Serialize, de::DeserializeOwned};

const MAX_BYTES: u64 = 1024 * 1024;
const PROFILE: &str = "profile.json";
const SETTINGS: &str = "settings.json";

#[derive(Serialize, Deserialize, Clone, Copy, Default)]
struct Best {
    marks: u8,
    endless_best: u32,
}

#[derive(Serialize, Deserialize)]
struct Profile {
    schema_version: u32,
    records: BTreeMap<String, BTreeMap<String, Best>>,
}

#[derive(Serialize, Deserialize)]
struct Settings {
    schema_version: u32,
    difficulty: String,
    music: i8,
    effects: i8,
    voice: i8,
    #[serde(default)]
    reduce_motion: bool,
}

trait Document: Serialize + DeserializeOwned {
    const NAME: &'static str;
    const VERSION: u32 = 1;
    fn capture(&mut self, save: &Save);
    fn restore(&self, save: &mut Save) -> bool;
}

impl Document for Profile {
    const NAME: &'static str = PROFILE;

    fn capture(&mut self, save: &Save) {
        // Keep entries for retired maps and difficulties.
        for (i, map) in MAPS.iter().enumerate() {
            let row = self.records.entry(map.id.into()).or_default();
            for d in Difficulty::ALL {
                let (marks, endless_best) = save.best(i, d);
                row.insert(
                    d.id().into(),
                    Best {
                        marks,
                        endless_best,
                    },
                );
            }
        }
    }

    fn restore(&self, save: &mut Save) -> bool {
        // Do not partially apply an invalid document or unlock a map from it.
        if self
            .records
            .values()
            .flat_map(|row| row.values())
            .any(|best| best.marks > 3)
        {
            return false;
        }
        for (i, map) in MAPS.iter().enumerate() {
            for d in Difficulty::ALL {
                let best = self
                    .records
                    .get(map.id)
                    .and_then(|row| row.get(d.id()))
                    .copied()
                    .unwrap_or_default();
                save.stars[i][d as usize] = best.marks;
                save.endless[i][d as usize] = best.endless_best;
            }
        }
        true
    }
}

impl Settings {
    fn new(save: &Save) -> Self {
        Self {
            schema_version: Self::VERSION,
            difficulty: save.difficulty.id().into(),
            music: save.music,
            effects: save.effects,
            voice: save.voice,
            reduce_motion: save.reduce_motion,
        }
    }
}

impl Document for Settings {
    const NAME: &'static str = SETTINGS;
    fn capture(&mut self, save: &Save) {
        *self = Self::new(save);
    }
    fn restore(&self, save: &mut Save) -> bool {
        let Some(d) = Difficulty::ALL
            .into_iter()
            .find(|d| d.id() == self.difficulty)
        else {
            return false;
        };
        if ![self.music, self.effects, self.voice]
            .into_iter()
            .all(|n| (0..=10).contains(&n))
        {
            return false;
        }
        (save.difficulty, save.music, save.effects, save.voice) =
            (d, self.music, self.effects, self.voice);
        save.reduce_motion = self.reduce_motion;
        true
    }
}

fn read(path: &Path) -> io::Result<Option<Vec<u8>>> {
    let metadata = match path.symlink_metadata() {
        Ok(m) => m,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    if !metadata.is_file() || metadata.len() > MAX_BYTES {
        return Err(io::Error::other("expected a regular save file up to 1 MiB"));
    }
    let mut bytes = Vec::new();
    File::open(path)?
        .take(MAX_BYTES + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("save exceeds size limit"));
    }
    Ok(Some(bytes))
}

fn replace(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if bytes.len() as u64 > MAX_BYTES {
        return Err(io::Error::other("save exceeds size limit"));
    }
    let dir = path.parent().expect("save paths always have a parent");
    fs::create_dir_all(dir)?;
    let tmp = path.with_extension(format!(
        "tmp-{}-{}",
        std::process::id(),
        rand::random::<u64>()
    ));
    let mut file = File::create_new(&tmp)?;
    let result = (|| {
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(tmp);
    }
    result
}

enum LoadError {
    Corrupt,
    Unsupported,
}

fn decode<T: Document>(bytes: &[u8], save: &mut Save) -> Result<T, LoadError> {
    let value: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| LoadError::Corrupt)?;
    let version = value.get("schema_version").ok_or(LoadError::Corrupt)?;
    if version.as_u64() != Some(T::VERSION.into()) {
        return Err(LoadError::Unsupported);
    }
    let doc: T = serde_json::from_value(value).map_err(|_| LoadError::Corrupt)?;
    if !doc.restore(save) {
        return Err(LoadError::Corrupt);
    }
    Ok(doc)
}

struct Slot<T> {
    document: T,
    original: Option<Vec<u8>>,
    recovered: bool,
    blocked: bool,
    pending: bool,
}

impl<T: Document> Slot<T> {
    fn open(root: &Path, mut document: T, save: &mut Save, legacy_ok: bool) -> Self {
        document.capture(save);
        let mut slot = Self {
            document,
            original: None,
            recovered: false,
            blocked: true,
            pending: false,
        };
        let Ok(original) = read(&root.join(T::NAME)) else {
            return slot;
        };
        slot.original = original;
        if let Some(bytes) = &slot.original {
            match decode::<T>(bytes, save) {
                Ok(doc) => {
                    slot.document = doc;
                    slot.blocked = false;
                    return slot;
                }
                Err(LoadError::Unsupported) => return slot,
                Err(LoadError::Corrupt) => {}
            }
        }
        match read(&root.join("backups").join(T::NAME)) {
            Ok(Some(bytes)) => {
                let mut from_backup = save.clone();
                if let Ok(doc) = decode::<T>(&bytes, &mut from_backup) {
                    *save = from_backup;
                    slot.document = doc;
                    slot.recovered = true;
                    slot.blocked = false;
                }
            }
            Ok(None) if slot.original.is_none() && legacy_ok => slot.blocked = false,
            _ => {}
        }
        slot.pending = !slot.blocked;
        slot
    }

    fn flush(&mut self, root: &Path, save: &Save) -> io::Result<()> {
        if self.blocked || !self.pending {
            return Ok(());
        }
        let path = root.join(T::NAME);
        if read(&path)? != self.original {
            return Err(io::Error::other("save changed on disk since launch"));
        }
        self.document.capture(save);
        let bytes = serde_json::to_vec_pretty(&self.document)?;
        if let Some(old) = &self.original {
            let backup = root.join("backups").join(T::NAME);
            if self.recovered {
                // Leave the known good backup intact and retain the damaged original.
                replace(&backup.with_extension("damaged"), old)?;
            } else {
                replace(&backup, old)?;
            }
        }
        replace(&path, &bytes)?;
        self.original = Some(bytes);
        self.pending = false;
        self.recovered = false;
        Ok(())
    }
}

#[derive(Resource)]
pub struct Storage {
    root: PathBuf,
    profile: Slot<Profile>,
    settings: Slot<Settings>,
    observed: Save,
    retry_at: f64,
    failed: bool,
    recovered: bool,
}

impl Storage {
    pub fn load() -> (Save, Self) {
        let home = std::env::var_os("HOME")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute());
        if let Some(home) = home {
            return Self::open(&home.join("Library/Application Support/Skarnfall"));
        }
        // Never fall back to writing inside the working directory.
        let mut storage = Self::disabled();
        storage.profile.blocked = true;
        storage.settings.blocked = true;
        (Save::default(), storage)
    }

    pub fn disabled() -> Self {
        let save = Save::default();
        Self {
            root: PathBuf::new(),
            profile: Slot {
                document: Profile {
                    schema_version: Profile::VERSION,
                    records: default(),
                },
                original: None,
                recovered: false,
                blocked: false,
                pending: false,
            },
            settings: Slot {
                document: Settings::new(&save),
                original: None,
                recovered: false,
                blocked: false,
                pending: false,
            },
            observed: save,
            retry_at: 0.0,
            failed: false,
            recovered: false,
        }
    }

    pub(crate) fn open(root: &Path) -> (Save, Self) {
        let legacy = read(&root.join("progress.txt")).and_then(|bytes| match bytes {
            None => Ok(Save::default()),
            Some(bytes) => {
                let text = std::str::from_utf8(&bytes).map_err(io::Error::other)?;
                if !text.lines().any(|line| {
                    let Some((key, _)) = line.split_once('=') else {
                        return false;
                    };
                    let key = key.trim();
                    matches!(key, "music" | "effects" | "voice" | "difficulty")
                        || ["map", "marks", "endless"].iter().any(|prefix| {
                            key.strip_prefix(prefix)
                                .and_then(|n| n.parse::<usize>().ok())
                                .is_some_and(|i| i < OLD_MAPS.len())
                        })
                }) {
                    return Err(io::Error::other("unrecognized legacy save"));
                }
                Ok(Save::parse(text))
            }
        });
        let legacy_ok = legacy.is_ok();
        let mut save = legacy.unwrap_or_default();
        let profile = Slot::open(
            root,
            Profile {
                schema_version: Profile::VERSION,
                records: default(),
            },
            &mut save,
            legacy_ok,
        );
        let settings = Slot::open(root, Settings::new(&save), &mut save, legacy_ok);
        let recovered = profile.recovered || settings.recovered;
        let storage = Self {
            root: root.into(),
            profile,
            settings,
            observed: save.clone(),
            retry_at: 0.0,
            failed: false,
            recovered,
        };
        (save, storage)
    }

    pub fn notice(&self) -> Option<&'static str> {
        if self.profile.blocked || self.settings.blocked {
            Some("Could not load a save file. It is protected from changes. See Help.")
        } else if self.failed {
            Some("Could not save changes. Skarnfall will try again.")
        } else if self.recovered {
            Some("Recovered a save from backup. See Help.")
        } else {
            None
        }
    }

    pub fn flush(&mut self, save: &Save, now: f64) {
        if save.read_only || self.root.as_os_str().is_empty() {
            return;
        }
        if *save != self.observed {
            self.profile.pending |=
                save.stars != self.observed.stars || save.endless != self.observed.endless;
            self.settings.pending |= (
                save.music,
                save.effects,
                save.voice,
                save.difficulty,
                save.reduce_motion,
            ) != (
                self.observed.music,
                self.observed.effects,
                self.observed.voice,
                self.observed.difficulty,
                self.observed.reduce_motion,
            );
            self.observed = save.clone();
        }
        if now < self.retry_at {
            return;
        }
        let profile = self.profile.flush(&self.root, save);
        let settings = self.settings.flush(&self.root, save);
        self.failed = false;
        for result in [profile, settings] {
            if let Err(e) = result {
                warn!("Could not save changes: {e}");
                self.failed = true;
                self.retry_at = now + 5.0;
            }
        }
    }
}

pub fn persist(
    save: Res<Save>,
    mut storage: ResMut<Storage>,
    time: Res<Time<Real>>,
    mut ui: MessageWriter<RebuildUi>,
) {
    let before = storage.notice();
    storage.flush(&save, time.elapsed_secs_f64());
    if storage.notice() != before {
        ui.write(RebuildUi);
    }
}

#[cfg(test)]
mod properties;
#[cfg(test)]
mod tests {
    use super::*;
    struct Sandbox(PathBuf);
    impl Sandbox {
        fn new() -> Self {
            let path =
                std::env::temp_dir().join(format!("skarnfall-test-{}", rand::random::<u64>()));
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }
    impl Drop for Sandbox {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn motion_defaults_off_in_older_settings_and_can_change_on_its_own() {
        let dir = Sandbox::new();
        let root = &dir.0;
        let old = br#"{"schema_version":1,"difficulty":"veteran","music":3,"effects":5,"voice":7}"#;
        fs::write(root.join(SETTINGS), old).unwrap();
        let (mut save, mut storage) = Storage::open(root);
        assert!(!save.reduce_motion);
        assert_eq!((save.music, save.effects, save.voice), (3, 5, 7));
        assert_eq!(save.difficulty, Difficulty::Veteran);
        save.reduce_motion = true;
        storage.flush(&save, 0.0);
        assert_eq!(Storage::open(root).0, save);
        assert_eq!(fs::read(root.join("backups").join(SETTINGS)).unwrap(), old);
        save.reduce_motion = false;
        storage.flush(&save, 1.0);
        assert_eq!(Storage::open(root).0, save);
    }

    #[test]
    fn both_legacy_formats_migrate_once_without_touching_the_source() {
        for (text, expected) in [
            (
                include_str!("../../tests/fixtures/saves/legacy.txt"),
                (3, 0, 0),
            ),
            (
                include_str!("../../tests/fixtures/saves/records.txt"),
                (2, 1, 21),
            ),
        ] {
            let dir = Sandbox::new();
            let root = &dir.0;
            fs::write(root.join("progress.txt"), text).unwrap();
            let (save, mut storage) = Storage::open(root);
            storage.flush(&save, 0.0);
            let (saved, mut reloaded) = Storage::open(root);
            assert_eq!(storage.notice(), None);
            assert_eq!(saved, save);
            assert_eq!(
                (saved.stars[0][0], saved.stars[0][2], saved.endless[0][2]),
                expected
            );
            assert!(saved.unlocked(1));
            assert_eq!(saved.difficulty, Difficulty::Veteran);
            assert_eq!(fs::read_to_string(root.join("progress.txt")).unwrap(), text);
            let json = fs::read_to_string(root.join(PROFILE)).unwrap();
            assert!(json.contains("ochre_flats") && json.contains("veteran"));
            reloaded.flush(&saved, 1.0);
            assert!(!root.join("backups").exists());
        }
    }

    #[test]
    fn read_only_sessions_and_disabled_storage_do_not_write() {
        let dir = Sandbox::new();
        let (mut save, mut storage) = Storage::open(&dir.0);
        save.keep_marks(0, Difficulty::Regular, 2);
        save.read_only = true;
        storage.flush(&save, 0.0);
        assert!(fs::read_dir(&dir.0).unwrap().next().is_none());
        let mut disabled = Storage::disabled();
        save.read_only = false;
        disabled.flush(&save, 0.0);
        assert_eq!(disabled.notice(), None);
        assert_eq!(disabled.observed, Save::default());
    }

    #[test]
    fn unrecognized_legacy_or_oversized_profile_cannot_be_replaced() {
        let dir = Sandbox::new();
        let root = &dir.0;
        fs::write(root.join("progress.txt"), "invalid\nmap99=2").unwrap();
        let (save, mut storage) = Storage::open(root);
        assert!(storage.notice().is_some());
        storage.flush(&save, 0.0);
        let path = root.join(PROFILE);
        assert!(!path.exists());
        let oversized = vec![0; MAX_BYTES as usize + 1];
        fs::write(&path, &oversized).unwrap();
        let (mut save, mut storage) = Storage::open(root);
        assert!(storage.profile.blocked);
        save.keep_marks(0, Difficulty::Regular, 3);
        storage.flush(&save, 0.0);
        assert!(replace(&path, &oversized).is_err());
        assert_eq!(fs::read(path).unwrap(), oversized);
    }

    #[test]
    fn failed_backup_leaves_original_and_retries_without_a_better_score() {
        let dir = Sandbox::new();
        let root = &dir.0;
        let (mut save, mut storage) = Storage::open(root);
        storage.flush(&save, 0.0);
        let before = fs::read(root.join(PROFILE)).unwrap();
        fs::write(root.join("backups"), "temporary conflict").unwrap();
        assert!(save.keep_marks(0, Difficulty::Regular, 3));
        storage.flush(&save, 1.0);
        assert!(storage.notice().is_some());
        assert_eq!(fs::read(root.join(PROFILE)).unwrap(), before);
        fs::remove_file(root.join("backups")).unwrap();
        storage.flush(&save, 5.9);
        assert_eq!(fs::read(root.join(PROFILE)).unwrap(), before);
        assert!(!save.keep_marks(0, Difficulty::Regular, 3));
        storage.flush(&save, 6.0);
        assert_eq!(storage.notice(), None);
        assert_eq!(Storage::open(root).0, save);
        assert_eq!(fs::read(root.join("backups/profile.json")).unwrap(), before);
    }

    #[test]
    fn malformed_primary_uses_backup_and_preserves_damaged_file() {
        let dir = Sandbox::new();
        let root = &dir.0;
        let (mut save, mut storage) = Storage::open(root);
        save.keep_marks(0, Difficulty::Regular, 2);
        storage.flush(&save, 0.0);
        save.keep_marks(0, Difficulty::Regular, 3);
        storage.flush(&save, 1.0);
        fs::write(root.join(PROFILE), "{").unwrap();
        let (recovered, mut store) = Storage::open(root);
        assert!(store.recovered);
        assert!(store.notice().is_some());
        assert_eq!(recovered.best(0, Difficulty::Regular).0, 2);
        store.flush(&recovered, 0.0);
        assert_eq!(Storage::open(root).0, recovered);
        assert_eq!(
            fs::read(root.join("backups/profile.damaged")).unwrap(),
            b"{"
        );
    }

    #[test]
    fn corrupt_or_newer_profile_stays_untouched_while_settings_work() {
        for broken in ["{", r#"{"schema_version":2,"records":{}}"#] {
            let dir = Sandbox::new();
            let root = &dir.0;
            fs::write(root.join(PROFILE), broken).unwrap();
            let (mut save, mut store) = Storage::open(root);
            save.music = 1;
            save.keep_marks(0, Difficulty::Regular, 3);
            store.flush(&save, 0.0);
            assert!(store.notice().is_some());
            assert_eq!(fs::read_to_string(root.join(PROFILE)).unwrap(), broken);
            assert_eq!(Storage::open(root).0.music, 1);
        }
    }

    #[test]
    fn rejects_the_whole_profile_before_applying_any_record() {
        let dir = Sandbox::new();
        let broken = r#"{"schema_version":1,"records":{"ochre_flats":{
            "conscript":{"marks":3,"endless_best":19},
            "regular":{"marks":9,"endless_best":0}}}}"#;
        fs::write(dir.0.join(PROFILE), broken).unwrap();
        let (save, mut storage) = Storage::open(&dir.0);
        assert!(storage.profile.blocked);
        assert!(!save.unlocked(1));
        assert_eq!(save.best(0, Difficulty::Conscript), (0, 0));
        storage.flush(&save, 0.0);
        assert_eq!(fs::read_to_string(dir.0.join(PROFILE)).unwrap(), broken);
    }

    #[test]
    fn a_partial_legacy_file_can_start_with_a_later_map() {
        let dir = Sandbox::new();
        fs::write(dir.0.join("progress.txt"), "  marks1 =1,3,2").unwrap();
        let (save, storage) = Storage::open(&dir.0);
        assert!(!storage.profile.blocked);
        assert_eq!(save.best(1, Difficulty::Regular), (3, 0));
    }

    #[test]
    fn retired_records_survive_writes_and_stale_instances_do_not_overwrite_newer_progress() {
        let dir = Sandbox::new();
        let root = &dir.0;
        fs::write(
            root.join(PROFILE),
            r#"{"schema_version":1,"records":{"retired":{"old":{"marks":2,"endless_best":35}}}}"#,
        )
        .unwrap();
        let (mut stale, mut old) = Storage::open(root);
        let (mut save, mut current) = Storage::open(root);
        save.keep_marks(1, Difficulty::Veteran, 3);
        current.flush(&save, 0.0);
        stale.keep_marks(0, Difficulty::Regular, 1);
        old.flush(&stale, 0.0);
        assert!(old.failed);
        assert_eq!(Storage::open(root).0.stars, save.stars);
        assert!(
            fs::read_to_string(root.join(PROFILE))
                .unwrap()
                .contains("retired")
        );
    }
}
