//! イベントと mutex の名前の名前空間の扱い (`place`) の長さ 0..9 の全ての UTF-16 の単位の列についての性質。
//! 名前の表、ハンドル、ゲストの名前の読み込みと Windows 実機との照合は guest/trialmisc.c・guest/namedmutex.c の
//! 縦断試験。

use super::{BACKSLASH, GLOBAL, LOCAL, place};
use crate::win::error::WinError;

/// 9 単位までの任意の名前 (単位の列と長さ)。
fn any_name() -> ([u16; 9], usize) {
    let length: usize = kani::any();
    kani::assume(length <= 9);
    (kani::any(), length)
}

#[kani::proof]
#[kani::unwind(16)]
fn object_name_namespaces() {
    let (bytes, length) = any_name();
    let text = &bytes[..length];
    let local = text.starts_with(LOCAL);
    let global = text.starts_with(GLOBAL);
    let marked = if local { LOCAL.len() } else if global { GLOBAL.len() } else { 0 };
    // 比較側は固定長のビット列にし、可変長スライスの走査は検査対象に任せる。
    let [a, b, c, d, e, f, g, h, i] = bytes.map(|unit| u16::from(unit == BACKSLASH));
    let slashes = a | (b << 1) | (c << 2) | (d << 3) | (e << 4) | (f << 5) | (g << 6) | (h << 7) | (i << 8);
    let live_slashes = slashes & ((1u16 << length) - 1);
    let rest_has_backslash = live_slashes >> marked != 0;
    if let Ok(dropped) = place(text) {
        assert!(!rest_has_backslash && (length > marked || marked == 0));
        // Local\ だけ外し、Global\ と印の無い名前はそのまま鍵にする。
        assert_eq!(dropped, if local { 6 } else { 0 });
        // 鍵がバックスラッシュを含むのは Global\ の印だけなので、印の無い名前と重ならない。
        assert_eq!(live_slashes >> dropped != 0, global);
    }
}

/// 拒む名前の最後のエラー: バックスラッシュで始まる名前、印だけの名前、他のバックスラッシュのある名前の順に決まり、どれでもない名前は拒まない。
#[kani::proof]
#[kani::unwind(16)]
fn object_name_directories() {
    let (bytes, length) = any_name();
    let text = &bytes[..length];
    let marked = if text.starts_with(LOCAL) { LOCAL.len() } else if text.starts_with(GLOBAL) { GLOBAL.len() } else { 0 };
    let at: usize = kani::any();
    kani::assume(at < 9);
    let slash_after_mark = at >= marked && at < length && bytes[at] == BACKSLASH;
    match place(text) {
        Err(WinError::BAD_PATHNAME) => assert!(length > 0 && bytes[0] == BACKSLASH),
        Err(WinError::INVALID_NAME) => assert!(marked != 0 && length == marked),
        Err(error) => assert!(error == WinError::PATH_NOT_FOUND && length > marked && bytes[0] != BACKSLASH),
        Ok(_) => assert!(!slash_after_mark && (marked == 0 || length > marked)),
    }
}
