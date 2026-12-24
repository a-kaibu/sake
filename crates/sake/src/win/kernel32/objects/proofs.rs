//! イベントと mutex の名前の名前空間の扱い (`dropped_prefix`) の長さ 0..9 の全ての UTF-16 の単位の列についての性質。
//! 名前の表、ハンドル、ゲストの名前の読み込みと Windows 実機との照合は guest/trialmisc.c・guest/namedmutex.c の
//! 縦断試験。

use super::{BACKSLASH, GLOBAL, LOCAL, dropped_prefix, missing_directory};

/// 9 単位までの任意の名前 (単位の列と長さ)。
fn any_name() -> ([u16; 9], usize) {
    let length: usize = kani::any();
    kani::assume(length <= 9);
    (kani::any(), length)
}

/// 範囲: dropped_prefix の長さ 0..9 の全ての UTF-16 の単位の列。Local\\ を外し Global\\ を残す鍵と他のバックスラッシュの拒否。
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
    match dropped_prefix(text) {
        None => assert!(rest_has_backslash),
        Some(dropped) => {
            assert!(!rest_has_backslash);
            // Local\ だけ外し、Global\ と印の無い名前はそのまま鍵にする。
            assert_eq!(dropped, if local { 6 } else { 0 });
            // 鍵がバックスラッシュを含むのは Global\ の印だけなので、印の無い名前と重ならない。
            assert_eq!(live_slashes >> dropped != 0, global);
        }
    }
}

/// 無いディレクトリの下の名前は、バックスラッシュが端でない所に一つだけあり、前が決まった名前の長さでないものだけ。印の付いた名前と
/// 印の無い名前とは重ならない。
#[kani::proof]
#[kani::unwind(11)]
fn object_name_directories() {
    let (bytes, length) = any_name();
    let text = &bytes[..length];
    if missing_directory(text) {
        assert!(dropped_prefix(text).is_none());
        let at: usize = kani::any();
        kani::assume(at < length && text[at] == BACKSLASH);
        assert!(at != 0 && at + 1 != length && at != 5 && at != 6 && at != 7);
        let other: usize = kani::any();
        kani::assume(other < length && other != at);
        assert!(text[other] != BACKSLASH);
    }
}
