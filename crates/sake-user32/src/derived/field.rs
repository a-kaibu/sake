//! EDIT の手続きを受け継いだ一行の入力欄 (体験版 c02c のフォルダを選ぶページの TEdit)。
//!
//! 日本語版 Windows 実機 (808、guest/wizedit.ja-golden、Common-Controls 6 の manifest のあるプロセス):
//! - WM_NCCREATE は最後のエラーを 0 にする。WM_CREATE は親へ WM_COMMAND の EN_UPDATE と EN_CHANGE、WM_NOTIFYFORMAT、WM_QUERYUISTATE を送って 1。
//! - 作ったばかりの欄はシステムの書体で余白が無く、WM_SETFONT は左右の余白を 1 にする。アプリの最初の欄の最初の WM_SETFONT だけが最後の
//!   エラーを 0 にし、後は変えない。
//! - 書式の長方形は、クライアントの左右の 1 の内側から余白を除いた幅で、高さは文字の升。升の上下に 1 が空くときだけ上端が 1 になる。
//! - 選びの位置はバイトでなく文字で数える。EM_POSFROMCHAR は送った分だけ左の位置 (16 ビットの符号つき) を、文字の終わりなら -1 を答える。

pub(super) mod memo;

use crate::seq::Words;
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::args::{Lparam, MessageNumber, Wparam};
use sake::win::api::{TRUE, unsupported};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use crate::User;
use sake::win::{Reply, state};
use super::super::api::{WM_CREATE, WM_MOVE, WM_NCCALCSIZE, WM_SIZE};
use super::super::control::edit::{EM_GETLIMITTEXT, EM_GETSEL, EN_CHANGE, EN_UPDATE};
use super::super::control::{WM_GETDLGCODE, WM_GETFONT, WM_SETFONT};
use super::super::defproc::{NF_QUERY, WM_NCPAINT, WM_NOTIFYFORMAT, def_window_proc_a};
use super::super::input::{WM_KEYUP, WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::retrieve::WM_PAINT;
use super::super::seq::{self, Check, Done, Param, Send, Step, WM_IME_SETCONTEXT, WM_KILLFOCUS, WM_SETFOCUS};
use super::super::wintext::{WM_GETTEXT, WM_GETTEXTLENGTH};
use super::super::{Family, Hwnd, Role, family, needs};
use super::super::defproc::NFR_ANSI;
use super::rich::{EM_GETMODIFY, EM_LIMITTEXT, EM_SETMODIFY};
use super::{Creation, Derived, EDIT_PROC as API, WM_QUERYUISTATE};

/// 測った作成の様式 (WS_CHILD | WS_CLIPSIBLINGS | WS_TABSTOP | ES_AUTOHSCROLL | ES_AUTOVSCROLL)。
const FIELD_STYLE: u32 = 0x4401_00C0;
/// WS_EX_CLIENTEDGE。
const CLIENT_EDGE: u32 = 0x0200;
/// 測った複数行の欄の様式 (WS_CHILD | WS_CLIPSIBLINGS | WS_VSCROLL | WS_HSCROLL | WS_TABSTOP | ES_READONLY | ES_AUTOHSCROLL | ES_AUTOVSCROLL |
/// ES_MULTILINE)。
const MEMO_STYLE: u32 = 0x4431_08C4;
/// EM_SETSEL。
const EM_SETSEL: u32 = 0x00B1;
/// EM_GETRECT。
const EM_GETRECT: u32 = 0x00B2;
/// EM_GETPASSWORDCHAR。フォーカスを得る欄へ、WM_IME_SETCONTEXT の後で送られる ([`super::super::seq`])。
pub(crate) const EM_GETPASSWORDCHAR: u32 = 0x00D2;
/// EM_SETMARGINS。
const EM_SETMARGINS: u32 = 0x00D3;
/// EM_GETMARGINS。
const EM_GETMARGINS: u32 = 0x00D4;
/// EM_POSFROMCHAR。
const EM_POSFROMCHAR: u32 = 0x00D6;
/// EC_LEFTMARGIN | EC_RIGHTMARGIN。
const BOTH_MARGINS: u32 = 3;
/// VK_RETURN。
const VK_RETURN: u32 = 0x0D;
/// DLGC_WANTARROWS | DLGC_HASSETSEL | DLGC_WANTCHARS。
const FIELD_CODE: u32 = 0x0089;
/// 作ったばかりの欄が受け取る文字の数の上限。
const FIRST_LIMIT: u32 = 30000;
/// EM_LIMITTEXT (0) の後の上限。
const NO_LIMIT: u32 = 0x7FFF_FFFE;
/// 複数行の欄の、EM_LIMITTEXT (0) の後の上限。
const NO_MEMO_LIMIT: u32 = u32::MAX;
/// WM_SETFONT の後の左右の余白。
const FONT_MARGINS: u32 = 0x0001_0001;
/// 複数行の欄の、WM_SETFONT の後の左 (3) と右 (1) の余白。
const MEMO_MARGINS: u32 = 0x0001_0003;
pub(super) use sake_user32_core::memo::CELL;

/// 入力欄の状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Field {
    /// WM_SETFONT のフォント。
    #[save(1)]
    font: u32,
    /// 文字の数の上限。
    #[save(2)]
    limit: u32,
    /// 左 (下の語) と右 (上の語) の余白。
    #[save(3)]
    margins: u32,
    /// 選んだ文字の終わり (挿入点) の位置。
    #[save(4)]
    selected: u16,
    /// 選んだ文字の始めの位置。一行の欄では 0。
    #[save(5)]
    from: u16,
    /// 複数行の欄 ([`memo`]) か。
    #[save(6)]
    many: bool,
    /// 文字を左へ送った画素の数。
    #[save(7)]
    sent: u16,
    /// EM_GETMODIFY の答え。
    #[save(8)]
    modified: bool,
    /// 手続きが WM_SETFOCUS を受けて、WM_KILLFOCUS をまだ受けていないか。
    #[save(9)]
    active: bool,
    /// 最後に描いた縁がフォーカスのある色か。
    #[save(10)]
    lit: bool,
    /// フォーカスが移ってから縁を描いていないか。
    #[save(11)]
    stale: bool,
}

impl Field {
    /// 作ったばかりの欄。
    const NEW: Field = Field { font: 0, limit: FIRST_LIMIT, margins: 0, selected: 0, from: 0, many: false, sent: 0, modified: false, active: false, lit: false, stale: false };

    /// WM_SETFONT で書体を `font` に替えた欄。
    ///
    /// # 契約
    /// - 後: 書体が `font` で、余白は一行の欄が 1 ずつ、複数行の欄が左 3・右 1。他は変わらない @kani(user_field_changes)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (覚えるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u32) -> Field)]
    const fn dress(self, font: u32) -> Field {
        Field { font, margins: if self.many { MEMO_MARGINS } else { FONT_MARGINS }, ..self }
    }

    /// 手続きがフォーカスを得た (`gained`) か失った欄。
    ///
    /// # 契約
    /// - 後: フォーカスの有り無しを替え、縁を描き直していない @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[must_use]
    #[flux_rs::spec(fn(Self, bool) -> Field)]
    pub(super) const fn focus(self, gained: bool) -> Field {
        Field { active: gained, stale: true, ..self }
    }

    /// 文字を左へ `sent` だけ送った欄。
    ///
    /// # 契約
    /// - 後: 送った量だけが替わる @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 量はどの値でも (覚えるだけ)
    #[must_use]
    #[flux_rs::spec(fn(Self, u16) -> Field)]
    pub(super) const fn send(self, sent: u16) -> Field {
        Field { sent, ..self }
    }

    /// 文字を左へ送った画素の数。
    ///
    /// # 契約
    /// - 後: 覚えた値 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 覚えた値を返すだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    pub(super) const fn sent(self) -> u16 {
        self.sent
    }

    /// 縁を今のフォーカスの色で描いた欄と、描くまでの絵の数。
    ///
    /// # 契約
    /// - 後: 縁の色がフォーカスの有り無しと同じで、描き直しは済んでいる。一行の欄の色が替わるなら 2 (前の絵と後の絵)、他は 1 @kani(user_field_changes)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> (Field, u32{pictures: 1 <= pictures && pictures <= 2}))]
    pub(super) const fn light(self) -> (Field, u32) {
        (Field { lit: self.active, stale: false, ..self }, if self.many || self.lit == self.active { 1 } else { 2 })
    }

    /// WM_SETFONT のフォント。
    ///
    /// # 契約
    /// - 後: 覚えた値 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 覚えた値を返すだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn font(self) -> u32 {
        self.font
    }

    /// 左と右の余白。
    ///
    /// # 契約
    /// - 後: 覚えた値 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 覚えた値を返すだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(super) const fn margins(self) -> u32 {
        self.margins
    }

    /// 複数行の欄か。
    ///
    /// # 契約
    /// - 後: 覚えた値 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn many(self) -> bool {
        self.many
    }

    /// 選んだ文字の終わりの位置。
    ///
    /// # 契約
    /// - 後: 覚えた値 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 覚えた値を返すだけ
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u16)]
    pub(super) const fn selected(self) -> u16 {
        self.selected
    }

    /// 選んだ文字があるか。
    ///
    /// # 契約
    /// - 後: 選びの始めと終わりの位置が違えば真 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn marks(self) -> bool {
        self.from != self.selected
    }

    /// 手続きがフォーカスを持つか。
    ///
    /// # 契約
    /// - 後: 覚えた値 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn active(self) -> bool {
        self.active
    }

    /// フォーカスが移ってから縁を描いていないか。
    ///
    /// # 契約
    /// - 後: 覚えた値 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(Self) -> bool)]
    pub(super) const fn stale(self) -> bool {
        self.stale
    }

    /// WM_PAINT の始めに最後のエラーが ERROR_ACCESS_DENIED になるか (`caret` はスレッドに挿入点があるか)。
    ///
    /// # 契約
    /// - 後: フォーカスの無い一行の欄を挿入点の無いスレッドで描くときだけ真 @kani(user_field_changes)
    ///
    /// 篩型で絞らない: 整数を受け取らず返さない
    #[must_use]
    #[flux_rs::spec(fn(Self, bool) -> bool)]
    pub(super) const fn denied(self, caret: bool) -> bool {
        !self.many && !self.active && !caret
    }
}

/// 作り方 `creation` の入力欄の始めの状態。
///
/// # 契約
/// - 拒む: 測った様式でなければ `None`
/// - 後: 作ったばかりの、一行か複数行の欄 @test(sake::wizard wizedit_matches_japanese_windows) @kani(user_field_created)
///
/// 篩型で絞らない: 様式はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Creation) -> Option<Derived>)]
pub(super) const fn created(creation: Creation) -> Option<Derived> {
    match (creation.style, creation.ex_style) {
        (FIELD_STYLE, CLIENT_EDGE) => Some(Derived::Edit(Field::NEW)),
        (MEMO_STYLE, CLIENT_EDGE) => Some(Derived::Edit(Field { many: true, ..Field::NEW })),
        _ => None,
    }
}

/// 大きさ (`width`, `height`) のクライアントの欄の、升の高さが `cell` の書体での書式の長方形 (左・上・右・下)。
///
/// # 契約
/// - 拒む: 高さか幅の残らない欄は `None`
/// - 後: 左右は 1 と余白 `margins` の内側、下端はクライアントを越えず、高さはそこまでの `cell`、上端は升の上下に 1 が空くなら 1、他は 0 @kani(user_field_format)
///
/// 篩型で絞らない: 大きさはどの値でも (桁あふれと入らないものは断る)
#[must_use]
#[flux_rs::spec(fn((i32, i32), u32, i32) -> Option<[i32; 4]>)]
pub(super) const fn format((width, height): (i32, i32), margins: u32, cell: i32) -> Option<[i32; 4]> {
    if cell <= 0 || height <= 0 || width <= 0 {
        return None;
    }
    let left = (margins & 0xFFFF).cast_signed().saturating_add(1);
    let right = width.saturating_sub(1).saturating_sub((margins >> 16).cast_signed());
    if right <= left {
        return None;
    }
    let (top, bottom) = if height.saturating_sub(cell) >= 2 { (1, cell.saturating_add(1)) } else { (0, if cell < height { cell } else { height }) };
    Some([left, top, right, bottom])
}

/// 文字の右の端が `end` で書式の長方形の右の端が `right` の、全てを選んでフォーカスを得た欄の、文字を左へ送る量と挿入点の左端。
///
/// # 契約
/// - 拒む: 負の端か、16 ビットを超えて送る文字は `None`
/// - 後: 文字が収まれば送らず、越えれば文字の右の端を長方形の右の端に合わせる。挿入点は文字の右の端で、長方形の中に留まる @kani(user_field_scroll)
///
/// 篩型で絞らない: 座標はどの値でも (桁あふれは断る)
#[must_use]
#[flux_rs::spec(fn(i32, i32) -> Option<(u16, i32)>)]
pub(super) const fn scrolled(end: i32, right: i32) -> Option<(u16, i32)> {
    if end < 0 || right <= 0 {
        return None;
    }
    let sent = if end > right { end.saturating_sub(right) } else { 0 };
    let [low, high, 0, 0] = sent.to_le_bytes() else { return None };
    let shown = end.saturating_sub(sent);
    Some((u16::from_le_bytes([low, high]), if shown < right { shown } else { right.saturating_sub(1) }))
}

/// 欄の文字と、その置き方。
pub(super) struct Line {
    /// 文字。
    pub(super) letters: Vec<u16>,
    /// 文字ごとの幅。
    widths: Vec<i32>,
    /// 書式の長方形 ([`format`])。
    pub(super) room: [i32; 4],
    /// 文字の升の高さ。
    pub(super) cell: i32,
}

impl Line {
    /// `count` 番目の文字の左端。
    ///
    /// # 契約
    /// - 拒む: 無い文字と、桁あふれは `None`
    /// - 後: 書式の長方形の左端に、前の文字の幅を足したもの。文字の数と同じ番号なら終わりの右端 @test(sake::wizard wizedit_matches_japanese_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    #[flux_rs::spec(fn(&Self, usize) -> Option<i32>)]
    pub(super) fn left_of(&self, count: usize) -> Option<i32> {
        let mut x = self.room[0];
        for width in self.widths.get(..count)? {
            x = x.checked_add(*width)?;
        }
        Some(x)
    }
}

/// 欄 `hwnd` の状態。
///
/// # 契約
/// - 拒む: 入力欄でなければ内部の不変条件の違反
/// - 後: 今の状態 @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Result<Field, End>)]
pub(super) fn held(user: &User, hwnd: Hwnd) -> Result<Field, End> {
    match user.window(hwnd.0).map(|window| &window.role) {
        Some(Role::Derived(derived)) => match derived.as_ref() {
            Derived::Edit(field) => Ok(*field),
            Derived::RichEdit(_) | Derived::ListBox(_) | Derived::Button { .. } | Derived::Static { .. } | Derived::ComboBox(_) | Derived::DropList | Derived::Progress(_) => Err(state("入力欄でないコントロール")),
        },
        Some(Role::Guest | Role::Control(_) | Role::Dialog(_) | Role::Screen) | None => Err(state("入力欄の状態が無い")),
    }
}

/// 欄 `hwnd` の文字を並べる。
///
/// # 契約
/// - 拒む: 読めない文字、幅を測っていない文字、[`format`] の拒むものなら `End`
/// - 後: 文字と、覚えた書体での幅と、書式の長方形 @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Field) -> Result<Line, End>)]
pub(super) fn line(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field) -> Result<Line, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredField);
    let window = ctx.dll().window(hwnd.0).ok_or(state("並べる入力欄が無い"))?;
    let (width, height) = window.client().size();
    let letters = window.text.units().to_vec();
    let (cell, widths) = if field.font() == 0 { needs::stock_text(ctx, &letters).ok_or_else(refuse)? } else { super::widths(ctx, API, field.font(), &letters)? };
    let size = i32::try_from(width).ok().zip(i32::try_from(height).ok()).ok_or_else(refuse)?;
    let room = format(size, field.margins(), cell).ok_or_else(refuse)?;
    Ok(Line { letters, widths, room, cell })
}

/// 欄 `hwnd` の WM_CREATE。
///
/// # 契約
/// - 拒む: 題名の無い欄 (知らせを測っていない) と、[`super::view::command`] の拒むものなら `End`
/// - 後: 親へ EN_UPDATE・EN_CHANGE・WM_NOTIFYFORMAT (NF_QUERY)・WM_QUERYUISTATE を送って 1 を返す列を始める @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
fn create(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd) -> Result<Reply, End> {
    let window = ctx.dll().window(hwnd.0).ok_or(state("作る入力欄が無い"))?;
    let Family::Child { parent, .. } = window.family else { return Err(state("子でない入力欄")) };
    let mut steps = if window.text.is_empty() { Vec::new() } else { vec![super::view::command(ctx.dll(), hwnd, EN_UPDATE)?, super::view::command(ctx.dll(), hwnd, EN_CHANGE)?] };
    steps.extend([
        Step::Send(Send { hwnd: parent, message: WM_NOTIFYFORMAT, wparam: Param::Value(hwnd.0), lparam: Param::Value(NF_QUERY), check: Check::Equals(NFR_ANSI) }),
        Step::Send(Send::values(parent, Words { message: WM_QUERYUISTATE, wparam: 0, lparam: 0 })),
    ]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 欄 `hwnd` の WM_SETFONT。
///
/// # 契約
/// - 拒む: 升の高さが [`CELL`] でない書体なら `End`
/// - 後: 書体と余白を [`Field::dress`] で替えて 1。プロセスで最初なら最後のエラーを 0 にし、他は変えない @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (選ぶだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Field, u32) -> Result<Reply, End>)]
fn dress(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, font: u32) -> Result<Reply, End> {
    if super::widths(ctx, API, font, &[])?.0 != CELL {
        return Err(unsupported(API, User32Case::UnmeasuredField));
    }
    super::adopt(ctx, hwnd, Derived::Edit(field.dress(font)))?;
    let (queries, first) = ctx.dll().local.class_queries.dress();
    ctx.dll_mut().local.class_queries = queries;
    if first { ctx.fail(WinError::SUCCESS, TRUE) } else { Ok(Reply::Return(TRUE)) }
}

/// 状態を替えるだけのメッセージの後の状態と答え。`letters` は欄の文字の数。
///
/// # 契約
/// - 拒む: 測っていない引数と、フォーカスのある間の選びの変化は `None`
/// - 後: EM_SETMARGINS は両方の余白を替えて 0、EM_LIMITTEXT (0) は上限を無くして 1、EM_SETMODIFY は印を替えて 1、EM_SETSEL (0, -1) は全てを選んで 1 @kani(user_field_settings)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Field, u16, u32, u32, u32) -> Option<(Field, u32)>)]
const fn changed(field: Field, letters: u16, message: u32, wparam: u32, lparam: u32) -> Option<(Field, u32)> {
    match (message, wparam, lparam) {
        (EM_SETMARGINS, BOTH_MARGINS, _) => Some((Field { margins: lparam, ..field }, 0)),
        (EM_LIMITTEXT, 0, 0) => Some((Field { limit: NO_LIMIT, ..field }, 1)),
        (EM_SETMODIFY, _, 0) => Some((Field { modified: wparam != 0, ..field }, 1)),
        (EM_SETSEL, 0, u32::MAX) if !field.active => Some((Field { selected: letters, ..field }, 1)),
        _ => None,
    }
}

/// 上位の 16 ビットが `value` の語。
///
/// # 契約
/// - 後: 下位の 16 ビットは 0 @kani(user_field_answers)
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[must_use]
#[flux_rs::spec(fn(u16) -> u32)]
const fn high_word(value: u16) -> u32 {
    let [low, high] = value.to_le_bytes();
    u32::from_le_bytes([0, 0, low, high])
}

/// 状態だけで決まるメッセージの答え。
///
/// # 契約
/// - 拒む: 測っていないメッセージは `None`
/// - 後: EM_GETSEL は 0 から選んだ文字の数、EM_GETLIMITTEXT・EM_GETMODIFY・EM_GETMARGINS・WM_GETFONT は覚えた値、WM_GETDLGCODE は 0x89、EM_GETPASSWORDCHAR と Enter の WM_KEYUP は 0 @kani(user_field_answers)
///
/// 篩型で絞らない: 語はどの値でも (比べるだけ)
#[must_use]
#[flux_rs::spec(fn(Field, u32, u32, u32) -> Option<u32>)]
const fn answer(field: Field, message: u32, wparam: u32, lparam: u32) -> Option<u32> {
    match (message, wparam, lparam) {
        (EM_GETSEL, 0, 0) => Some(high_word(field.selected)),
        (EM_GETLIMITTEXT, 0, 0) => Some(field.limit),
        (EM_GETMODIFY, 0, 0) => Some(if field.modified { 1 } else { 0 }),
        (EM_GETMARGINS, 0, 0) => Some(field.margins),
        (WM_GETFONT, 0, 0) => Some(field.font),
        (WM_GETDLGCODE, 0, 0) => Some(FIELD_CODE),
        (EM_GETPASSWORDCHAR, 0, 0) | (WM_KEYUP, VK_RETURN, _) => Some(0),
        _ => None,
    }
}

/// EM_GETRECT の答え `room` を番地 `at` に書く。
///
/// # 契約
/// - 拒む: 台帳の外のページなら `End`
/// - 後: 左・上・右・下を書いて 1。書けなければ access violation @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (ゲストのメモリへ書くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, u32, [i32; 4]) -> Result<Reply, End>)]
fn answer_rect(ctx: &mut Ctx<'_, '_, User>, at: u32, room: [i32; 4]) -> Result<Reply, End> {
    match ctx.write_or_raise(Va::new(at), &sake::guest::le_bytes(&room.map(i32::cast_unsigned)))? {
        Ok(()) => Ok(Reply::Return(TRUE)),
        Err(reply) => Ok(reply),
    }
}

/// 入力欄 `hwnd` (状態は `field`) のメッセージ。
///
/// # 契約
/// - 拒む: 測っていないメッセージと、見えている間の WM_SIZE なら `End`
/// - 後: 複数行の欄は [`memo::message`]。一行の欄は [`answer`] と [`changed`] の答え。WM_CREATE は [`create`]、WM_SETFONT は [`dress`]、EM_SETSEL は [`super::ink::slide`]、描画とフォーカスは [`super::ink`]。EM_GETRECT は書式の長方形を書いて 1、EM_POSFROMCHAR は文字の左端で縦は 0。隠れた欄の WM_SIZE と WM_MOVE は 0。他の測ったメッセージは DefWindowProcA と同じ @test(sake::wizard wizedit_matches_japanese_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: ゲストの手続きの引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Field, [u32; 3]) -> Result<Reply, End>)]
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, field: Field, [message, wparam, lparam]: [u32; 3]) -> Result<Reply, End> {
    if field.many {
        return memo::message(ctx, hwnd, field, [message, wparam, lparam]);
    }
    if let Some(value) = answer(field, message, wparam, lparam) {
        return Ok(Reply::Return(value));
    }
    let refused = unsupported(API, User32Case::UnmeasuredDerivedMessage);
    match message {
        WM_CREATE => create(ctx, hwnd),
        WM_SETFONT => dress(ctx, hwnd, field, wparam),
        WM_SIZE | WM_MOVE if message == WM_MOVE || !family::shown(ctx.dll(), hwnd) => Ok(Reply::Return(0)),
        EM_GETRECT => {
            let room = line(ctx, hwnd, field)?.room;
            answer_rect(ctx, lparam, room)
        }
        EM_POSFROMCHAR => {
            let line = line(ctx, hwnd, field)?;
            let at = usize::try_from(wparam).ok().filter(|at| *at <= line.letters.len());
            if at == Some(line.letters.len()) {
                return Ok(Reply::Return(u32::MAX));
            }
            let left = at.and_then(|at| line.left_of(at)).and_then(|x| i16::try_from(x.saturating_sub(i32::from(field.sent()))).ok());
            left.map(|x| Reply::Return(u32::from(x.cast_unsigned()))).ok_or(refused)
        }
        EM_SETMARGINS | EM_LIMITTEXT | EM_SETMODIFY | EM_SETSEL => {
            let text = &ctx.dll().window(hwnd.0).ok_or(state("選ぶ入力欄が無い"))?.text;
            let letters = u16::try_from(text.units().len()).map_err(|_| unsupported(API, User32Case::UnmeasuredField))?;
            let (field, answer) = changed(field, letters, message, wparam, lparam).ok_or(refused)?;
            if message == EM_SETSEL {
                return super::ink::slide(ctx, hwnd, field);
            }
            super::adopt(ctx, hwnd, Derived::Edit(field))?;
            Ok(Reply::Return(answer))
        }
        WM_NCPAINT if wparam == 1 => super::ink::frame(ctx, hwnd, field),
        WM_PAINT => super::ink::paint(ctx, hwnd, field),
        WM_SETFOCUS => super::ink::gain(ctx, hwnd, field),
        WM_KILLFOCUS => super::ink::lose(ctx, hwnd, field),
        WM_NCCALCSIZE | WM_IME_SETCONTEXT | WM_GETTEXT | WM_GETTEXTLENGTH | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED => def_window_proc_a(ctx, (hwnd, MessageNumber(message), Wparam(wparam), Lparam(lparam))),
        _ => Err(refused),
    }
}

/// フォーカスを得るウィンドウ `hwnd` が入力欄なら、WM_IME_SETCONTEXT の後に送る段。
///
/// # 契約
/// - 後: 入力欄なら最後のエラーを ERROR_FILE_NOT_FOUND にして EM_GETPASSWORDCHAR を送る段、他は空 @test(sake::wizard wizedit_matches_japanese_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&User, Hwnd) -> Vec<Step>)]
pub(crate) fn asked(user: &User, hwnd: Hwnd) -> Vec<Step> {
    if held(user, hwnd).is_ok() { vec![Step::Error(WinError::FILE_NOT_FOUND), Step::Send(Send::values(hwnd, Words { message: EM_GETPASSWORDCHAR, wparam: 0, lparam: 0 }))] } else { Vec::new() }
}

#[cfg(kani)]
mod proofs;
