//! イベントと mutex の名前の名前空間の扱い (`place`) の長さ 0..9 の全ての UTF-16 の単位の列についての性質。
//! 名前の表、ハンドル、ゲストの名前の読み込みと Windows 実機との照合は guest/trialmisc.c・guest/namedmutex.c の
//! 縦断試験。

use crate::objects::BACKSLASH;
use crate::objects::GLOBAL;
use crate::objects::LOCAL;
use crate::objects::Place;
use crate::objects::below;
use crate::objects::place;
use sake::win::error::WinError;

/// `follow` の繰り返しを一度だけ回す形。二度目に続かないことをここで確かめるので、`follow` と同じ答えになる
/// (二つの印は 12 単位以上なので、9 単位までの名前には一つしか無い)。
fn follow_once(text: &[u16]) -> (bool, &[u16]) {
    let Some(rest) = below(text) else { return (false, text) };
    assert!(below(rest).is_none());
    (text.first_chunk() == Some(&GLOBAL), rest)
}

/// 9 単位までの任意の名前 (単位の列と長さ)。
fn any_name() -> ([u16; 9], usize) {
    let length: usize = kani::any();
    kani::assume(length <= 9);
    (kani::any(), length)
}

/// 範囲: dropped_prefix の長さ 0..9 の全ての UTF-16 の単位の列。Local\\ を外し Global\\ を残す鍵と他のバックスラッシュの拒否。
#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(crate::objects::follow, follow_once)]
fn object_name_namespaces() {
    let (bytes, length) = any_name();
    let text = &bytes[..length];
    let local = text.first_chunk() == Some(&LOCAL);
    let global = text.first_chunk() == Some(&GLOBAL);
    let marked = if local { LOCAL.len() } else if global { GLOBAL.len() } else { 0 };
    // 比較側は固定長のビット列にし、可変長スライスの走査は検査対象に任せる。
    let [a, b, c, d, e, f, g, h, i] = bytes.map(|unit| u16::from(unit == BACKSLASH));
    let slashes = a | (b << 1) | (c << 2) | (d << 3) | (e << 4) | (f << 5) | (g << 6) | (h << 7) | (i << 8);
    let live_slashes = slashes & ((1u16 << length) - 1);
    let rest_has_backslash = live_slashes >> marked != 0;
    if let Ok(found) = place(text) {
        assert!(!rest_has_backslash && (length > marked || marked == 0));
        // 印だけを外し、Global\ のある名前だけが全体の名前空間を指す。
        assert_eq!(found, Place { global, dropped: marked });
    }
}

/// 拒む名前の最後のエラー: バックスラッシュで始まる名前、印の後が空かバックスラッシュの名前、他のバックスラッシュのある名前の順に決まり、どれでもない名前は拒まない。
#[kani::proof]
#[kani::unwind(16)]
#[kani::stub(crate::objects::follow, follow_once)]
fn object_name_directories() {
    let (bytes, length) = any_name();
    let text = &bytes[..length];
    let marked = if text.first_chunk() == Some(&LOCAL) { LOCAL.len() } else if text.first_chunk() == Some(&GLOBAL) { GLOBAL.len() } else { 0 };
    let at: usize = kani::any();
    kani::assume(at < 9);
    let slash_after_mark = at >= marked && at < length && bytes[at] == BACKSLASH;
    match place(text) {
        Err(WinError::BAD_PATHNAME) => assert!(length > 0 && bytes[0] == BACKSLASH),
        Err(WinError::INVALID_NAME) => assert!(marked != 0 && (length == marked || bytes[marked] == BACKSLASH)),
        Err(error) => assert!(error == WinError::PATH_NOT_FOUND && length > marked && bytes[0] != BACKSLASH && (marked == 0 || bytes[marked] != BACKSLASH)),
        Ok(_) => assert!(!slash_after_mark && (marked == 0 || length > marked)),
    }
}

/// 印 `outer` と `inner` を重ねた、その後の `length` (0..=2) 単位の全ての名前の指す所。`global` はどちらかが `Global\` か。
fn nest<const OUTER: usize, const INNER: usize>(outer: [u16; OUTER], inner: [u16; INNER], length: usize, global: bool) {
    let marks = OUTER + INNER;
    let tail: [u16; 2] = kani::any();
    let mut text = [0u16; 16];
    for (at, unit) in outer.into_iter().enumerate() {
        text[at] = unit;
    }
    for (at, unit) in inner.into_iter().enumerate() {
        text[OUTER + at] = unit;
    }
    text[marks] = tail[0];
    text[marks + 1] = tail[1];
    let found = place(&text[..marks + length]);
    if length == 0 || tail[0] == BACKSLASH {
        assert_eq!(found, Err(WinError::INVALID_NAME));
    } else if length == 2 && tail[1] == BACKSLASH {
        assert_eq!(found, Err(WinError::PATH_NOT_FOUND));
    } else {
        assert_eq!(found, Ok(Place { global, dropped: marks }));
    }
}

/// 二つの印の全ての組: 印を全て外し、どちらかが `Global\` なら全体の名前空間を指す。
#[kani::proof]
#[kani::unwind(16)]
fn object_name_marks_nest() {
    // 長さを決めておくと、印を辿る繰り返しの数も決まる。
    for length in 0..=2 {
        nest(LOCAL, LOCAL, length, false);
        nest(LOCAL, GLOBAL, length, true);
        nest(GLOBAL, LOCAL, length, true);
        nest(GLOBAL, GLOBAL, length, true);
    }
}
