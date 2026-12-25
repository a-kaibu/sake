//! DrawDibDraw の大きさの決め方・画像に収める規則・旗の、任意の値についての性質。

use super::{clipped, closing, draws, next_handle, or_own};

/// -1 の大きさだけが代わりの大きさになる。任意の大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn msvfw32_own_size() {
    let (asked, own): (i32, i32) = (kani::any(), kani::any());
    let got = or_own(asked, own);
    assert!(if asked == -1 { got == own } else { got == asked });
}

/// 収めた長さは、求めた長さ以下で、画像の中に収まる最も長いもの。任意の始め・長さ・大きさ。
#[kani::proof]
#[kani::unwind(1)]
fn msvfw32_clipped() {
    let (from, len, whole): (i32, i32, i32) = (kani::any(), kani::any(), kani::any());
    let rest = i64::from(whole) - i64::from(from);
    match clipped(from, len, whole) {
        None => assert!(from < 0 || rest < i64::from(i32::MIN)),
        Some(got) => {
            assert!(from >= 0 && got <= len);
            assert_eq!(i64::from(got), i64::from(len).min(rest.max(0)));
        }
    }
}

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
