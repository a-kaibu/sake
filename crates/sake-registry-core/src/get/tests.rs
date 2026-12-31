use proptest::prelude::*;

use super::*;
use crate::keys::Wide;
use crate::testing::{DATA, Machine, NAME, NULL, OUT, SIZE};
use crate::tree::{REG_EXPAND_SZ, REG_SZ};

/// 読んだ中身を置く所。
const READ: Va = Va::new(0x900);
/// RRF_RT_REG_SZ
const ONLY_TEXT: u32 = 0x2;

proptest! {
    /// 失敗すれば、頼んだときだけ入れ物が 0 で埋まる。展開した文字列は REG_SZ として読める。
    #[test]
    fn a_failure_zeroes_the_buffer(text in "[a-z]{1,8}", expands: bool, zeroes: bool, room in 2u32..80) {
        let mut machine = Machine::new();
        let base = machine.base();
        let (key, _) = machine.create(base, "k", 0x3);
        machine.store(key, "v", (if expands { REG_EXPAND_SZ } else { REG_SZ }, &text));
        machine.spell(Encoding::Wide, NAME, "v");
        machine.set(SIZE, room);
        let flags = Options(ONLY_TEXT | if zeroes { ZERO_ON_FAILURE } else { 0 });
        let done = reg_get_value::<Wide, _>(&mut machine, (key, NULL, NAME, flags, OUT, READ, SIZE)).unwrap().value;
        let expected = if expands { text.repeat(2) } else { text };
        let size = machine.spell(Encoding::Wide, DATA, &expected);
        let read = machine.heap.guest().read_vec(READ, host_len(room.max(size))).unwrap();
        if done == 0 {
            prop_assert!(size <= room);
            let written = machine.heap.guest().read_vec(DATA, host_len(size)).unwrap();
            prop_assert_eq!(&read[..written.len()], &written[..]);
            prop_assert_eq!(machine.word(OUT), REG_SZ);
        } else {
            prop_assert_eq!(done, WinError::MORE_DATA.number());
            prop_assert!(size > room);
            let zeroed = read.iter().take(host_len(room)).all(|byte| *byte == 0);
            prop_assert!(zeroed || !zeroes);
        }
    }
}
