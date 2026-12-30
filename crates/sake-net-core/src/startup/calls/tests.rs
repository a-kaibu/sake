use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::WsaVersion;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, LastError, Operation, Step};

use super::{GetLastError, Session, Starting, wsa_cleanup, wsa_startup};
use crate::cases::Ws2_32Case;
use crate::startup::negotiate;

/// 始めた数と、閉じた回数。
#[derive(Default)]
struct Model {
    started: u32,
    closed: u32,
}

impl Session for &mut Model {
    fn started(&mut self) -> &mut u32 {
        &mut self.started
    }

    fn close_all(&mut self) -> Result<(), Halt> {
        self.closed = self.closed.wrapping_add(1);
        Ok(())
    }
}

/// `from` から `len` バイトを読み書きできるメモリ。
fn memory(from: u32, len: u32) -> BTreeMap<u32, u8> {
    (from..from.wrapping_add(len)).map(|at| (at, 0xCC)).collect()
}

fn start(started: &mut u32, memory: &mut BTreeMap<u32, u8>, version: u32, data: u32) -> Result<Answer, Halt> {
    wsa_startup(Starting { started, guest: Guest::sole(memory) }, (WsaVersion(version), Va::new(data)))
}

proptest! {
    /// 任意の順の始まりと終わりは、数の模型と合う。閉じるのは最後の一つを返した時だけ。
    #[test]
    fn the_count_matches_the_model(calls in proptest::collection::vec(proptest::option::of(prop_oneof![Just(0_u32), Just(0x0101), Just(0x0202)]), 0..24)) {
        let (mut state, mut model, mut closings) = (Model::default(), 0_u32, 0_u32);
        let mut memory = memory(0x1000, 0x200);
        for call in calls {
            match call {
                Some(version) => {
                    let supported = version != 0;
                    let answer = start(&mut state.started, &mut memory, version, 0x1000).unwrap();
                    let expected = match (supported, model) {
                        (false, _) => Answer::new(10092),
                        (true, 0) => Answer::fail(WinError::SUCCESS, 0),
                        (true, _) => Answer::new(0),
                    };
                    prop_assert_eq!(answer, expected);
                    model = model.saturating_add(u32::from(supported));
                }
                None => {
                    let answer = wsa_cleanup(&mut state, ()).unwrap();
                    let expected = if model == 0 { Answer::fail(WinError::WSA_NOT_INITIALISED, u32::MAX) } else { Answer::fail(WinError::SUCCESS, 0) };
                    prop_assert_eq!(answer, expected);
                    closings = closings.saturating_add(u32::from(model == 1));
                    model = model.saturating_sub(1);
                }
            }
            prop_assert_eq!((state.started, state.closed), (model, closings));
        }
    }

    /// 書けない WSADATA と NULL は扱わず、数を変えない。上の 16 ビットは版に含めない。
    #[test]
    fn bad_data_changes_nothing(high in any::<u16>(), data in prop_oneof![Just(0_u32), Just(0x9000)]) {
        let (mut started, mut memory) = (0, memory(0x1000, 0x200));
        let version = u32::from(high) << 16 | 0x0202;
        let refused = start(&mut started, &mut memory, version, data);
        let case = if data == 0 { Ws2_32Case::NullWsaData } else { Ws2_32Case::UnwritableWsaData };
        prop_assert_eq!(refused, Err(Halt::Refused(case.into())));
        prop_assert_eq!(started, 0);
    }

    /// WSADATA には決め方どおりの欄を書く。
    #[test]
    fn the_fields_are_written(version in prop_oneof![Just(0_u16), Just(0x0101), Just(0x0002), Just(0x0202), Just(0x0303)]) {
        let (mut started, mut memory) = (0, memory(0x1000, 0x200));
        prop_assert!(start(&mut started, &mut memory, u32::from(version), 0x1000).is_ok());
        let negotiated = negotiate(version).unwrap();
        for (from, bytes) in negotiated.writes(0x1000) {
            for (at, byte) in (from..).zip(bytes) {
                prop_assert_eq!(memory.get(&at), Some(&byte));
            }
        }
    }

    /// WSAGetLastError は読んだ番号をそのまま返す。
    #[test]
    fn the_last_error_is_returned(error in any::<u32>()) {
        prop_assert_eq!(GetLastError::start((), ()), Ok(Step::Ask(LastError, ())));
        prop_assert_eq!(GetLastError::resume((), (), error), Ok(Step::Done(Answer::new(error))));
    }
}
