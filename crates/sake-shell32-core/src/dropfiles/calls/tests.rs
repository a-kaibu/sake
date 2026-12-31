//! 落とされた一覧を読む関数の性質。Windows との照合は guest/dropfiles.c・guest/dragaccept.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::encoding::Encoding;
use sake_kernel32_core::memory::heaps::global::Contents;
use sake_winapi::args::{Bool32, Handle, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation as _, Step};
use sake_winapi::word::Word;

use super::{AcceptFiles, DragAcceptFiles, NoWindow, drag_finish, drag_query_file_a, drag_query_file_w, drag_query_point};
use crate::shell::testing::{Alone, OUT, TEXT};

/// 一覧のハンドル。
const DROP: Handle = Handle(0x4_0000);

/// 名前 `names` を `form` の形で持つ一覧のあるプロセス。`moveable` は動かせるブロックか。
fn dropped(names: &[String], form: Encoding, moveable: bool, header: [u32; 3]) -> Alone {
    let mut state = Alone::new(Word::Narrow);
    let [x, y, nonclient] = header;
    let mut bytes: Vec<u8> = [20, x, y, nonclient, u32::from(form == Encoding::Wide)].iter().flat_map(|word: &u32| word.to_le_bytes()).collect();
    for unit in names.iter().flat_map(|name| name.bytes().chain([0])).chain([0]) {
        bytes.push(unit);
        if form == Encoding::Wide {
            bytes.push(0);
        }
    }
    let size = u32::try_from(bytes.len()).unwrap();
    state.put(TEXT, &bytes);
    state.blocks.insert(DROP.0, Contents { at: TEXT, size, resets_error: moveable });
    state
}

/// 文字の形。
fn forms() -> impl Strategy<Value = Encoding> {
    prop::sample::select(vec![Encoding::Ansi, Encoding::Wide])
}

proptest! {
    #[test]
    fn both_forms_read_the_dropped_names(names in prop::collection::vec("[a-z]{1,9}", 0..5), form in forms(), moveable in any::<bool>(), asked in forms(), room in 1_u32..12) {
        let mut state = dropped(&names, form, moveable, [0, 0, 0]);
        let row = match asked {
            Encoding::Ansi => drag_query_file_a,
            Encoding::Wide => drag_query_file_w,
        };
        let plain = |value: usize| {
            let value = u32::try_from(value).unwrap();
            Ok(if moveable { Answer::fail(WinError::SUCCESS, value) } else { Answer::new(value) })
        };
        let out = Va::new(OUT);
        prop_assert_eq!(row(&mut state, (DROP, Number(u32::MAX), Va::new(0), Number(0))), plain(names.len()));
        prop_assert_eq!(row(&mut state, (DROP, Number(u32::try_from(names.len()).unwrap()), out, Number(room))), plain(0));
        for (index, name) in (0..).zip(&names) {
            prop_assert_eq!(row(&mut state, (DROP, Number(index), Va::new(0), Number(room))), plain(name.len()));
            let kept: String = name.chars().take(usize::try_from(room).unwrap().saturating_sub(1)).collect();
            let answer = row(&mut state, (DROP, Number(index), out, Number(room)));
            if !moveable && form != asked && kept != *name {
                prop_assert_eq!(answer, Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, u32::try_from(kept.len()).unwrap())));
            } else {
                prop_assert_eq!(answer, plain(kept.len()));
            }
            let written = match asked {
                Encoding::Ansi => state.narrow(OUT),
                Encoding::Wide => state.wide(OUT),
            };
            prop_assert_eq!(written, kept);
        }
        prop_assert_eq!(row(&mut state, (Handle(0), Number(0), out, Number(room))), Ok(Answer::new(0)));
    }

    #[test]
    fn the_point_is_copied_and_the_block_is_freed_once(x in any::<u32>(), y in any::<u32>(), nonclient in 0_u32..3) {
        let mut state = dropped(&[], Encoding::Ansi, false, [x, y, nonclient]);
        prop_assert_eq!(drag_query_point(&mut state, (DROP, Va::new(OUT))), Ok(Answer::new(u32::from(nonclient == 0))));
        prop_assert_eq!((state.number(OUT), state.number(OUT.saturating_add(4))), (x, y));
        prop_assert_eq!(drag_finish(&mut state, (Handle(0),)), Ok(Answer::new(0)));
        prop_assert_eq!(drag_finish(&mut state, (DROP,)), Ok(Answer::new(0)));
        prop_assert!(state.blocks.is_empty());
        prop_assert!(matches!(drag_finish(&mut state, (DROP,)), Err(Halt::Refused(_))));
        prop_assert!(matches!(drag_query_point(&mut state, (Handle(0), Va::new(OUT))), Err(Halt::Fault(_))));
    }

    #[test]
    fn only_a_window_accepts_files(hwnd in any::<u32>(), accept in any::<u32>()) {
        let asked = DragAcceptFiles::start((), (Hwnd(hwnd), Bool32(accept)));
        prop_assert_eq!(asked, Ok(Step::Ask(AcceptFiles { window: Hwnd(hwnd), accept: accept != 0 }, ())));
        prop_assert!(matches!(DragAcceptFiles::resume((), (), NoWindow), Err(Halt::Refused(_))));
    }
}
