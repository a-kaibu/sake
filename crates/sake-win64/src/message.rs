//! ウィンドウのメッセージの LPARAM が指す物の、32 ビットと 64 ビットでの形。
//!
//! x64 の手続きと user32 の間では、LPARAM の指す構造体の並びが幅で変わる。形を知らないメッセージの番地は、そのまま渡すと中身が崩れるので、
//! 渡さずに断れるように [`Lparam::Unknown`] と答える。

use crate::call::{Arg, Copy};
use crate::types::{Direction, Kind, Lost};

/// メッセージの LPARAM。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lparam {
    /// 値か、どちらの幅でも同じ形の物 (文字列) を指す番地。
    Plain,
    /// 構造体を指す番地。同じ形の構造体なら [`Kind::Same`]。
    Pointed(Kind),
    /// 形を確かめていない。
    Unknown,
}

const WM_CREATE: u32 = 0x0001;
const WM_GETMINMAXINFO: u32 = 0x0024;
/// メニューの行の、文書に無いメッセージ。lParam は順に UAHMENU (メニュー・DC・旗)、UAHDRAWMENUITEM (DRAWITEMSTRUCT・UAHMENU・UAHMENUITEM)、
/// UAHMENU、UAHMEASUREMENUITEM (MEASUREITEMSTRUCT・UAHMENU・UAHMENUITEM)。
const WM_UAHDRAWMENU: u32 = 0x0091;
const WM_UAHDRAWMENUITEM: u32 = 0x0092;
const WM_UAHINITMENU: u32 = 0x0093;
const WM_UAHMEASUREMENUITEM: u32 = 0x0094;
const WM_WINDOWPOSCHANGING: u32 = 0x0046;
const WM_WINDOWPOSCHANGED: u32 = 0x0047;
const WM_STYLECHANGING: u32 = 0x007C;
const WM_STYLECHANGED: u32 = 0x007D;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCCALCSIZE: u32 = 0x0083;

/// システムのメッセージのうち、LPARAM が値かハンドルか文字列のもの。
const PLAIN: [(u32, u32); 24] = [
    (0x0000, 0x0000),
    (0x0002, 0x0003),
    (0x0005, 0x0008),
    (0x000A, 0x0010),
    (0x0012, 0x0012),
    (0x0014, 0x0015),
    (0x0018, 0x0018),
    (0x001C, 0x001C),
    (0x0020, 0x0021),
    (0x0082, 0x0082),
    (0x0084, 0x0086),
    (0x0100, 0x0109),
    (0x0111, 0x0113),
    (0x0200, 0x020E),
    (0x0210, 0x0212),
    (0x0215, 0x0215),
    (0x0231, 0x0232),
    (0x0281, 0x0282),
    (0x02A1, 0x02A3),
    (0x0300, 0x0304),
    (0x0317, 0x0318),
    (0x031A, 0x031A),
    // WM_APP の範囲と、登録したメッセージの範囲。番号の意味はアプリが決め、user32 は中身を読まない。
    (0x8000, 0xBFFF),
    (0xC000, 0xFFFF),
];

/// メッセージの番号と WPARAM。LPARAM の形はこの二つで決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    /// 番号。
    pub message: u32,
    /// WPARAM。
    pub wparam: u32,
}

/// メッセージ `sent` の LPARAM。
///
/// # 契約
/// - 後: WM_CREATE と WM_NCCREATE は CREATESTRUCT、WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED は WINDOWPOS、WM_UAHDRAWMENU から WM_UAHMEASUREMENUITEM はメニューの行の構造体、WM_GETMINMAXINFO と WM_STYLECHANGING と WM_STYLECHANGED は同じ形の構造体、WM_NCCALCSIZE は始めの長方形 (既定の処理が読み書きするのはそこだけ)、[`PLAIN`] の範囲は [`Lparam::Plain`]、他は [`Lparam::Unknown`] @test(sake-win64::message tests::the_shapes_are_in_the_type_table)
#[must_use]
pub fn lparam(sent: Sent) -> Lparam {
    let Sent { message, wparam: _ } = sent;
    match message {
        WM_CREATE | WM_NCCREATE => Lparam::Pointed(Kind::Struct("CREATESTRUCTA")),
        WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => Lparam::Pointed(Kind::Struct("WINDOWPOS")),
        WM_UAHDRAWMENU | WM_UAHINITMENU => Lparam::Pointed(Kind::Struct("UAHMENU")),
        WM_UAHDRAWMENUITEM => Lparam::Pointed(Kind::Struct("UAHDRAWMENUITEM")),
        WM_UAHMEASUREMENUITEM => Lparam::Pointed(Kind::Struct("UAHMEASUREMENUITEM")),
        WM_GETMINMAXINFO => Lparam::Pointed(Kind::Same(40)),
        WM_STYLECHANGING | WM_STYLECHANGED => Lparam::Pointed(Kind::Same(8)),
        WM_NCCALCSIZE => Lparam::Pointed(Kind::Same(16)),
        _ if PLAIN.iter().any(|(first, last)| (*first..=*last).contains(&message)) => Lparam::Plain,
        _ => Lparam::Unknown,
    }
}

/// NCCALCSIZE_PARAMS の長方形の大きさ。どちらの幅でも同じ。
const CALC_RECTS: usize = 48;

/// x64 の NCCALCSIZE_PARAMS の後ろ (長方形と WINDOWPOS の番地の欄) までの大きさ。
const CALC_PARAMS: u64 = 56;

/// x64 の手続きのスタックに置く中身 (32 ビットの形)。
#[derive(Clone, Copy, Debug)]
pub enum Content<'a> {
    /// 一つの形の中身。
    Shaped(&'a [u8], Kind),
    /// wParam が 0 でない WM_NCCALCSIZE の NCCALCSIZE_PARAMS と、その後ろの WINDOWPOS。
    CalcSize(&'a [u8]),
}

/// スタックに置いた中身。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Laid {
    /// 置く番地。
    pub at: u64,
    /// 置くバイト列 (x64 の形)。
    pub bytes: Vec<u8>,
    /// 手続きが戻った後に読み戻す先頭の長さ。
    pub back: usize,
    /// 読み戻す先頭の形。
    pub shape: Kind,
}

/// 長さ `len` の中身を番地 `top` の下に置く番地 (16 バイトの境)。
fn below(top: u64, len: usize) -> Result<u64, Lost> {
    let len = u64::try_from(len).map_err(|_| Lost::Length)?;
    Ok(top.wrapping_sub(len) & !15)
}

/// 中身 `content` を x64 の形にして、番地 `top` の下に置く。
///
/// # 契約
/// - 拒む: 長さが形に合わないか、広げられなければ [`Lost`] @test(sake-win64::message tests::the_calc_size_block_is_widened)
/// - 後: `top` より下の 16 バイトの境に置く。一つの形は広げた値で、読み戻すのはその全部。NCCALCSIZE_PARAMS は長方形はそのまま、
///   続く欄は後ろに置く x64 の WINDOWPOS の番地で、読み戻すのは長方形だけ (続きが読むのはそこだけ) @test(sake-win64::message tests::the_calc_size_block_is_widened)
pub fn lay(content: Content<'_>, top: u64) -> Result<Laid, Lost> {
    match content {
        Content::Shaped(narrow, shape) => {
            let (narrow_len, wide_len) = shape.sizes().ok_or(Lost::Length)?;
            if narrow.len() != narrow_len {
                return Err(Lost::Length);
            }
            let mut bytes = vec![0; wide_len];
            shape.widened(narrow, &mut bytes)?;
            Ok(Laid { at: below(top, wide_len)?, bytes, back: wide_len, shape })
        }
        Content::CalcSize(narrow) => {
            let (rects, rest) = narrow.split_at_checked(CALC_RECTS).ok_or(Lost::Length)?;
            let (_, placed) = rest.split_at_checked(4).ok_or(Lost::Length)?;
            let position = lay(Content::Shaped(placed, Kind::Struct("WINDOWPOS")), top)?;
            let length = CALC_RECTS.saturating_add(8).saturating_add(position.bytes.len());
            let at = below(top, length)?;
            let follows = at.wrapping_add(CALC_PARAMS);
            Ok(Laid { at, bytes: [rects, &follows.to_le_bytes(), &position.bytes].concat(), back: CALC_RECTS, shape: Kind::Same(CALC_RECTS) })
        }
    }
}

/// メッセージを引数に受ける関数の、引数の中のメッセージの番号の位置。WPARAM と LPARAM はその後に続く。
const TAKING: [(&str, usize); 8] = [("DefSubclassProc", 1), ("DefWindowProcA", 1), ("DefWindowProcW", 1), ("PostMessageA", 1), ("PostMessageW", 1), ("SendDlgItemMessageW", 2), ("SendMessageA", 1), ("SendMessageW", 1)];

/// x64 のコードが渡すメッセージの形を確かめられない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unshaped {
    /// メッセージの番号。
    pub message: u32,
}

/// WM_THEMECHANGED。user32 が送る WPARAM は -1 (x64 では符号を広げる)、LPARAM は 0x80000001 (0 で広げる)。
const WM_THEMECHANGED: u32 = 0x031A;

/// x64 のコードが関数 `name` へ渡すメッセージの引数の値 `values` を、32 ビットの関数へ渡せる形にする。
///
/// # 契約
/// - 拒む: WM_THEMECHANGED の引数が、戻すと user32 の形に化ける値 (0 で広げた -1、符号を広げた 0x80000001) なら [`Unshaped`] @test(sake-win64::message tests::the_theme_words_keep_their_widening)
/// - 後: WM_THEMECHANGED の user32 の形の WPARAM と LPARAM は、32 ビットの関数が同じ下の語を受ける値。他は変えない @test(sake-win64::message tests::the_theme_words_keep_their_widening)
pub fn narrow_words(name: &str, values: &mut [u64]) -> Result<(), Unshaped> {
    let Some((_, at)) = TAKING.iter().find(|(known, _)| *known == name) else { return Ok(()) };
    if values.get(*at) != Some(&u64::from(WM_THEMECHANGED)) {
        return Ok(());
    }
    let refused = Unshaped { message: WM_THEMECHANGED };
    match values.get_mut(at.saturating_add(1)) {
        Some(wparam) if *wparam == u64::MAX => *wparam = u64::from(u32::MAX),
        Some(wparam) if *wparam == u64::from(u32::MAX) => return Err(refused),
        Some(_) | None => {}
    }
    match values.get_mut(at.saturating_add(2)) {
        Some(lparam) if *lparam == 0x8000_0001 => *lparam = 0xFFFF_FFFF_8000_0001,
        Some(lparam) if *lparam == 0xFFFF_FFFF_8000_0001 => return Err(refused),
        Some(_) | None => {}
    }
    Ok(())
}

/// 関数の答えによらず書き戻す写しか。WM_UAHMEASUREMENUITEM は、既定の処理が中身に大きさを書いて 0 を返す。
///
/// # 契約
/// - 後: UAHMEASUREMENUITEM の写しなら真 @test(sake::guests x64user::the_default_host_matches_windows)
#[must_use]
pub fn always_written(copy: Copy) -> bool {
    copy.kind == Kind::Struct("UAHMEASUREMENUITEM")
}

/// 関数 `name` の引数 `args` (64 ビットの値は `values`) のメッセージの LPARAM が、幅で形の変わる構造体を指すなら、32 ビットの形の写しを渡す。
///
/// # 契約
/// - 拒む: 形を確かめていないメッセージの 0 でない LPARAM なら [`Unshaped`] @test(sake-win64::message tests::a_structure_is_copied_for_the_narrow_function)
/// - 後: メッセージを受けない関数と、LPARAM が 0 か値か同じ形の構造体なら変えない。形の変わる構造体なら読むだけの写し @test(sake-win64::message tests::a_structure_is_copied_for_the_narrow_function)
pub fn lower(name: &str, values: &[u64], args: &mut [Arg]) -> Result<(), Unshaped> {
    let Some((_, at)) = TAKING.iter().find(|(known, _)| *known == name) else { return Ok(()) };
    let after = |steps: usize| at.saturating_add(steps);
    let word = |index: usize| match args.get(index) {
        Some(Arg::Word(word)) => Some(*word),
        Some(Arg::Long(_) | Arg::Inline { .. } | Arg::Copy(_)) | None => None,
    };
    let (Some(message), Some(wparam)) = (word(*at), word(after(1))) else { return Ok(()) };
    if values.get(after(2)) == Some(&0) {
        return Ok(());
    }
    let Some(passed) = args.get_mut(after(2)) else { return Ok(()) };
    match lparam(Sent { message, wparam }) {
        Lparam::Plain => Ok(()),
        Lparam::Pointed(kind) if kind.sizes().is_some_and(|(narrow, wide)| narrow == wide) => Ok(()),
        Lparam::Pointed(kind) => {
            let Arg::Word(at) = *passed else { return Err(Unshaped { message }) };
            // 既定の処理が中身を書くのは WM_UAHMEASUREMENUITEM だけ。
            let direction = if message == WM_UAHMEASUREMENUITEM { Direction::Both } else { Direction::Read };
            *passed = Arg::Copy(Copy { at, kind, count: 1, direction });
            Ok(())
        }
        Lparam::Unknown => Err(Unshaped { message }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    proptest::proptest! {
        /// 断らなければ、32 ビットへ渡す語の下の 32 ビットは渡された値の下の 32 ビットで、長さは変わらない。
        #[test]
        fn narrowing_keeps_the_low_words(message in proptest::sample::select(vec![0x031A_u64, 0x0400]), wparam: u64, lparam: u64) {
            let mut values = [1, message, wparam, lparam];
            if narrow_words("DefWindowProcW", &mut values).is_ok() {
                proptest::prop_assert_eq!(values[2] & 0xFFFF_FFFF, wparam & 0xFFFF_FFFF);
                proptest::prop_assert_eq!(values[3] & 0xFFFF_FFFF, lparam & 0xFFFF_FFFF);
            }
        }
    }

    /// WM_THEMECHANGED の user32 の形だけを 32 ビットの語にし、戻すと化ける値は断る。
    #[test]
    fn the_theme_words_keep_their_widening() {
        let call = |message: u64, wparam: u64, lparam: u64| {
            let mut values = [1, message, wparam, lparam];
            narrow_words("DefWindowProcW", &mut values).map(|()| (values[2], values[3]))
        };
        assert_eq!(call(0x031A, u64::MAX, 0x8000_0001), Ok((0xFFFF_FFFF, 0xFFFF_FFFF_8000_0001)));
        assert_eq!(call(0x031A, 7, 9), Ok((7, 9)));
        assert_eq!(call(0x0400, u64::MAX, 0x8000_0001), Ok((u64::MAX, 0x8000_0001)));
        assert!(call(0x031A, 0xFFFF_FFFF, 0).is_err());
        assert!(call(0x031A, 0, 0xFFFF_FFFF_8000_0001).is_err());
    }

    /// WM_NCCREATE の CREATESTRUCT は写しを渡し、値の LPARAM はそのまま、知らないメッセージは断る。
    #[test]
    fn a_structure_is_copied_for_the_narrow_function() {
        let call = |message: u32, lparam: u64| {
            let mut args = [Arg::Word(1), Arg::Word(message), Arg::Word(0), Arg::Word(0x1000)];
            lower("DefWindowProcA", &[1, u64::from(message), 0, lparam], &mut args).map(|()| args[3])
        };
        assert_eq!(call(WM_NCCREATE, 0x1000), Ok(Arg::Copy(Copy { at: 0x1000, kind: Kind::Struct("CREATESTRUCTA"), count: 1, direction: Direction::Read })));
        assert_eq!(call(0x000C, 0x1000), Ok(Arg::Word(0x1000)));
        assert_eq!(call(0x004E, 0x1000), Err(Unshaped { message: 0x004E }));
        assert_eq!(call(0x004E, 0), Ok(Arg::Word(0x1000)));
    }

    proptest::proptest! {
        /// 答えによらず書き戻すのは UAHMEASUREMENUITEM の写しだけ。
        #[test]
        fn only_the_measured_item_is_always_written(at in proptest::num::u32::ANY, message in proptest::sample::select(vec![0x0091_u32, 0x0092, 0x0093, 0x0094])) {
            let Lparam::Pointed(kind) = lparam(Sent { message, wparam: 0 }) else { panic!("{message:#x}") };
            let copy = Copy { at, kind, count: 1, direction: Direction::Read };
            proptest::prop_assert_eq!(always_written(copy), message == 0x0094);
        }

        /// 長方形はそのまま、番地の欄は後ろの WINDOWPOS を指し、置くのは境の下。
        #[test]
        fn the_calc_size_block_is_widened(narrow in proptest::collection::vec(proptest::num::u8::ANY, 80), top in 0x1000..0x1_0000_0000_u64) {
            let laid = lay(Content::CalcSize(&narrow), top).unwrap();
            proptest::prop_assert_eq!(laid.bytes.len(), 96);
            proptest::prop_assert_eq!(laid.at % 16, 0);
            proptest::prop_assert!(laid.at.saturating_add(96) <= top && top < laid.at.saturating_add(112));
            proptest::prop_assert_eq!(&laid.bytes[..48], &narrow[..48]);
            proptest::prop_assert_eq!(&laid.bytes[48..56], &laid.at.saturating_add(56).to_le_bytes()[..]);
            proptest::prop_assert_eq!(laid.back, 48);
            proptest::prop_assert_eq!(laid.shape, Kind::Same(48));
            proptest::prop_assert_eq!(lay(Content::CalcSize(&narrow[..79]), top), Err(Lost::Length));
        }
    }

    /// 形を答えるメッセージの構造体は型の表にあり、範囲の表は順に並んで重ならない。
    #[test]
    fn the_shapes_are_in_the_type_table() {
        for message in 0..=0x1_0000 {
            for wparam in [0, 1] {
                if let Lparam::Pointed(kind) = lparam(Sent { message, wparam }) {
                    let (narrow, wide) = kind.sizes().unwrap_or_else(|| panic!("{message:#x}"));
                    assert!(narrow != 0 && narrow <= wide, "{message:#x}");
                }
            }
        }
        assert!(PLAIN.windows(2).all(|pair| matches!(pair, [(first, last), (next, _)] if first <= last && last < next)));
        assert_eq!(lparam(Sent { message: 0x004E, wparam: 0 }), Lparam::Unknown);
    }
}
