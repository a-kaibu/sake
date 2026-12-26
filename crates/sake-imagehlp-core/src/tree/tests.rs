use proptest::prelude::*;

use super::{Dir, Entry, Found, Tree, Wanted, prefixes, walk};

/// メモリの上の木。`files` は `\` で区切ったファイルの道筋。
struct Model {
    files: Vec<Vec<u16>>,
    /// この回数目の一覧 (0 から) で失敗させる。
    fail_at: Option<usize>,
    listed: usize,
}

impl Tree for Model {
    type Error = ();
    type Stop = ();

    fn list(&mut self, dir: &Dir) -> Result<Result<Vec<Entry>, ()>, ()> {
        let call = self.listed;
        self.listed = self.listed.saturating_add(1);
        if self.fail_at == Some(call) {
            return Ok(Err(()));
        }
        let mut entries: Vec<Entry> = Vec::new();
        for file in &self.files {
            if let Some(rest) = file.strip_prefix(dir.units()) {
                let mut parts = rest.split(|unit| *unit == 0x5C);
                let name = parts.next().expect("切り分けは一つは返す").to_vec();
                let entry = Entry { name, directory: parts.next().is_some() };
                if !entries.contains(&entry) {
                    entries.push(entry);
                }
            }
        }
        entries.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(Ok(entries))
    }

    fn matches(&self, wanted: &Wanted, name: &[u16]) -> bool {
        wanted.units() == name
    }
}

fn units(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

fn path() -> impl Strategy<Value = String> {
    proptest::collection::vec("[ab]", 1..4).prop_map(|parts| format!("r\\{}", parts.join("\\")))
}

proptest! {
    #[test]
    fn walking_finds_a_file_whenever_one_fits(files in proptest::collection::vec(path(), 0..6), name in "[ab]", fail_at in proptest::option::of(0..6usize)) {
        let files: Vec<Vec<u16>> = files.iter().map(|file| units(file)).collect();
        let wanted = Wanted::new(&units(&name));
        let exists = files.iter().any(|file| file.rsplit(|unit| *unit == 0x5C).next() == Some(wanted.units()));
        let mut model = Model { files: files.clone(), fail_at, listed: 0 };
        let found = walk(&mut model, &Dir::root(&units("r")), &wanted).expect("止める失敗は無い");
        match found {
            Found::Path(path) => prop_assert!(files.iter().any(|file| path.starts_with(file)) && path.ends_with(wanted.units())),
            Found::Nothing => prop_assert!(!exists || fail_at.is_some()),
            Found::Unlisted(()) => prop_assert_eq!(fail_at, Some(0)),
            Found::Skipped => prop_assert!(false, "短い名前は飛ばさない"),
        }
    }

    /// 一覧はつないで 260 単位まで、ファイルはその手前まで。
    #[test]
    fn a_place_takes_names_up_to_the_limit(root in 0..262usize, name in prop_oneof![0..262usize, 0..8usize]) {
        let (dir, wanted) = (Dir::root(&vec![0x61; root]), Wanted::new(&vec![0x62; name]));
        let joined = dir.file(wanted.units()).len();
        prop_assert_eq!((dir.takes(&wanted), dir.reaches(&wanted)), (joined <= 260, joined <= 259));
    }

    #[test]
    fn prefixes_end_at_separators(path in "[a:\\\\/.]{0,24}") {
        let path = units(&path);
        let ends = prefixes(&path);
        prop_assert!(ends.windows(2).all(|pair| pair[0] < pair[1]));
        prop_assert!(ends.iter().all(|at| path.get(*at) == Some(&0x5C)));
    }
}

#[test]
fn long_strings_are_dropped_and_long_places_are_skipped() {
    assert_eq!(Dir::root(&[0x61; 261]).units(), []);
    assert_eq!(Dir::root(&[0x61; 260]).units().len(), 261);
    assert_eq!(Wanted::new(&[0x61; 261]).units(), []);
    assert!(!Dir::root(&[0x61; 260]).takes(&Wanted::new(&[])));
}

#[test]
fn drive_and_share_heads_are_not_made() {
    assert_eq!(prefixes(&units("C:\\a\\b")), [4]);
    assert_eq!(prefixes(&units("\\\\server\\share\\a\\")), [16]);
    assert_eq!(prefixes(&units("\\\\server\\share")), Vec::<usize>::new());
    assert_eq!(prefixes(&units("\\")), [0]);
}
