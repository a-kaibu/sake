//! ExtractIconA の性質。Windows との照合は guest/iconnumbers.c・guest/exticon.c・guest/seldir.c の縦断試験。

use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_pe::{Data, Key, Resources};
use sake_winapi::args::{Hinstance, Index};
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt, Operation as _, Step};
use sake_winapi::word::Word;
use sake_winfiles::searching::sole::path;
use sake_winfiles::whole::{ReadWhole, Unread};

use super::{ExtractIconA, Extracted};
use crate::shell::testing::{Alone, PROGRAM, TEXT};

/// 実行ファイルを読み込んだ番地と、その中のアイコンの組の位置。
const BASE: u32 = 0x4000;
const GROUP: u32 = 0x100;

/// 名前 `name` の番号 `index` を問う。
fn ask(state: &mut Alone, name: &str, index: i32) -> Result<Step<ReadWhole, u32>, Halt> {
    let mut text = name.as_bytes().to_vec();
    text.push(0);
    let at = state.put(TEXT, &text);
    ExtractIconA::start(state, (Hinstance(0), at, Index(index.cast_unsigned())))
}

/// 番号 `ids` のアイコンの組を持つ資源の表。どの組も、像の無い同じ中身を指す。
fn groups(ids: &[u16]) -> Resources {
    let data = Data { language: 0x409, rva: GROUP, size: 6, entry: 0 };
    Resources::of(ids.iter().map(|id| ((Key::Id(14), Key::Id(*id)), vec![data])).collect::<BTreeMap<_, _>>())
}

proptest! {
    /// 実行ファイル自身は -1 で組の数、並びの順の番号と資源の番号でその組、他は 0。
    #[test]
    fn every_source_makes_its_own_icon(ids in prop::collection::btree_set(1_u16..40, 1..5), index in -45_i32..8) {
        let ids: Vec<u16> = ids.into_iter().collect();
        let mut state = Alone::new(Word::Narrow);
        state.resources = Some((BASE, groups(&ids)));
        state.put(BASE + GROUP, &[0, 0, 1, 0, 0, 0]);
        let chosen = match usize::try_from(index) {
            Ok(place) => ids.get(place).copied(),
            Err(_) => ids.iter().copied().find(|id| i32::from(*id) == index.saturating_neg() && index != -1),
        };
        let answer = ask(&mut state, PROGRAM, index)?;
        if index == -1 {
            prop_assert_eq!(answer, Step::Done(Answer::new(u32::try_from(ids.len()).unwrap())));
            return Ok(());
        }
        let expected = if chosen.is_some() { Answer::fail(WinError::RESOURCE_ENUM_USER_STOP, 1) } else { Answer::new(0) };
        prop_assert_eq!(answer, Step::Done(expected));
        prop_assert_eq!(state.icons, chosen.map(|id| Extracted::Own(Key::Id(id), None)).into_iter().collect::<Vec<_>>());
    }

    /// 他のファイルは全体を読んでから、中身の種類で答える。
    #[test]
    fn a_file_is_read_before_the_answer(index in -3_i32..4) {
        let mut state = Alone::new(Word::Narrow);
        state.tree.place(&path(&["Folder", "some.dat"]));
        prop_assert_eq!(ask(&mut state, "C:\\Folder", index)?, Step::Done(Answer::fail(WinError::ACCESS_DENIED, 0)));
        prop_assert_eq!(ask(&mut state, "C:\\Gone\\some.dat", index)?, Step::Done(Answer::fail(WinError::FILE_NOT_FOUND, 0)));
        let Step::Ask(read, next) = ask(&mut state, "c:\\folder\\SOME.DAT", index)? else { return Err(TestCaseError::fail("読まずに答えた")) };
        prop_assert_eq!(read.path.folded(), path(&["Folder", "some.dat"]).folded());
        let mut resumed = |read| ExtractIconA::resume(&mut state, next, read);
        prop_assert_eq!(resumed(Err(Unread::Empty))?, Step::Done(Answer::fail(WinError::SUCCESS, 0)));
        prop_assert_eq!(resumed(Ok(b"plain text".to_vec()))?, Step::Done(Answer::fail(WinError::SUCCESS, 0)));
        prop_assert!(matches!(resumed(Ok(b"RIFF".to_vec())), Err(Halt::Refused(_))));
        prop_assert!(matches!(resumed(Err(Unread::Shared)), Err(Halt::Refused(_))));
        let bitmap = resumed(Ok(b"BM".to_vec()))?;
        let expected = match index {
            -1 => Answer::fail(WinError::SUCCESS, 1),
            1.. => Answer::fail(WinError::SUCCESS, 0),
            _ => Answer::fail(WinError::INVALID_HANDLE, 1),
        };
        prop_assert_eq!(bitmap, Step::Done(expected));
        prop_assert_eq!(state.icons.len(), usize::from(index != -1 && index < 1));
    }
}

/// imageres.dll は測った番号だけに答え、資源の無い実行ファイルはどの番号も同じエラー。
#[test]
fn the_system_library_answers_only_the_measured_numbers() {
    let mut state = Alone::new(Word::Narrow);
    let library = "C:\\Windows\\SYSTEM32\\imageres.dll";
    assert_eq!(ask(&mut state, library, -3), Ok(Step::Done(Answer::fail(WinError::RESOURCE_ENUM_USER_STOP, 1))));
    assert_eq!(state.icons, [Extracted::Folder]);
    assert_eq!(ask(&mut state, library, -31999), Ok(Step::Done(Answer::fail(WinError::SUCCESS, 0))));
    assert!(matches!(ask(&mut state, library, 0), Err(Halt::Refused(_))));
    assert_eq!(ask(&mut state, PROGRAM, 0), Ok(Step::Done(Answer::fail(WinError::RESOURCE_DATA_NOT_FOUND, 0))));
    assert_eq!(ask(&mut state, "", 0), Ok(Step::Done(Answer::fail(WinError::INVALID_PARAMETER, 0))));
}
