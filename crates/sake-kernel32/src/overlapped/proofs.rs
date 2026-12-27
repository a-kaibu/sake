//! 知らせを消す旗の Kani ハーネス。

use sake::win::kernel32::overlapped::Quiet;
use crate::overlapped::quieter;

/// 旗は足すだけで消えず、知らないビットと、FILE_FLAG_OVERLAPPED でないファイルの 0 でない旗は拒む。
#[kani::proof]
#[kani::unwind(1)]
fn overlapped_notification_modes() {
    let flags: u32 = kani::any();
    let before = if kani::any() { Some(Quiet { port: kani::any(), handle: kani::any() }) } else { None };
    let after = quieter(before, flags);
    assert_eq!(after.is_some(), flags <= 3 && (before.is_some() || flags == 0));
    if let Some(after) = after {
        let before = before.unwrap_or_default();
        assert_eq!(after, Quiet { port: before.port || flags & 1 != 0, handle: before.handle || flags & 2 != 0 });
    }
}
