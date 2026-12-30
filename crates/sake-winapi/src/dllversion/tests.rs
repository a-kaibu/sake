//! DllGetVersion の性質: 20 と 32 の大きさだけを埋め、構造体の外へ書かない。

use proptest::prelude::{ProptestConfig, prop_assert_eq, proptest};
use sake_ordered::BTreeMap;

use super::{DllVersion, E_INVALIDARG, S_OK, dll_get_version};
use crate::guest::{Guest, Va};
use crate::step::Answer;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn only_the_two_sizes_are_filled(size in 0..40u32, major: u16, platform: u32) {
        let mut memory: BTreeMap<u32, u8> = (0x1000u32..0x1040).map(|at| (at, 0xCC)).collect();
        memory.extend((0x1000u32..).zip(size.to_le_bytes()));
        let version = DllVersion { file: [major, 0, 0, 0], platform };
        let answer = dll_get_version(&mut Guest::sole(&mut memory), Va::new(0x1000), version);
        let filled = size == 20 || size == 32;
        prop_assert_eq!(answer, Ok(Answer::new(if filled { S_OK } else { E_INVALIDARG })));
        // 埋めたら大きさの後ろ、拒んだら cbSize の後ろに触れない。
        let end = 0x1000u32.saturating_add(if filled { size } else { 4 });
        prop_assert_eq!(memory.range(end..).filter(|&(_, &byte)| byte != 0xCC).count(), 0);
    }
}
