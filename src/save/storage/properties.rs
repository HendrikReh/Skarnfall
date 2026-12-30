//! Exercise the two JSON documents without touching a player's profile.
use super::*;
use proptest::{collection::vec, prelude::*};

proptest! {
    #![proptest_config(crate::properties::config())]

    #[test]
    fn records_are_monotonic_and_independent_of_settings(
        results in vec((0..MAPS.len(), 0..LEVELS, 0..=3u8, any::<u32>()), 1..50),
        volumes in [0..=10i8, 0..=10i8, 0..=10i8],
        level in 0..LEVELS, reduce_motion in any::<bool>(),
    ) {
        let mut save = Save {
            music: volumes[0], effects: volumes[1], voice: volumes[2],
            difficulty: Difficulty::ALL[level], reduce_motion, ..Save::default()
        };
        let mut marks = [[0u8; LEVELS]; MAPS.len()];
        let mut waves = [[0u32; LEVELS]; MAPS.len()];
        for (map, index, stars, wave) in results {
            let d = Difficulty::ALL[index];
            prop_assert_eq!(save.keep_marks(map, d, stars), stars > marks[map][index]);
            prop_assert_eq!(save.keep_endless(map, d, wave as usize), wave > waves[map][index]);
            marks[map][index] = marks[map][index].max(stars);
            waves[map][index] = waves[map][index].max(wave);
        }
        let mut profile = Profile {schema_version: Profile::VERSION, records: default()};
        profile.capture(&save);
        let mut restored = Save::default();
        let bytes = serde_json::to_vec(&profile).unwrap();
        prop_assert!(decode::<Profile>(&bytes, &mut restored).is_ok());
        prop_assert_eq!(&restored, &Save { stars: marks, endless: waves, ..Save::default() });
        let bytes = serde_json::to_vec(&Settings::new(&save)).unwrap();
        prop_assert!(decode::<Settings>(&bytes, &mut restored).is_ok());
        prop_assert_eq!(restored, save);
    }

    #[test]
    fn invalid_documents_cannot_partially_replace_progress(
        map in 0..MAPS.len(), level in 0..LEVELS, invalid in 4..=u8::MAX,
        version in 2..=u32::MAX, volume in prop_oneof![i8::MIN..=-1i8, 11..=i8::MAX],
    ) {
        let mut save = Save::default();
        save.stars[map][level] = 2;
        save.endless[map][level] = 41;
        let original = save.clone();
        let mut profile = Profile { schema_version: Profile::VERSION, records: default() };
        profile.capture(&Save::default());
        let row = profile.records.get_mut(MAPS[map].id).unwrap();
        row.get_mut(Difficulty::ALL[level].id()).unwrap().marks = invalid;
        let bytes = serde_json::to_vec(&profile).unwrap();
        prop_assert!(matches!(decode::<Profile>(&bytes, &mut save), Err(LoadError::Corrupt)));
        prop_assert_eq!(&save, &original);
        let mut settings = Settings::new(&save);
        settings.music = 0;
        settings.voice = volume;
        let bytes = serde_json::to_vec(&settings).unwrap();
        prop_assert!(matches!(decode::<Settings>(&bytes, &mut save), Err(LoadError::Corrupt)));
        prop_assert_eq!(&save, &original);
        settings.schema_version = version;
        settings.voice = 0;
        let bytes = serde_json::to_vec(&settings).unwrap();
        prop_assert!(matches!(decode::<Settings>(&bytes, &mut save), Err(LoadError::Unsupported)));
        prop_assert_eq!(save, original);
    }
}
