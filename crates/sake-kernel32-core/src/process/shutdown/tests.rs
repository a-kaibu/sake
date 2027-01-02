//! 置いた順番を読み返す。

use proptest::prelude::*;
use sake_winapi::args::{Flags, Number};
use sake_winapi::guest::{Guest, Va};

use super::{Ordering, Shutdown, get_shutdown_parameters, set_shutdown_parameters};
use crate::testing::Bytes;
use crate::word::{FALSE, TRUE};

proptest! {
    /// 旗が 0 か 1 なら覚え、他は変えない。NULL の出力先は失敗。
    #[test]
    fn the_order_is_read_back(level in any::<u32>(), flags in 0_u32..4, null in any::<bool>()) {
        let mut memory = Bytes::default();
        let mut order = Shutdown::default();
        let set = set_shutdown_parameters(Ordering { order: &mut order, guest: Guest::sole(&mut memory) }, (Number(level), Flags(flags)))?;
        let kept = flags <= 1;
        prop_assert_eq!(set.value, if kept { TRUE } else { FALSE });
        let out = Va::new(0x1000);
        let second = if null { Va::new(0) } else { Va::new(0x1004) };
        let got = get_shutdown_parameters(Ordering { order: &mut order, guest: Guest::sole(&mut memory) }, (out, second))?;
        prop_assert_eq!(got.value, if null { FALSE } else { TRUE });
        let expected = if kept { level } else { 0x280 };
        prop_assert_eq!(Guest::sole(&mut memory).words::<1>(out)?, [expected]);
    }
}
