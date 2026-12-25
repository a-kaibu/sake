//! 装置の知らせの登録の答えとハンドルの性質。Windows 実機との照合は guest/rawinput.c・guest/frompt.c の縦断試験。

use super::{handle_of, refusal};

/// 全ての旗と種類で: 受けるのは、下の 2 ビットが 0 の旗と種類 5・7 だけ。ハンドルは 0 でなく、番号が違えば違う。
#[kani::proof]
#[kani::unwind(1)]
fn device_notice_answers() {
    let flags: u32 = kani::any();
    let kind: u32 = kani::any();
    if refusal(flags, kind) == Ok(None) {
        assert!(flags & 3 == 0 && flags < 32 && (kind == 5 || kind == 7));
    }
    let (one, two): (u32, u32) = (kani::any(), kani::any());
    kani::assume(one != two);
    if let (Some(a), Some(b)) = (handle_of(one), handle_of(two)) {
        assert!(a != 0 && a != b);
    }
    kani::cover!(refusal(flags, kind) == Ok(None), "受ける");
}
