//! The speaker's volume from one start to the next.
use ma_tui::{
    config::Config,
    volume::{load_in, save_in},
};

#[test]
fn a_speaker_gets_its_own_last_volume_back() {
    let base = std::env::temp_dir().join(format!("ma-tui-volume-{}", uuid::Uuid::new_v4()));
    let dir = base.join("made/when/needed");
    assert_eq!(load_in(&dir, "one"), None);
    save_in(&dir, "one", 35).unwrap();
    save_in(&dir, "../two/", 0).unwrap();
    save_in(&dir, "one", 40).unwrap();
    assert_eq!(load_in(&dir, "one"), Some(40));
    assert_eq!(load_in(&dir, "../two/"), Some(0));
    // Only the two values are left, both inside the directory.
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    for damaged in ["", "101", "-1", "loud"] {
        std::fs::write(dir.join("volume-one"), damaged).unwrap();
        assert_eq!(load_in(&dir, "one"), None, "{damaged}");
    }
    std::fs::remove_dir_all(&base).unwrap();
}

#[test]
fn the_volume_is_only_remembered_when_asked() {
    assert!(!Config::default().remember_volume);
    let config = Config::parse("player_id = \"one\"\nremember_volume = true").unwrap();
    assert!(config.remember_volume);
}
