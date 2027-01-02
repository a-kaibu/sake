//! SHGetFileInfoA の性質。Windows との照合は guest/shdir.c・guest/seldir.c・guest/shinfo.c・guest/shexe.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{Ansi, DataLength, FileAttributes, Flags, FromArg as _, TextIn};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::FileInfoAt;
use sake_winapi::step::{Answer, Halt, Operation as _, Step};
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;
use sake_winfiles::whole::{Unread, Writers};

use super::{LOCATION, ShGetFileInfoA, Turn, is_location};
use crate::shell::testing::{Alone, OUT, TEXT};

/// 呼ぶ前のバイト。
const BEFORE: [u8; 352] = [0xAA; 352];
/// 幅 32 ビットの SHFILEINFOA の、表示する名前と型の名前の位置。
const DISPLAY: u32 = 12;
const KIND: u32 = 272;

/// ディレクトリ `Folder` とファイル `Folder\Read.txt`・`Folder\Run.exe` のある世界。
fn world() -> Alone {
    let mut state = Alone::new(Word::Narrow);
    state.tree.place(&path(&["Folder", "Read.txt"]));
    state.tree.place(&path(&["Folder", "Run.exe"]));
    state
}

/// 名前 `name` を旗 `flags` で問う。
fn ask(state: &mut Alone, name: &str, flags: u32) -> Result<Turn, Halt> {
    state.put(OUT, &BEFORE);
    let mut text = name.as_bytes().to_vec();
    text.push(0);
    state.put(TEXT, &text);
    ShGetFileInfoA::start(state, (TextIn::<Ansi>::from_arg(TEXT), FileAttributes(0), FileInfoAt::narrow(Va::new(OUT)), DataLength(352), Flags(flags)))
}

/// 出力先の全体。
fn written(state: &mut Alone) -> [u8; 352] {
    let mut bytes = [0; 352];
    state.tree.process.memory.guest().read_into(Va::new(OUT), &mut bytes).unwrap();
    bytes
}

/// 大文字と小文字を `upper` の並びで変えた `name`。
fn cased(name: &str, upper: &[bool]) -> String {
    name.chars().zip(upper.iter().cycle()).map(|(letter, upper)| if *upper { letter.to_ascii_uppercase() } else { letter.to_ascii_lowercase() }).collect()
}

proptest! {
    #[test]
    fn only_the_system_library_is_the_location(upper in prop::collection::vec(any::<bool>(), 1..8), cut in 0_usize..40) {
        let whole = cased(std::str::from_utf8(LOCATION.strip_suffix(&[0]).unwrap()).unwrap(), &upper);
        prop_assert!(is_location(whole.as_bytes()));
        let part = &whole.as_bytes()[..cut.min(whole.len())];
        prop_assert_eq!(is_location(part), part.len() == whole.len());
    }

    /// 在るものは、渡した綴りでなく在る名前で答える。問わない方の名前は空。無いものは何も書かない。
    #[test]
    fn the_named_thing_decides_the_answer(upper in prop::collection::vec(any::<bool>(), 1..8), display in any::<bool>(), kind in any::<bool>(), thing in 0_usize..4) {
        prop_assume!(display || kind);
        let (name, shown, named) = [("C:\\Folder", "Folder", "File folder"), ("C:\\Folder\\Read.txt", "Read", "Text Document"), ("C:\\Gone", "", ""), ("C:\\Gone\\Read.txt", "", "")][thing];
        let mut state = world();
        let flags = if display { 0x200 } else { 0 } | if kind { 0x400 } else { 0 };
        let turn = ask(&mut state, &cased(name, &upper), flags)?;
        if thing >= 2 {
            let error = if thing == 2 { WinError::FILE_NOT_FOUND } else { WinError::PATH_NOT_FOUND };
            prop_assert_eq!(turn, Step::Done(Answer::fail(error, 0)));
            prop_assert_eq!(written(&mut state), BEFORE);
            return Ok(());
        }
        prop_assert_eq!(turn, Step::Done(Answer::fail(WinError::SUCCESS, 1)));
        prop_assert_eq!(state.narrow(OUT + DISPLAY), if display { shown } else { "" });
        prop_assert_eq!(state.narrow(OUT + KIND), if kind { named } else { "" });
        prop_assert_eq!(state.number(OUT), 0);
        prop_assert_eq!(&written(&mut state)[4..8], &BEFORE[4..8]);
    }

    /// `.exe` は全体を読んでから答え、読めない訳ごとに別のエラーになる。答えが 0 なら何も書かない。
    #[test]
    fn a_program_is_read_before_the_answer(upper in prop::collection::vec(any::<bool>(), 1..8), contents in prop::collection::vec(any::<u8>(), 64..80), marked in any::<bool>()) {
        let mut state = world();
        let mut contents = contents;
        contents[..2].copy_from_slice(if marked { b"MZ" } else { b"XX" });
        let Step::Ask(read, info) = ask(&mut state, &cased("C:\\Folder\\Run.exe", &upper), 0x2000)? else { return Err(TestCaseError::fail("読まずに答えた")) };
        prop_assert_eq!(read.path.folded(), path(&["Folder", "Run.exe"]).folded());
        prop_assert_eq!(read.writers, Writers::Allowed);
        for (why, error) in [(Unread::Empty, WinError::FILE_INVALID), (Unread::Missing, WinError::FILE_NOT_FOUND), (Unread::Shared, WinError::SHARING_VIOLATION)] {
            prop_assert_eq!(ShGetFileInfoA::resume(&mut state, info, Err(why)), Ok(Step::Done(Answer::fail(error, 0))));
        }
        prop_assert!(matches!(ShGetFileInfoA::resume(&mut state, info, Err(Unread::Changed)), Err(Halt::Refused(_))));
        prop_assert_eq!(written(&mut state), BEFORE);
        let Step::Done(answer) = ShGetFileInfoA::resume(&mut state, info, Ok(contents))? else { return Err(TestCaseError::fail("読んだ後で頼んだ")) };
        prop_assert_eq!(answer.value != 0, marked);
        prop_assert_eq!(written(&mut state) != BEFORE, marked);
    }
}

/// 拡張子だけで決まる種類と、ディレクトリと、無い `.exe`。
#[test]
fn the_extension_decides_without_reading() {
    let mut state = world();
    state.tree.place(&path(&["Tree.exe", "inner"]));
    for (name, expected) in [
        ("C:\\x.bat", Answer::new(0x4550)),
        ("C:\\x.com", Answer::new(0x5A4D)),
        ("C:\\x.txt", Answer::new(0)),
        ("C:\\Tree.exe", Answer::fail(WinError::ACCESS_DENIED, 0)),
        ("C:\\x.exe", Answer::fail(WinError::FILE_NOT_FOUND, 0)),
    ] {
        assert_eq!(ask(&mut state, name, 0x2000), Ok(Step::Done(expected)), "{name}");
    }
}
