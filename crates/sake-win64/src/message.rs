//! ウィンドウのメッセージの LPARAM が指す物の、32 ビットと 64 ビットでの形。
//!
//! x64 の手続きと user32 の間では、LPARAM の指す構造体の並びが幅で変わる。形を知らないメッセージの番地は、そのまま渡すと中身が崩れるので、
//! 渡さずに断れるように [`Lparam::Unknown`] と答える。

use crate::types::{Kind, Lost, narrow_word};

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

/// SysTabControl32 の構造体を渡すメッセージ。
const TCM_GETITEMA: u32 = 0x1305;
const TCM_SETITEMA: u32 = 0x1306;
const TCM_INSERTITEMA: u32 = 0x1307;
const TCM_GETITEMRECT: u32 = 0x130A;
const TCM_ADJUSTRECT: u32 = 0x1328;
const TCM_GETITEMW: u32 = 0x133C;
const TCM_SETITEMW: u32 = 0x133D;
const TCM_INSERTITEMW: u32 = 0x133E;

/// システムのメッセージのうち、LPARAM が値かハンドルか文字列のもの (SysTabControl32 の値のメッセージも含む)。
const PLAIN: [(u32, u32); 33] = [
    (0x0000, 0x0000),
    (0x0002, 0x0003),
    (0x0005, 0x0008),
    (0x000A, 0x0010),
    (0x0012, 0x0012),
    (0x0014, 0x0015),
    (0x0018, 0x0018),
    (0x001C, 0x001C),
    (0x0020, 0x0021),
    // WM_SETFONT から WM_GETHOTKEY。LPARAM は描き直すかの値か使わない。
    (0x0030, 0x0033),
    // WM_GETICON と WM_SETICON。LPARAM は DPI かアイコンのハンドル。
    (0x007F, 0x0080),
    (0x0082, 0x0082),
    (0x0084, 0x0086),
    (0x0100, 0x0109),
    (0x0111, 0x0113),
    (0x0200, 0x020E),
    (0x0210, 0x0212),
    (0x0215, 0x0215),
    // WM_POWERBROADCAST。PBT_POWERSETTINGCHANGE の LPARAM の POWERBROADCAST_SETTING は番地を持たず、他の通知は値。
    (0x0218, 0x0218),
    (0x0231, 0x0232),
    (0x0281, 0x0282),
    (0x02A1, 0x02A3),
    (0x0300, 0x0304),
    (0x0317, 0x0318),
    (0x031A, 0x031A),
    // TTM_SETMAXTIPWIDTH (値)。TTM_GETTOOLCOUNT と同じ番号の SB_GETTEXTW は番地を取るので、並べない。
    (0x0418, 0x0418),
    (0x1303, 0x1304),
    (0x130B, 0x130C),
    (0x1329, 0x1329),
    (0x132B, 0x132E),
    // TCM_SETMINTABWIDTH・TCM_DESELECTALL・TCM_HIGHLIGHTITEM・TCM_SETEXTENDEDSTYLE・TCM_GETEXTENDEDSTYLE (値)。
    (0x1331, 0x1335),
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
/// - 後: WM_CREATE と WM_NCCREATE は CREATESTRUCT、WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED は WINDOWPOS、WM_UAHDRAWMENU から WM_UAHMEASUREMENUITEM はメニューの行の構造体、WM_GETMINMAXINFO と WM_STYLECHANGING と WM_STYLECHANGED は同じ形の構造体、WM_NCCALCSIZE は始めの長方形 (既定の処理が読み書きするのはそこだけ)、SysTabControl32 の見出しのメッセージは TCITEM、TCM_GETITEMRECT と TCM_ADJUSTRECT は長方形、[`PLAIN`] の範囲は [`Lparam::Plain`]、他は [`Lparam::Unknown`] @test(sake-win64::message tests::the_shapes_are_in_the_type_table)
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
        WM_NCCALCSIZE | TCM_GETITEMRECT | TCM_ADJUSTRECT => Lparam::Pointed(Kind::Same(16)),
        TCM_GETITEMA | TCM_SETITEMA | TCM_INSERTITEMA => Lparam::Pointed(Kind::Struct("TCITEMA")),
        TCM_GETITEMW | TCM_SETITEMW | TCM_INSERTITEMW => Lparam::Pointed(Kind::Struct("TCITEMW")),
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

/// 語 `value` を 32 ビットの語にする。上の語は 0 か、下の語の符号の繰り返し。
///
/// # 契約
/// - 拒む: どちらでもなければ [`Lost`] @test(sake-win64::message tests::a_word_narrows_only_without_loss)
/// - 後: 下の 32 ビット @test(sake-win64::message tests::a_word_narrows_only_without_loss)
pub fn narrow(value: u64) -> Result<u32, Lost> {
    match narrow_word(Kind::Unsigned, value) {
        Err(Lost::Large(_)) => narrow_word(Kind::Signed, value),
        unsigned => unsigned,
    }
}

/// x64 のコードが渡すメッセージの形を確かめられない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unshaped {
    /// メッセージの番号。
    pub message: u32,
}

/// WM_THEMECHANGED。user32 が送る WPARAM は -1 (x64 では符号を広げる)、LPARAM は 0x80000001 (0 で広げる)。
const WM_THEMECHANGED: u32 = 0x031A;

/// メッセージの番号と二つの引数の、x64 の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Words {
    /// 番号。
    pub message: u64,
    /// WPARAM。
    pub wparam: u64,
    /// LPARAM。
    pub lparam: u64,
}

/// x64 のコードが渡すメッセージ `words` を、32 ビットの user32 が読む形にする。
///
/// # 契約
/// - 拒む: WM_THEMECHANGED の引数が、戻すと user32 の形に化ける値 (0 で広げた -1、符号を広げた 0x80000001) なら [`Unshaped`] @test(sake-win64::message tests::the_theme_words_are_read_as_user32_sends_them)
/// - 後: WM_THEMECHANGED の user32 の形の WPARAM と LPARAM は、32 ビットの関数が同じ下の語を受ける値。他は変えない @test(sake-win64::message tests::the_theme_words_are_read_as_user32_sends_them)
pub fn theme_words(words: Words) -> Result<Words, Unshaped> {
    if words.message != u64::from(WM_THEMECHANGED) {
        return Ok(words);
    }
    let refused = Unshaped { message: WM_THEMECHANGED };
    let wparam = match words.wparam {
        u64::MAX => u64::from(u32::MAX),
        value if value == u64::from(u32::MAX) => return Err(refused),
        value => value,
    };
    let lparam = match words.lparam {
        0x8000_0001 => 0xFFFF_FFFF_8000_0001,
        0xFFFF_FFFF_8000_0001 => return Err(refused),
        value => value,
    };
    Ok(Words { wparam, lparam, ..words })
}

#[cfg(test)]
mod tests;
