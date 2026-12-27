//! 大文字と小文字を区別しない置き場所は、付けたときの綴りを答える。

use proptest::prelude::*;
use sake_files::store::InMemory;
use sake_files::{Failure, Files, Identity, Path, Process, Refusal, Rules, Start, Time};

const USER: Identity = Identity { user: 501, group: 20 };

fn files() -> Files<InMemory> {
    Files::new(Rules::MACOS, Start { process: Process(2), identity: USER, root: USER, mode: 0o700, mask: 0, descriptors: 8, now: Time::default() }, InMemory::new(1 << 20))
}

/// 一文字おきに大文字と小文字を入れ替える。
fn swapped(name: &str) -> String {
    name.chars().enumerate().map(|(at, letter)| if at % 2 == 0 { letter.to_ascii_uppercase() } else { letter.to_ascii_lowercase() }).collect()
}

proptest! {
    #[test]
    fn the_disk_keeps_the_spelling(name in "[a-zA-Z]{1,12}", inner in "[a-zA-Z]{1,12}") {
        let mut files = files();
        files.make_directory(Path::here(name.as_bytes()), 0o700).unwrap();
        prop_assert_eq!(files.spelling(Path::here(swapped(&name).as_bytes())).unwrap(), name.as_bytes());
        let missing = [name.as_bytes(), b"-none"].concat();
        prop_assert!(matches!(files.spelling(Path::here(&missing)), Err(Failure::Refused(Refusal::NoEntry))));
        prop_assert_eq!(files.current_spelling().unwrap(), b"/");
        files.enter(Path::here(swapped(&name).as_bytes())).unwrap();
        files.make_directory(Path::here(inner.as_bytes()), 0o700).unwrap();
        files.enter(Path::here(swapped(&inner).as_bytes())).unwrap();
        prop_assert_eq!(files.current_spelling().unwrap(), format!("/{name}/{inner}").into_bytes());
    }
}
