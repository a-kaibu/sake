//! 記録ごとの終了コード。

use proptest::prelude::*;
use sake_mem::guest::Va;
use sake_winapi::args::Flags;
use sake_winapi::guest::Guest;
use sake_winapi::step::Step;

use super::{FAIL_FAST, RaiseFailFast};
use crate::testing::Bytes;
use crate::thread::leaving::{Departure, Leave as _};

proptest! {
    /// 記録があればその例外コード、無ければ STATUS_FAIL_FAST_EXCEPTION で終える。
    #[test]
    fn the_record_chooses_the_exit_code(code in any::<u32>(), given in any::<bool>()) {
        let mut memory = Bytes::default();
        let mut guest = Guest::sole(&mut memory);
        let record = Va::new(0x1000);
        guest.write(record, &code.to_le_bytes())?;
        let turn = RaiseFailFast::leave(guest, (if given { record } else { Va::new(0) }, Va::new(0), Flags(0)))?;
        let expected = if given { code } else { FAIL_FAST };
        prop_assert!(matches!(turn, Step::Ask(Departure::KillProcess(ended), ()) if ended == expected));
    }
}
