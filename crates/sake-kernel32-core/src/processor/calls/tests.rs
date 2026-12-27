use proptest::prelude::*;
use sake_ordered::BTreeMap;
use sake_winapi::args::Number;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{Portable, ProcessorInfoAt, SystemInfoOut};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{
    CORES, Processors, get_logical_processor_information, get_logical_processor_information_ex, get_native_system_info, get_system_info, is_processor_feature_present,
    is_wow64_process, is_wow64_process2, node_processor_mask, node_processor_mask_ex, processors_in_group,
};
use crate::handles::{Handle, Handles, Object};
use crate::testing::process;

/// 0x1000 から 0x1000 バイトを持つメモリ。
fn memory() -> BTreeMap<u32, u8> {
    (0x1000..0x2000).map(|at| (at, 0xAA)).collect()
}

/// `memory` の `at` の 32 ビット。
fn dword(memory: &BTreeMap<u32, u8>, at: u32) -> u32 {
    u32::from_le_bytes(std::array::from_fn(|i| *memory.get(&at.wrapping_add(u32::try_from(i).unwrap())).unwrap()))
}

/// `handles` と `memory` を幅 `word` で `call` に貸す。
fn with(handles: &Handles, memory: &mut BTreeMap<u32, u8>, word: Word, call: impl FnOnce(Processors<'_>) -> Result<Answer, Halt>) -> Result<Answer, Halt> {
    let (_, process) = process();
    call(Processors { handles, guest: Guest::new(memory, process), word })
}

fn out(at: u64) -> SystemInfoOut {
    SystemInfoOut::from_slot(at, Word::Narrow).unwrap()
}

proptest! {
    /// 組は 1 つで、組 0 と全ての組だけが CPU を持つ。
    #[test]
    fn counts_answer_only_the_one_group(group in any::<u32>()) {
        let handles = Handles::default();
        let answer = with(&handles, &mut memory(), Word::Narrow, |state| processors_in_group(state, (Number(group),))).unwrap();
        let known = matches!(group & 0xFFFF, 0 | 0xFFFF);
        prop_assert_eq!(answer.value, if known { CORES } else { 0 });
        prop_assert_eq!(answer.error, Some(if known { WinError::INSUFFICIENT_BUFFER } else { WinError::INVALID_PARAMETER }));
    }

    /// CPU に依らない番号の答えは変わらず、表の外は偽。
    #[test]
    fn cpu_independent_features_are_fixed(feature in 64..u32::MAX) {
        let handles = Handles::default();
        let ask = |number| with(&handles, &mut memory(), Word::Narrow, |state| is_processor_feature_present(state, (Number(number),))).unwrap().value;
        prop_assert_eq!(ask(feature), 0);
        prop_assert_eq!(ask(11), 0);
        prop_assert_eq!(ask(12), 1);
    }

    /// ノード 0 だけが処理器を持ち、他のノードは何も書かない。
    #[test]
    fn only_node_zero_has_processors(node in 0..=0xFFFF_u32) {
        let handles = Handles::default();
        for ex in [false, true] {
            let mut bytes = memory();
            let answer = with(&handles, &mut bytes, Word::Narrow, |state| {
                let args = (Number(node), Va::new(0x1000));
                if ex { node_processor_mask_ex(state, args) } else { node_processor_mask(state, args) }
            })
            .unwrap();
            let used = if ex { node } else { node & 0xFF };
            prop_assert_eq!(answer.value, u32::from(used == 0));
            prop_assert_eq!(dword(&bytes, 0x1000), if used == 0 { 0xF } else { 0xAAAA_AAAA });
        }
    }

    /// SYSTEM_INFO は幅と見る側で形と中身が決まり、書けない出力先は例外。
    #[test]
    fn the_system_information_depends_on_width_and_view(wide in any::<bool>(), native in any::<bool>()) {
        let word = if wide { Word::Wide } else { Word::Narrow };
        let (architecture, len) = match (wide, native) {
            (false, false) => (0, 36),
            (false, true) => (9, 36),
            (true, _) => (9, 48),
        };
        let handles = Handles::default();
        let mut bytes = memory();
        let ask = |state: Processors<'_>, at| if native { get_native_system_info(state, (out(at),)) } else { get_system_info(state, (out(at),)) };
        with(&handles, &mut bytes, word, |state| ask(state, 0x1000)).unwrap();
        prop_assert_eq!(dword(&bytes, 0x1000), architecture);
        prop_assert_eq!(bytes.get(&0x1000_u32.wrapping_add(len)), Some(&0xAA));
        prop_assert_ne!(bytes.get(&0x0FFF_u32.wrapping_add(len)), Some(&0xAA));
        let unwritable = with(&handles, &mut bytes, word, |state| ask(state, 0x9000));
        prop_assert!(matches!(unwritable, Err(Halt::Fault(_))));
    }

    /// 自分のプロセス (疑似ハンドルと権利のあるハンドル) と NULL だけに答える。
    #[test]
    fn only_our_process_and_null_are_answered(access in any::<u32>(), stray in 0x1000..0xFFFF_0000_u32) {
        let mut handles = Handles::default();
        let opened = handles.insert(Object::Process(access)).unwrap();
        let limited = (access & 0x1000 != 0).then_some(1);
        for (handle, wow64) in [(Handle(0xFFFF_FFFF), Some(1)), (Handle(0), Some(0)), (opened, limited), (Handle(stray | 2), None)] {
            let mut bytes = memory();
            let answered = with(&handles, &mut bytes, Word::Narrow, |state| is_wow64_process(state, (handle, Va::new(0x1000))));
            prop_assert_eq!(answered.is_ok(), wow64.is_some());
            if let Some(wow64) = wow64 {
                prop_assert_eq!(dword(&bytes, 0x1000), wow64);
            }
            let second = with(&handles, &mut bytes, Word::Narrow, |state| is_wow64_process2(state, (handle, Va::new(0x1000), Va::new(0))));
            prop_assert_eq!(second.is_ok(), wow64.is_some());
        }
    }

    /// 並びは入れ物に入るときだけ書き、要る大きさはいつも書く。
    #[test]
    fn the_list_is_written_only_when_it_fits(capacity in prop_oneof![0..64_u32, 0x600..0x800_u32]) {
        let handles = Handles::default();
        let seeded = || {
            let mut bytes = memory();
            bytes.extend((0x1000..).zip(capacity.to_le_bytes()));
            bytes
        };
        let mut bytes = seeded();
        let old = with(&handles, &mut bytes, Word::Narrow, |state| get_logical_processor_information(state, (Va::new(0x1100), Va::new(0x1000)))).unwrap();
        prop_assert_eq!(old.value == 1, capacity >= dword(&bytes, 0x1000));
        prop_assert_eq!(dword(&bytes, 0x1100) != 0xAAAA_AAAA, old.value == 1);
        let mut bytes = seeded();
        let buffer = ProcessorInfoAt::from_slot(0x1100, Word::Narrow).unwrap();
        let ex = with(&handles, &mut bytes, Word::Narrow, |state| get_logical_processor_information_ex(state, (Number(0xFFFF), buffer, Va::new(0x1000)))).unwrap();
        prop_assert_eq!(ex.value == 1, capacity >= dword(&bytes, 0x1000));
    }
}
