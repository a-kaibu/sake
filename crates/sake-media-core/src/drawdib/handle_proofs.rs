//! DrawDibDraw の旗とハンドルの、任意の値についての性質。

use super::{closing, draws, next_handle};

/// 測った旗だけを受け、DDF_DONTDRAW と DDF_NOTKEYFRAME だけが写さない。任意の旗。
#[kani::proof]
#[kani::unwind(1)]
fn msvfw32_draw_flags() {
    let flags: u32 = kani::any();
    let quiet = flags == 0x10 || flags == 0x800;
    let drawn = flags == 0 || flags == 4 || flags == 8 || flags == 0x80;
    assert_eq!(draws(flags), if quiet { Some(false) } else if drawn { Some(true) } else { None });
}

/// 次の HDRAWDIB は 0 でなく、前のどれよりも大きい。任意の前の番号。
#[kani::proof]
#[kani::unwind(1)]
fn msvfw32_next_handle() {
    let made: u32 = kani::any();
    match next_handle(made) {
        Some(next) => assert!(next > made && (made == 0 || next - made == 0x10)),
        None => assert!(made > u32::MAX - 0x10),
    }
}

/// 閉じる答えは NULL なら FALSE、開いていれば TRUE で、知らないハンドルだけを拒む。任意のハンドルと有無。
#[kani::proof]
#[kani::unwind(1)]
fn msvfw32_closing() {
    let (handle, open): (u32, bool) = (kani::any(), kani::any());
    assert_eq!(closing(handle, open), if handle == 0 { Some(0) } else if open { Some(1) } else { None });
}
