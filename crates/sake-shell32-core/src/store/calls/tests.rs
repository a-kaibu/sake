//! 保管所の処理の性質。Windows との照合は guest/winprops.c の縦断試験。

use proptest::prelude::*;
use sake_winapi::args::{ComObject, Hwnd, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{APP_USER_MODEL, E_INVALIDARG, IID_IPERSIST, IID_IPROPERTYSTORE, S_OK, Stored, VT_BOOL, VT_EMPTY, VT_LPWSTR, commit, get_at, get_count, get_value, set_value, sh_get_property_store_for_window, variant};
use crate::com::release;
use crate::item::E_NOINTERFACE;
use crate::shell::Shell;
use crate::shell::testing::{Alone, DESKTOP, OUT, TEXT};
use crate::store::{E_FAIL, E_INVALID_WINDOW};

/// 鍵か IID を置く番地。
const KEY: u32 = 0x5000;
/// PROPVARIANT を置く番地。
const VALUE: u32 = 0x5100;
/// 在るウィンドウ。
const WINDOW: Hwnd = Hwnd(0x77);

/// ウィンドウ `window` の新しい保管所。
fn store(state: &mut Alone, window: Hwnd) -> ComObject {
    let iid = state.put(KEY, &IID_IPROPERTYSTORE);
    assert_eq!(sh_get_property_store_for_window(state, (window, iid, WordOut::narrow(Va::new(OUT)))).unwrap().value, S_OK);
    ComObject(state.number(OUT))
}

/// 番号 `id` の鍵を置く。
fn key(state: &mut Alone, id: u32) -> Va {
    let [f0, f1, f2, f3] = APP_USER_MODEL;
    state.put(KEY, &[f0, f1, f2, f3, id].map(u32::to_le_bytes).concat())
}

/// 番号 `id` の鍵へ、文字列 `text` か真偽 (`None` は `VT_EMPTY`) を書く。
fn write(state: &mut Alone, this: ComObject, id: u32, text: Option<&str>) -> Answer {
    let width = state.word();
    let bytes = match text {
        None => variant(VT_EMPTY, 0, width),
        Some(_) if id >= 8 => variant(VT_BOOL, 0xFFFF, width),
        Some(text) => variant(VT_LPWSTR, state.put_wide(TEXT, text).get(), width),
    };
    let value = state.put(VALUE, &bytes);
    let key = key(state, id);
    set_value(state, (this, key, value)).unwrap()
}

proptest! {
    #[test]
    fn a_store_is_made_for_any_window(window in prop_oneof![Just(0_u32), Just(DESKTOP), Just(WINDOW.0), 1_u32..100], answered in any::<bool>()) {
        let mut state = Alone::new(Word::Narrow);
        state.windows.push(WINDOW.0);
        state.put(OUT, &[0xCC; 4]);
        let iid = state.put(KEY, if answered { &IID_IPROPERTYSTORE } else { &IID_IPERSIST });
        let answer = sh_get_property_store_for_window(&mut state, (Hwnd(window), iid, WordOut::narrow(Va::new(OUT))));
        let made = state.made.first().copied();
        if window == 0 {
            prop_assert_eq!((answer, state.number(OUT)), (Ok(Answer::new(E_INVALIDARG)), 0xCCCC_CCCC));
        } else if !answered {
            prop_assert_eq!((answer, state.number(OUT)), (Ok(Answer::new(E_NOINTERFACE)), 0));
        } else if window == DESKTOP {
            prop_assert!(matches!(answer, Err(Halt::Refused(_))));
        } else {
            prop_assert_eq!(answer, Ok(if window == WINDOW.0 { Answer::new(S_OK) } else { Answer::fail(WinError::INVALID_WINDOW_HANDLE, S_OK) }));
            prop_assert_eq!(Some(state.number(OUT)), made);
        }
        prop_assert_eq!(made.is_some(), answered && window != 0 && window != DESKTOP);
    }

    #[test]
    fn what_is_written_reads_back(wide in any::<bool>(), steps in prop::collection::vec((prop::sample::select(vec![2_u32, 3, 4, 5, 8, 9]), prop::option::of("[a-z]{1,8}")), 0..12)) {
        let mut state = Alone::new(if wide { Word::Wide } else { Word::Narrow });
        state.windows.push(WINDOW.0);
        let (writer, reader) = (store(&mut state, WINDOW), store(&mut state, WINDOW));
        let mut model: Vec<(u32, String)> = Vec::new();
        for (id, text) in steps {
            prop_assert_eq!(write(&mut state, writer, id, text.as_deref()).value, S_OK);
            let at = model.iter().position(|(held, _)| *held == id);
            match (at, text) {
                (Some(at), Some(text)) => model.get_mut(at).unwrap().1 = text,
                (Some(at), None) => drop(model.remove(at)),
                (None, Some(text)) => model.push((id, text)),
                (None, None) => {}
            }
        }
        prop_assert_eq!(commit(&mut state, (writer,)), Ok(Answer::new(S_OK)));
        let counted = get_count(&mut state, (reader, Va::new(OUT))).unwrap();
        prop_assert_eq!(counted.value, if model.is_empty() { E_FAIL } else { S_OK });
        prop_assert_eq!(usize::try_from(state.number(OUT)).unwrap(), model.len());
        for (index, (id, text)) in (0..).zip(&model) {
            prop_assert_eq!(get_at(&mut state, (reader, Number(index), Va::new(OUT))).unwrap().value, S_OK);
            prop_assert_eq!(state.number(OUT.saturating_add(16)), *id);
            // GetAt の書いた鍵で、そのまま値を問える。
            prop_assert_eq!(get_value(&mut state, (reader, Va::new(OUT), Va::new(VALUE))), Ok(Answer::fail(WinError::SUCCESS, S_OK)));
            let (kind, word) = (state.number(VALUE), state.number(VALUE.saturating_add(8)));
            if *id >= 8 {
                prop_assert_eq!((kind, word), (u32::from(VT_BOOL), 0xFFFF));
            } else {
                prop_assert_eq!(kind, u32::from(VT_LPWSTR));
                prop_assert_eq!(&state.wide(word), text);
            }
        }
    }

    #[test]
    fn a_destroyed_window_takes_no_value(id in prop::sample::select(vec![2_u32, 3, 4, 5, 8, 9])) {
        let mut state = Alone::new(Word::Narrow);
        state.windows.push(WINDOW.0);
        let this = store(&mut state, WINDOW);
        state.windows.clear();
        prop_assert_eq!(write(&mut state, this, id, Some("a")), Answer::fail(WinError::INVALID_WINDOW_HANDLE, E_INVALID_WINDOW));
        prop_assert_eq!(release::<Stored>(&mut state, (this,)), Ok(Answer::new(0)));
        prop_assert!(matches!(commit(&mut state, (this,)), Err(Halt::Refused(_))));
        prop_assert!(state.made.is_empty());
    }
}
