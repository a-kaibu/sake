//! ウィンドウメッセージの引数の、16 ビットと 32 ビットの形。
//!
//! 16 ビットの wParam は 16 ビット、lParam は 32 ビットなので、ハンドルと語を一緒に運ぶメッセージは詰め方が違う。ここは
//! プログラムが登録したクラスのウィンドウに届くメッセージを扱う。0x400 からの番号はそのウィンドウの持ち主が意味を決める。
//!
//! Windows 3.1 より後に増えたメッセージに 16 ビットの構造体は無い。プログラムは知らない番号を既定の手続きへそのまま渡すので、lParam の
//! 番地は 32 ビットのまま往復させる。

use crate::layout::{self, Field, halves};
use crate::names::Names;

mod selected;

pub use selected::{Popups, Submenu, submenu_of};

/// 32 ビットの形の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Wide {
    /// メッセージの番号。
    pub message: u32,
    /// wParam。
    pub word: u32,
    /// lParam。
    pub long: u32,
}

/// 引数の形を決める、32 ビットの形のメッセージの番号と wParam。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Head {
    /// メッセージの番号。
    pub message: u32,
    /// wParam。
    pub word: u32,
}

impl Wide {
    /// 形を決める番号と wParam。
    ///
    /// # 契約
    /// - 後: 番号と wParam @test(arguments_move_as_the_headers_say)
    #[must_use]
    pub const fn head(self) -> Head {
        Head { message: self.message, word: self.word }
    }
}

/// 16 ビットの形の引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Thin {
    /// メッセージの番号。
    pub message: u16,
    /// wParam。
    pub word: u16,
    /// lParam。
    pub long: u32,
}

/// 変換できない訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// もう一方の幅での形が、この表に無い。
    Unlisted,
    /// 16 ビットの番号が尽きた。
    Numbers,
    /// サブメニューの項目の位置とハンドルの対応が分からない。
    Submenu,
}

/// 引数の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    /// 数だけ。
    Plain,
    /// 数だけで、wParam は負にもなる番号。
    Signed,
    /// wParam がハンドル。
    WordHandle,
    /// lParam がハンドル。
    LongHandle,
    /// 32 ビットは wParam の上位に語、lParam にハンドル。16 ビットは lParam の下位にハンドル、上位に語。
    HandleLow,
    /// 32 ビットは wParam の上位に語、lParam にハンドル。16 ビットは lParam の下位に語、上位にハンドル。
    HandleHigh,
    /// `WM_MENUSELECT`。[`Shape::HandleHigh`] と同じ詰め方で、サブメニューを選んだときの wParam は 32 ビットでは位置、16 ビットではハンドル。
    MenuSelect,
    /// `WM_CTLCOLOR` の種類。32 ビットは種類ごとに番号が分かれ、wParam が DC、lParam がウィンドウ。
    Color(u16),
    /// lParam の先が構造体。
    Struct(&'static [Field]),
    /// lParam の先が `NCCALCSIZE_PARAMS`。三つの長方形の後に `WINDOWPOS` への番地がある。
    Sizes,
    /// lParam の先が `CREATESTRUCT`。
    Create,
    /// lParam の先が 0 で終わる文字列。
    Text,
    /// lParam の先に wParam バイトまで書く。
    Fill,
    /// BM_GETCHECK から BM_SETSTYLE。16 ビットの番号は `WM_USER` から。
    Button,
}

/// 16 ビットの `WM_CTLCOLOR`。
const COLOR: u16 = 0x0019;
/// 32 ビットの `WM_CTLCOLORMSGBOX` (`WM_CTLCOLOR` の種類 0)。
const COLOR_FIRST: u32 = 0x0132;
/// `WM_CTLCOLOR` の種類の数。
const COLORS: u32 = 7;

/// 32 ビットの `BM_GETCHECK`。
const BUTTON_FIRST: u32 = 0x00F0;
/// 16 ビットの `WM_USER` (16 ビットの `BM_GETCHECK`)。
const BUTTON_FIRST_NARROW: u16 = 0x0400;

/// 32 ビットの形のメッセージの引数の種類。
///
/// # 契約
/// - 拒む: 表に無ければ `None`
/// - 後: 二つの幅の SDK が定める引数の種類 @test(arguments_move_as_the_headers_say)
#[must_use]
pub const fn shape(Head { message, word }: Head) -> Option<Shape> {
    Some(match message {
        // WM_NCCREATE と WM_CREATE
        0x0081 | 0x0001 => Shape::Create,
        // WM_ACTIVATE、WM_VKEYTOITEM、WM_CHARTOITEM、WM_COMMAND
        0x0006 | 0x002E | 0x002F | 0x0111 => Shape::HandleLow,
        // WM_PARENTNOTIFY は、子ができたか消えた知らせ (WM_CREATE と WM_DESTROY) だけがハンドルを持つ。
        0x0210 if matches!(halves(word).0, 1 | 2) => Shape::HandleLow,
        // WM_HSCROLL、WM_VSCROLL、WM_MENUCHAR
        0x0114 | 0x0115 | 0x0120 => Shape::HandleHigh,
        // WM_MENUSELECT
        0x011F => Shape::MenuSelect,
        // WM_SETFOCUS、WM_KILLFOCUS、WM_ERASEBKGND、WM_SETCURSOR、WM_MOUSEACTIVATE、WM_ICONERASEBKGND、WM_SETFONT、WM_NCPAINT、
        // WM_INITDIALOG、WM_INITMENU、WM_INITMENUPOPUP、WM_DROPFILES、WM_PALETTEISCHANGING、WM_PALETTECHANGED
        0x0007 | 0x0008 | 0x0014 | 0x0020 | 0x0021 | 0x0027 | 0x0030 | 0x0085 | 0x0110 | 0x0116 | 0x0117
        // WM_CONTEXTMENU、WM_UNINITMENUPOPUP
        | 0x007B | 0x0125
        | 0x0233 | 0x0310 | 0x0311 => Shape::WordHandle,
        // WM_ACTIVATEAPP (相手のタスク)、WM_ENTERIDLE、WM_SETICON、WM_CAPTURECHANGED
        0x001C | 0x0121 | 0x0080 | 0x0215 => Shape::LongHandle,
        // WM_SETTEXT、WM_WININICHANGE、WM_DEVMODECHANGE
        0x000C | 0x001A | 0x001B => Shape::Text,
        // WM_GETTEXT
        0x000D => Shape::Fill,
        // WM_GETMINMAXINFO
        0x0024 => Shape::Struct(layout::MINMAX),
        // WM_DRAWITEM、WM_MEASUREITEM、WM_DELETEITEM
        0x002B => Shape::Struct(layout::DRAW_ITEM),
        0x002C => Shape::Struct(layout::MEASURE_ITEM),
        0x002D => Shape::Struct(layout::DELETE_ITEM),
        // WM_WINDOWPOSCHANGING と WM_WINDOWPOSCHANGED
        0x0046 | 0x0047 => Shape::Struct(layout::POSITION),
        // WM_NCCALCSIZE
        0x0083 if word == 0 => Shape::Struct(layout::RECT),
        // WM_SIZING、WM_MOVING
        0x0214 | 0x0216 => Shape::Struct(layout::RECT),
        // WM_STYLECHANGING と WM_STYLECHANGED (GWL_STYLE は -16)
        0x007C | 0x007D => Shape::Signed,
        0x0083 => Shape::Sizes,
        // BM_GETCHECK、BM_SETCHECK、BM_GETSTATE、BM_SETSTATE、BM_SETSTYLE
        0x00F0..=0x00F4 => Shape::Button,
        0x0132..=0x0138 => Shape::Color(halves(message.wrapping_sub(COLOR_FIRST)).0),
        // WM_NULL、WM_DESTROY、WM_MOVE、WM_SIZE、WM_ENABLE、WM_SETREDRAW
        0x0000 | 0x0002 | 0x0003 | 0x0005 | 0x000A | 0x000B
        // WM_GETTEXTLENGTH から WM_QUERYOPEN、WM_SYSCOLORCHANGE から WM_SHOWWINDOW
        | 0x000E..=0x0013 | 0x0015..=0x0018
        // WM_FONTCHANGE から WM_CANCELMODE、WM_CHILDACTIVATE、WM_QUEUESYNC、WM_PAINTICON
        | 0x001D..=0x001F | 0x0022 | 0x0023 | 0x0026
        // WM_GETFONT、WM_QUERYDRAGICON、WM_COMPACTING、WM_POWER
        | 0x0031 | 0x0037 | 0x0041 | 0x0048
        // WM_NCDESTROY、WM_NCHITTEST、WM_NCACTIVATE、WM_GETDLGCODE
        | 0x0082 | 0x0084 | 0x0086 | 0x0087
        // ウィンドウの枠と中のマウス、キー、WM_SYSCOMMAND、WM_TIMER、マウスの知らせの WM_PARENTNOTIFY
        | 0x00A0..=0x00A9 | 0x0200..=0x0209 | 0x0100..=0x0108 | 0x0112 | 0x0113 | 0x0210
        // WM_INPUTLANGCHANGEREQUEST、WM_INPUTLANGCHANGE、WM_HELP、WM_DISPLAYCHANGE、WM_GETICON、WM_SYNCPAINT
        | 0x0050 | 0x0051 | 0x0053 | 0x007E | 0x007F | 0x0088
        // メニューと題名の欄を描く内部のメッセージ (WM_UAH*)、WM_CHANGEUISTATE から WM_QUERYUISTATE
        | 0x0090..=0x0095 | 0x00AB..=0x00AF | 0x0127..=0x0129
        // ホイールと四つ目からのボタン (16 ビットの wParam はボタンの状態だけ)、WM_ENTERMENULOOP、WM_EXITMENULOOP
        | 0x020A..=0x020E | 0x0211 | 0x0212
        // WM_POWERBROADCAST、WM_ENTERSIZEMOVE、WM_EXITSIZEMOVE、WM_IME_SETCONTEXT から WM_IME_KEYUP
        | 0x0218 | 0x0231 | 0x0232 | 0x0281..=0x0291
        // WM_NCMOUSEHOVER から WM_MOUSELEAVE、WM_THEMECHANGED、WM_DWMCOMPOSITIONCHANGED から WM_DWMWINDOWMAXIMIZEDCHANGE
        | 0x02A0..=0x02A3 | 0x031A | 0x031E..=0x0321
        // WM_CUT から WM_UNDO、WM_USER と RegisterWindowMessage の番号
        | 0x0300..=0x0304 | 0x0400..=0xFFFF => Shape::Plain,
        _ => return None,
    })
}

/// メッセージ `message` (32 ビットの番号) の答えがハンドルか。
///
/// # 契約
/// - 後: `WM_CTLCOLOR*`・`WM_GETFONT`・`WM_QUERYDRAGICON`・`WM_GETICON`・`WM_SETICON` なら真 @test(some_answers_are_handles)
#[must_use]
pub const fn answers_handle(message: u32) -> bool {
    matches!(message, 0x0132..=0x0138 | 0x0031 | 0x0037 | 0x007F | 0x0080)
}

/// 二つの語 `lower` と `upper` を詰めた 32 ビット。
///
/// # 契約
/// - 後: 下位が `lower`、上位が `upper` @kani(narrow_arguments_survive_both_ways)
const fn pack(lower: u16, upper: u16) -> u32 {
    let ([a, b], [c, d]) = (lower.to_le_bytes(), upper.to_le_bytes());
    u32::from_le_bytes([a, b, c, d])
}

/// 32 ビットの形の引数を 16 ビットの形にする。lParam が番地なら、番地は変えずに返す (写しを置いた側が入れ替える)。
///
/// # 契約
/// - 拒む: 表に無ければ [`Refused::Unlisted`]、ハンドルの番号が尽きれば [`Refused::Numbers`]、サブメニューが分からなければ [`Refused::Submenu`]
/// - 後: 同じ意味の 16 ビットの引数 @kani(narrow_arguments_survive_both_ways) @test(arguments_move_as_the_headers_say)
/// - 失敗: 変えうる names — 前の引数のハンドルに付けた番号は残る @test(unlisted_messages_are_refused)
#[flux_rs::spec(fn(&mut N, Wide) -> Result<Thin, Refused>)]
pub fn narrow<N: Names + Popups>(names: &mut N, from: Wide) -> Result<Thin, Refused> {
    let kind = shape(from.head()).ok_or(Refused::Unlisted)?;
    let popup = submenu_of(from).map(|at| names.popup(at).ok_or(Refused::Submenu)).transpose()?;
    let mut handle = |value| names.narrow(value).ok_or(Refused::Numbers);
    let (message, (plain, extra)) = (halves(from.message).0, halves(from.word));
    Ok(match kind {
        Shape::Plain | Shape::Signed | Shape::Struct(_) | Shape::Sizes | Shape::Create | Shape::Text | Shape::Fill => Thin { message, word: plain, long: from.long },
        Shape::WordHandle => Thin { message, word: handle(from.word)?, long: from.long },
        Shape::LongHandle => Thin { message, word: plain, long: pack(handle(from.long)?, 0) },
        Shape::HandleLow => Thin { message, word: plain, long: pack(handle(from.long)?, extra) },
        Shape::HandleHigh => Thin { message, word: plain, long: pack(extra, handle(from.long)?) },
        Shape::MenuSelect => {
            let word = match popup {
                Some(popup) => handle(popup)?,
                None => plain,
            };
            Thin { message, word, long: pack(extra, handle(from.long)?) }
        }
        Shape::Color(kind) => Thin { message: COLOR, word: handle(from.word)?, long: pack(handle(from.long)?, kind) },
        Shape::Button => Thin { message: BUTTON_FIRST_NARROW.saturating_add(halves(from.message.saturating_sub(BUTTON_FIRST)).0), word: plain, long: from.long },
    })
}

/// 16 ビットの形の引数を 32 ビットの形にする。lParam が番地なら、far ポインターのまま返す。
///
/// # 契約
/// - 拒む: 表に無ければ [`Refused::Unlisted`]、サブメニューの位置が分からなければ [`Refused::Submenu`]
/// - 後: 同じ意味の 32 ビットの引数 @kani(narrow_arguments_survive_both_ways) @test(arguments_move_as_the_headers_say)
pub fn widen<N: Names + Popups>(names: &N, from: Thin) -> Result<Wide, Refused> {
    let (lower, upper) = halves(from.long);
    if from.message == COLOR {
        let kind = u32::from(upper);
        let message = COLOR_FIRST.saturating_add(kind);
        return if kind < COLORS { Ok(Wide { message, word: names.wide(from.word), long: names.wide(lower) }) } else { Err(Refused::Unlisted) };
    }
    let (message, plain) = (u32::from(from.message), u32::from(from.word));
    Ok(match shape(Head { message, word: plain }).ok_or(Refused::Unlisted)? {
        Shape::Plain | Shape::Struct(_) | Shape::Sizes | Shape::Create | Shape::Text | Shape::Fill => Wide { message, word: plain, long: from.long },
        Shape::Signed => Wide { message, word: layout::signed(from.word), long: from.long },
        Shape::WordHandle => Wide { message, word: names.wide(from.word), long: from.long },
        Shape::LongHandle => Wide { message, word: plain, long: names.wide(lower) },
        Shape::HandleLow => Wide { message, word: pack(from.word, upper), long: names.wide(lower) },
        Shape::HandleHigh => Wide { message, word: pack(from.word, lower), long: names.wide(upper) },
        Shape::MenuSelect => {
            let item = if selected::opens_popup(lower) { names.position(names.wide(from.word)).ok_or(Refused::Submenu)? } else { from.word };
            Wide { message, word: pack(item, lower), long: names.wide(upper) }
        }
        // 種類ごとの番号は 32 ビットにだけある。
        Shape::Color(_) | Shape::Button => return Err(Refused::Unlisted),
    })
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
