//! 測った組と golden の突き合わせ。

use super::{CLASS_DLLS, matching_set};

/// 組を測ったゲストの golden。
const GOLDENS: [(&str, &str); 4] = [
    ("richedit", include_str!("../../../../../guest/richedit.golden")),
    ("richctl", include_str!("../../../../../guest/richctl.golden")),
    ("richwiz", include_str!("../../../../../guest/richwiz.golden")),
    ("richbare", include_str!("../../../../../guest/richbare.golden")),
];

/// クラスだけの DLL の測った組は、そのゲストの golden の known の行 (と読み込みの行) と同じ: 1 の名前は数える DLL か組の他の DLL、
/// 0 の名前は組の読み込まれていなかった DLL で、どちらにも同じ名前は無い。
#[test]
fn class_dll_sets_match_their_goldens() {
    for class in &CLASS_DLLS {
        for set in class.sets {
            let path = set.guest;
            let golden = GOLDENS.iter().find(|(guest, _)| *guest == set.guest).map_or("", |(_, text)| *text);
            // known の行と、読み込みの行の riched20・msftedit (guest/richedit.golden)。
            let mut fields: Vec<&str> = Vec::new();
            for line in golden.lines() {
                if !line.starts_with(set.line) && !line.starts_with("load.riched32=") {
                    continue;
                }
                for field in line.split(' ') {
                    let key = field.split_once('=').map(|(key, _)| key);
                    if key.is_some_and(|key| !["load.riched32", "error", "same"].contains(&key)) {
                        fields.push(field);
                    }
                }
            }
            let mut present: Vec<&str> = Vec::new();
            let mut absent: Vec<&str> = Vec::new();
            for field in fields {
                let (name, value) = field.split_once('=').unwrap_or_default();
                let stem = name.strip_suffix(".dll").unwrap_or(name);
                if value == "0x00000001" { present.push(stem) } else { absent.push(stem) }
            }
            assert!(!present.is_empty(), "{path}");
            // クラスだけの DLL そのものを問うた golden (guest/richwiz.golden) では、それも読み込まれている。
            assert!(!absent.contains(&class.name), "{path}");
            present.retain(|name| *name != class.name);
            assert!(class.runtimes.iter().all(|runtime| !present.contains(runtime) && !absent.contains(runtime)), "{path}");
            assert!(set.imports.iter().all(|import| class.always_loads(import) || set.extra.contains(import)), "{path}");
            let mut wanted: Vec<&str> = class.loads.iter().copied().flatten().chain(set.extra).copied().filter(|name| present.contains(name) || absent.contains(name)).collect();
            wanted.sort_unstable();
            present.sort_unstable();
            assert_eq!(present, wanted, "{path}");
            let mut listed: Vec<&str> = set.absent.to_vec();
            listed.sort_unstable();
            absent.sort_unstable();
            assert_eq!(absent, listed, "{path}");
            let found = matching_set(class, set.imports).and_then(|index| index.of(class));
            assert_eq!(found, Some(set), "{path}");
        }
    }
}
