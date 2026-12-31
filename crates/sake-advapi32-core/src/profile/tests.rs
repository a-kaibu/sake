use proptest::prelude::*;
use sake_kernel32_core::handles::Object;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::Answer;

use super::{NEEDED, PROFILE, get_user_profile_directory_w};
use crate::token::calls::tests::Model;
use crate::token::calls::{EFFECTIVE_TOKEN, PROCESS_TOKEN, THREAD_TOKEN};
use crate::token::{Kind, Rights, Worn};

const BUFFER: Va = Va::new(0x100);
const SIZE: Va = Va::new(0x80);

proptest! {
    /// 入るだけの文字と終わりの 0 を書き、その後ろには触れず、いつも要る長さを答える。
    #[test]
    fn a_folder_is_written_as_far_as_it_fits(room in prop_oneof![0u32..20, any::<u32>()], given: bool) {
        let mut model = Model::new();
        model.heap.guest().write_words(SIZE, &[room]).unwrap();
        let buffer = if given { BUFFER } else { Va::new(0) };
        let done = get_user_profile_directory_w(model.tokens(), (PROCESS_TOKEN, buffer, SIZE));
        let whole = given && room >= NEEDED;
        prop_assert_eq!(done, Ok(if whole { Answer::fail(WinError::SUCCESS, 1) } else { Answer::fail(WinError::INSUFFICIENT_BUFFER, 0) }));
        prop_assert_eq!(model.heap.guest().words(SIZE), Ok([NEEDED]));
        let kept = if given { room.min(NEEDED).saturating_sub(1) } else { 0 };
        let kept = usize::try_from(kept).unwrap();
        let mut units: Vec<u16> = PROFILE.encode_utf16().take(kept).collect();
        if given && room > 0 {
            units.push(0);
        }
        units.resize(16, 0xCCCC);
        let written: Vec<u8> = units.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        prop_assert_eq!(model.heap.read(BUFFER, 32), written);
    }

    /// 問う権利のあるトークンと、効いている疑似ハンドルだけが読め、他は長さに触れずに拒む。
    #[test]
    fn only_readable_tokens_have_a_folder(asked: u32, worn: bool, which in 0u32..6) {
        let mut model = Model::new();
        model.desk.mine = worn.then_some(Worn::Impersonation);
        let rights = Rights::granted(asked);
        let token = model.desk.handles.insert(Object::Token(rights, Kind::Primary)).unwrap();
        let (token, readable) = match which {
            0 => (PROCESS_TOKEN, true),
            1 => (EFFECTIVE_TOKEN, true),
            2 => (THREAD_TOKEN, worn),
            3 => (token, rights.query()),
            4 => (Handle(0x7000), false),
            _ => (Handle(0), false),
        };
        model.heap.guest().write_words(SIZE, &[NEEDED]).unwrap();
        prop_assert_eq!(get_user_profile_directory_w(model.tokens(), (token, BUFFER, Va::new(0))), Ok(Answer::fail(if token == Handle(0) { WinError::INVALID_HANDLE } else { WinError::INVALID_PARAMETER }, 0)));
        let done = get_user_profile_directory_w(model.tokens(), (token, BUFFER, SIZE));
        prop_assert_eq!(done, Ok(if readable { Answer::fail(WinError::SUCCESS, 1) } else { Answer::fail(WinError::INVALID_HANDLE, 0) }));
    }
}
