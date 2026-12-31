//! 番地を書き戻す出力先。

use sake_winapi::guest::Guest;
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Halt, refuse_fault};

use crate::cases::Ole32Case;

/// 番地 `value` を、番地の幅で出力先 `out` へ書く。
///
/// # 契約
/// - 拒む: NULL か書けない出力先は `NullOrUnwritableOut`
/// - 後: 出力先に `value` @test(sake::guests shmalloc::the_default_host_matches_windows)
pub(crate) fn give_pointer(guest: &mut Guest<'_>, out: WordOut, value: u32) -> Result<(), Halt> {
    if out.at().get() == 0 {
        return Err(Halt::Refused(Ole32Case::NullOrUnwritableOut.into()));
    }
    refuse_fault(guest.write(out.at(), &out.encoded(value)), Ole32Case::NullOrUnwritableOut)
}
