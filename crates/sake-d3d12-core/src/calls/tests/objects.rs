//! 作って渡すオブジェクトと装置の性質。

use proptest::collection::vec;
use proptest::prelude::*;
use sake_num::guid;
use sake_winapi::adapters::DisplayAdapter;
use sake_winapi::args::{ComObject, DataLength, ValueType};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::super::lookup::{Entering, GetDebugInterface, GetInterface, enable_experimental_features};
use super::super::unknown::{add_ref, query_interface};
use super::super::{DXGI_ERROR_UNSUPPORTED, E_INVALIDARG, E_NOINTERFACE, S_FALSE, S_OK, device};
use super::{DESC, IID, OUT, READER, Shell};

const UNKNOWN: [u8; 16] = guid(0x00000000_0000_0000_C000_000000000046);
const DEVICE: [u8; 16] = guid(0x189819F1_1DB6_4B57_BE54_1821339B85F7);
const DEBUG_CLASS: [u8; 16] = guid(0xF2352AEB_DD84_49FE_B97B_A9DCFDCC1B4F);
const TILED: [u8; 16] = guid(0xC9C4725F_A81A_4F56_8C5B_C51039D694FB);

fn iid() -> impl Strategy<Value = [u8; 16]> {
    prop_oneof![Just(UNKNOWN), Just(DEVICE), Just(READER), Just(guid(0x344488B7_6846_474B_B989_F027448245E0)), Just(guid(0x7071E1F0_E84B_4B33_974F_12FA49DE65C5)), any::<[u8; 16]>()]
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    /// 渡せたときだけオブジェクトが残り、その参照は 1 で、返すと区画が全て戻る。渡せなければ区画を一つも作らない。
    #[test]
    fn nothing_is_left_unless_a_pointer_is_given(iid in iid(), debug: bool, null: bool, hole in prop::option::of(0_u32..4)) {
        let mut shell = Shell::new();
        shell.place(IID, &iid);
        shell.place(IID + 16, &DEBUG_CLASS);
        if let Some(at) = hole {
            shell.memory.remove(&OUT.saturating_add(at));
        }
        let out = Va::new(if null { 0 } else { OUT });
        let answer = if debug { shell.making::<Entering<GetDebugInterface>>((Va::new(IID), out)) } else { shell.making::<Entering<GetInterface>>((Va::new(IID + 16), Va::new(IID), out)) };
        match answer {
            Ok(Answer { value: S_OK, error: None, .. }) => {
                prop_assert!(!null && hole.is_none());
                let pointer = shell.word(OUT);
                prop_assert_eq!(add_ref(&mut shell.runtime, (ComObject(pointer),)).map(|answer| answer.value), Ok(2));
                prop_assert_eq!(shell.release(pointer).map(|answer| answer.value), Ok(1));
                prop_assert_eq!(shell.release(pointer), Ok(Answer::new(0)));
                prop_assert!(shell.release(pointer).is_err());
            }
            Ok(Answer { value: S_FALSE, .. }) => prop_assert!(null),
            Ok(Answer { value, .. }) => {
                prop_assert!(!null && hole.is_none() && value == E_NOINTERFACE);
                prop_assert_eq!(shell.word(OUT), 0);
            }
            Err(halt) => prop_assert!(!null && hole.is_some() && matches!(halt, Halt::Fault(fault) if Some(fault.addr) == hole.map(|at| OUT.saturating_add(at))), "{:?}", halt),
        }
        prop_assert!(shell.out.is_empty());
    }

    /// 装置はアダプターごとに一つで、二度目は同じものの参照が増える。最後の装置が消えると ERROR_NOT_LOCKED。
    #[test]
    fn an_adapter_has_one_device(times in 1_u32..5, known: bool, null: bool, level in prop_oneof![Just(0xB000_u32), Just(0xC200), Just(0x9100), any::<u32>()]) {
        let mut shell = Shell::new();
        shell.place(IID, if known { &DEVICE } else { &READER });
        let reached = [0x100, 0x1000, 0xB000, 0xB100, 0xC000, 0xC100].contains(&level);
        let mut pointers = Vec::new();
        for time in 0..times {
            let answer = shell.create(0, level, if null { 0 } else { OUT }, &[]).map(|answer| (answer.value, answer.error));
            let error = if time == 0 { WinError::SUCCESS } else { WinError::FILE_NOT_FOUND };
            match (reached, null, known) {
                (true, true, _) => prop_assert_eq!(answer, Ok((S_FALSE, Some(WinError::SUCCESS)))),
                (true, false, true) => {
                    prop_assert_eq!(answer, Ok((S_OK, Some(error))));
                    pointers.push(shell.word(OUT));
                }
                (true, false, false) => prop_assert_eq!(answer, Ok((E_NOINTERFACE, Some(WinError::NOT_LOCKED)))),
                (false, ..) => prop_assert!(answer.is_ok_and(|(value, _)| value == E_INVALIDARG || value == DXGI_ERROR_UNSUPPORTED)),
            }
        }
        prop_assert!(pointers.windows(2).all(|pair| pair[0] == pair[1]));
        for left in (0..pointers.len()).rev() {
            let error = (left == 0).then_some(WinError::NOT_LOCKED);
            prop_assert_eq!(shell.release(pointers[0]), Ok(Answer { error, ..Answer::new(u32::try_from(left)?) }));
        }
        prop_assert!(shell.out.is_empty());
    }

    /// 渡されたアダプターの LUID が機械のものなら、そのアダプターの装置になる。
    #[test]
    fn a_given_adapter_is_found_by_its_luid(luid in prop_oneof![Just(DisplayAdapter::Screen.luid().bytes()), Just(DisplayAdapter::Software.luid().bytes()), any::<[u8; 8]>()], refused: bool) {
        let mut shell = Shell::new();
        shell.place(IID, &DEVICE);
        let pointer = |at: u32| (0, vec![vec![0; 16], at.to_le_bytes().to_vec()]);
        let failed = (0x8000_4002, vec![vec![0; 16], vec![0; 4]]);
        let mut described = vec![0; 0x11C];
        described.extend(luid);
        let replies = [pointer(0x51), failed.clone(), failed, pointer(0x52), (if refused { 0x8000_4005 } else { 0 }, vec![described]), (0, Vec::new()), (0, Vec::new())];
        let answer = shell.create(0x51, 0xB000, OUT, &replies).map(|answer| answer.value);
        let found = DisplayAdapter::ALL.into_iter().find(|adapter| adapter.luid().bytes() == luid && !refused);
        prop_assert_eq!(answer, Ok(if found.is_some() { S_OK } else { DXGI_ERROR_UNSUPPORTED }));
        if found.is_some() {
            let this = ComObject(shell.word(OUT));
            prop_assert_eq!(device::get_adapter_luid(shell.state(), (this, Va::new(OUT))), Ok(Answer::new(OUT)));
            prop_assert_eq!(shell.bytes(OUT, 8), luid.to_vec());
            prop_assert_eq!(device::get_node_count(&mut shell.runtime, (this,)), Ok(Answer::new(1)));
        } else {
            prop_assert_eq!(shell.word(OUT), 0);
        }
    }

    /// 入れられる機能だけの列のときだけ切り替わり、変わったときだけ生きている装置が外れる。
    #[test]
    fn a_switch_removes_the_living_device(switches in vec((0_u32..3, any::<bool>()), 0..5)) {
        let mut shell = Shell::new();
        shell.place(IID, &DEVICE);
        prop_assert!(shell.create(0, 0xB000, OUT, &[]).is_ok());
        let this = ComObject(shell.word(OUT));
        let (mut tiled, mut removed) = (false, false);
        for (count, strange) in switches {
            shell.place(DESC, &[TILED, if strange { UNKNOWN } else { TILED }].concat());
            let refused = strange && count == 2;
            let answer = enable_experimental_features(shell.state(), (DataLength(count), Va::new(DESC), Va::new(0), Va::new(0)));
            prop_assert_eq!(answer, Ok(Answer::new(if refused { E_NOINTERFACE } else { S_OK })));
            if !refused {
                removed |= tiled != (count != 0);
                tiled = count != 0;
            }
            let reason = device::get_device_removed_reason(&mut shell.runtime, (this,)).map(|answer| answer.value != S_OK);
            prop_assert_eq!(reason, Ok(removed));
        }
        prop_assert_eq!(device::get_descriptor_handle_increment_size(&mut shell.runtime, (this, ValueType(0))), Ok(Answer::new(64)));
        prop_assert_eq!(query_interface(shell.state(), (this, Va::new(IID), Va::new(OUT))), Ok(Answer::new(S_OK)));
    }
}
