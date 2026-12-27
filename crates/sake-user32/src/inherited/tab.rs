//! SysTabControl32 (comctl32 5.82) を引き継いだウィンドウの、元の手続き。
//!
//! Windows 実機 (guest/qlieconf.golden) で測った決まり (体験版 b502 の Delphi の TPageControl の使う形):
//! - WM_CREATE は、親に WM_NOTIFYFORMAT (NF_QUERY) と WM_QUERYUISTATE を、自分に同じ様式の WM_STYLECHANGING と WM_STYLECHANGED を送って 0。
//!   最後のエラーは WM_QUERYUISTATE の前に 0、WM_STYLECHANGED の前に ERROR_INVALID_HANDLE、終わりに 0。
//! - 見出しは足した順に並び、最初の見出しが選ばれる。TCM_SETCURSEL は前の選びを返し、範囲の外なら -1 を返して選びを変えない。
//! - TCM_GETITEM は、文字を渡した長さに切って終わりの 0 を足し、状態の欄を 0 にする。
//! - TCM_ADJUSTRECT は、左右と下を 4、上を見出しの行の高さ (tmHeight + 9) だけ縮める。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{TRUE, unsupported};
use sake::win::args::{Lparam, MessageNumber, Wparam};
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::args::Hwnd;
use crate::User;
use crate::syscolor::system_color;
use sake_gdi32::Hgdi;
use sake_gdi32::look::{Op, Smoothing};
use sake_user32_core::tab::Draw;
use super::super::needs;
use super::super::retrieve::WM_PAINT;
use super::super::control::WM_GETDLGCODE;
use super::super::caption::GWL_STYLE;
use super::super::api::{WM_CREATE, WM_DESTROY, WM_MOVE, WM_NCCALCSIZE, WM_NCCREATE, WM_NCDESTROY, WM_SIZE, WM_UAHDESTROYWINDOW};
use super::super::child::WM_PARENTNOTIFY;
use super::super::control::WM_SETFONT;
use super::super::derived::WM_QUERYUISTATE;
use super::super::defproc::{NF_QUERY, NFR_ANSI, WM_NOTIFYFORMAT, WM_STYLECHANGED, WM_STYLECHANGING, def_window_proc_a, WM_SHOWWINDOW};
use super::super::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use super::super::rects::{read_rect_at, write_rect_at};
use super::super::seq::{self, Check, Done, Effect, Param, Send, Step};
use super::super::derived::restyle;
use super::super::derived::paint::{self as derived_paint, Stage};
use super::super::defproc::WM_ERASEBKGND;
use super::{Inherited, Holder, application, holder, text_at};

const API: &str = "TabProc";
/// WM_GETTEXT (guest/sheetinit.golden がシートのタブに問う)。
const WM_GETTEXT: u32 = 0x000D;
/// COLOR_BTNTEXT。
const BUTTON_TEXT: u8 = 18;
/// TCM_GETITEMCOUNT・TCM_GETITEMA・TCM_SETITEMA・TCM_INSERTITEMA・TCM_GETCURSEL・TCM_SETCURSEL・TCM_ADJUSTRECT・TCM_HIGHLIGHTITEM。
const TCM_GETITEMCOUNT: u32 = 0x1304;
const TCM_GETITEMA: u32 = 0x1305;
const TCM_SETITEMA: u32 = 0x1306;
const TCM_INSERTITEMA: u32 = 0x1307;
const TCM_GETCURSEL: u32 = 0x130B;
const TCM_SETCURSEL: u32 = 0x130C;
const TCM_ADJUSTRECT: u32 = 0x1328;
/// TCM_GETITEMRECT。
const TCM_GETITEMRECT: u32 = 0x130A;
const TCM_HIGHLIGHTITEM: u32 = 0x1333;
/// TCIF_TEXT・TCIF_IMAGE・TCIF_PARAM。
const TCIF_TEXT: u32 = 0x0001;
const TCIF_IMAGE: u32 = 0x0002;
const TCIF_PARAM: u32 = 0x0008;
/// TCITEMA の語の数。
const ITEM_WORDS: usize = 7;
/// 見出しの無いか、範囲の外の答え。
const NONE: u32 = u32::MAX;
/// 中身と縁の間と、見出しの行の tmHeight の他の高さ。
const EDGE: i32 = 4;
const ROW_EXTRA: i32 = 9;

/// 見出し一つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Item {
    /// 文字。
    #[save(1)]
    text: Vec<u8>,
    /// 像の番号。
    #[save(2)]
    image: u32,
    /// 利用者の値。
    #[save(3)]
    param: u32,
}

/// タブの状態。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub struct Tab {
    /// 見出し (並びの順)。
    #[save(1)]
    items: Vec<Item>,
    /// 選んだ見出しの位置。
    #[save(2)]
    selected: u32,
    /// WM_SETFONT で覚えたフォント (0 は既定のフォント)。
    #[save(3)]
    font: u32,
    /// Common-Controls 6 の manifest のあるプロセスのタブか。
    #[save(4, absent = false)]
    themed: bool,
}

impl Tab {
    /// 見出しの文字 (並びの順) と、選んだ見出しか。
    pub(crate) fn headings(&self) -> impl Iterator<Item = (&[u8], bool)> {
        (0u32..).zip(&self.items).map(|(at, item)| (&item.text[..], self.selected == at))
    }
}

/// WS_CLIPSIBLINGS。
const WS_CLIPSIBLINGS: u32 = 0x0400_0000;
/// TCS_MULTILINE。
const TCS_MULTILINE: u32 = 0x0200;
/// TCS_HOTTRACK。
const TCS_HOTTRACK: u32 = 0x0040;

/// TCM_SETCURSEL: 見出しの数 `count`・今の選び `selected` のタブで `index` を選んだ、(答え, 新しい選び)。
///
/// # 契約
/// - 後: 範囲の中なら前の選びを答えて `index` を選び、範囲の外 (見出しが無いときも) なら -1 で選びはそのまま @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_tab_select)
///
/// 篩型で絞らない: 位置はどの値でも (比べるだけ)
#[must_use]
pub(super) const fn select(count: u32, selected: u32, index: u32) -> (u32, u32) {
    if index < count { (selected, index) } else { (NONE, selected) }
}

/// TCM_ADJUSTRECT (wParam 0): タブの長方形 `rect` から、フォントの高さ `height` のときの中身の長方形。`row` は見出しの行の tmHeight の他の高さ。
///
/// # 契約
/// - 後: 左右と下を 4、上を `height` + `row` だけ縮めた長方形 (32 ビットで回る) @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_tab_inner_rect)
///
/// 篩型で絞らない: 座標はどの値でも (足すだけ)
#[must_use]
pub(super) const fn inner([left, top, right, bottom]: [i32; 4], height: i32, row: i32) -> [i32; 4] {
    [left.wrapping_add(EDGE), top.wrapping_add(height).wrapping_add(row), right.wrapping_sub(EDGE), bottom.wrapping_sub(EDGE)]
}

/// TCM_GETITEM が書く文字: `text` を、終わりの 0 も含めて `room` バイトに切ったもの。
///
/// # 契約
/// - 拒む: 書く場所の無い `room` が 0 なら `None`
/// - 後: 初めの `room` - 1 バイトまでと終わりの 0 @test(sake::guests qlieconf::the_default_host_matches_windows) @kani(user_tab_text_fits)
///
/// 篩型で絞らない: 長さはどの値でも (短い方で切るだけ)
pub(super) fn cut(text: &[u8], room: usize) -> Option<Vec<u8>> {
    let kept = room.checked_sub(1)?.min(text.len());
    let mut out = text.get(..kept)?.to_vec();
    out.push(0);
    Some(out)
}

/// SysTabControl32 の名前を比べるための形。
pub(crate) const CLASS_KEY: &[u8] = b"SYSTABCONTROL32";

/// CreateWindowExA で作る SysTabControl32 (comctl32 のクラスを直に使う子)。
///
/// # 契約
/// - 拒む: [`super::super::child::create_of`] の拒むものなら `End`
/// - 後: クラスを (無ければ) 登録して、そのクラスの子を作り始める。以後は手続き [`tab_proc`] がメッセージに答える @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — クラスを登録した後で作れない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, [u32; 12]) -> Result<Reply, End>)]
pub(crate) fn create_window(ctx: &mut Ctx<'_, '_, User>, args: [u32; 12]) -> Result<Reply, End> {
    let (atom, _) = super::super::control::ensure_class(ctx, super::super::control::SystemClass::Tab)?;
    super::super::child::create_of(ctx, args, Some(atom))
}

/// タブ `hwnd` の状態。
///
/// # 契約
/// - 拒む: WM_CREATE を受けていないウィンドウなら `End`
/// - 後: その状態 @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
fn state_of(user: &mut User, holder: Holder) -> Result<&mut Tab, End> {
    match user.inherited.get_mut(&holder.hwnd) {
        Some(Inherited::Tab(tab)) => Ok(tab),
        Some(Inherited::Combo(_) | Inherited::List(_)) | None => Err(unsupported(API, User32Case::DerivedControlState)),
    }
}

/// 見出しの数。
fn count(tab: &Tab) -> Result<u32, End> {
    u32::try_from(tab.items.len()).map_err(|_| sake::win::state("タブの見出しの数が 32 ビットを超えた"))
}

/// SysTabControl32 の手続き (sakeuser32.dll の TabProc)。
///
/// # 契約
/// - 拒む: [`holder`] の拒むウィンドウ、測っていないメッセージ、測った形でない見出しの欄か位置なら `End`
/// - 後: 作成・破棄・枠・位置のメッセージは DefWindowProcA と同じ (WM_CREATE は [`create`])、WM_SIZE と WM_SETFONT は 0、見出しのメッセージは上の決まりの答え。最後のエラーは WM_CREATE の他は変えない @test(sake::guests qlieconf::the_default_host_matches_windows) @test(sake::guests sysclass::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ゲストのメモリを読み書きする途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End>)]
pub(crate) fn tab_proc(ctx: &mut Ctx<'_, '_, User>, (hwnd, message, wparam, lparam): (Hwnd, MessageNumber, Wparam, Lparam)) -> Result<Reply, End> {
    let holder = holder(ctx.dll(), API, hwnd.0)?;
    // 見えるタブの見出しやフォントを替えると描き直しが要る (Windows で測っていない)。
    if holder.visible && matches!(message.0, TCM_SETCURSEL | TCM_INSERTITEMA | TCM_SETITEMA | TCM_HIGHLIGHTITEM | WM_SETFONT | WM_STYLECHANGED) {
        return Err(unsupported(API, User32Case::VisibleControlRepaint));
    }
    match message.0 {
        WM_STYLECHANGED if matches!(ctx.dll().inherited.get(&holder.hwnd), Some(Inherited::Tab(tab)) if tab.themed) => Ok(Reply::Return(0)),
        WM_STYLECHANGED => match ctx.read_or_raise::<[u32; 2]>(Va::new(lparam.0))? {
            // 作成で足した WS_CLIPSIBLINGS の知らせ ([`create`]) はタブが受ける。
            Ok([old, new]) if old != new && new == old | WS_CLIPSIBLINGS => Ok(Reply::Return(0)),
            Ok(_) => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
            Err(reply) => Ok(reply),
        },
        WM_NCCREATE | WM_NCCALCSIZE | WM_STYLECHANGING | WM_MOVE | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_SHOWWINDOW | WM_PARENTNOTIFY | WM_UAHDESTROYWINDOW | WM_DESTROY | WM_GETTEXT => {
            def_window_proc_a(ctx, (hwnd, message, wparam, lparam))
        }
        WM_NCDESTROY => {
            ctx.dll_mut().inherited.remove(&holder.hwnd);
            Ok(Reply::Return(0))
        }
        WM_CREATE => create(ctx, holder),
        WM_SIZE => Ok(Reply::Return(0)),
        // DLGC_WANTARROWS と DLGC_WANTCHARS (guest/sheetshow.golden の tab code)。
        WM_GETDLGCODE => Ok(Reply::Return(0x0081)),
        WM_SETFONT => {
            state_of(ctx.dll_mut(), holder)?.font = wparam.0;
            Ok(Reply::Return(0))
        }
        TCM_GETITEMCOUNT => Ok(Reply::Return(count(state_of(ctx.dll_mut(), holder)?)?)),
        TCM_GETCURSEL => {
            let tab = state_of(ctx.dll_mut(), holder)?;
            Ok(Reply::Return(if tab.items.is_empty() { NONE } else { tab.selected }))
        }
        TCM_SETCURSEL => {
            let tab = state_of(ctx.dll_mut(), holder)?;
            let (answer, selected) = select(count(tab)?, tab.selected, wparam.0);
            tab.selected = selected;
            Ok(Reply::Return(answer))
        }
        TCM_GETITEMRECT => item_rect(ctx, holder, wparam.0, lparam.0),
        WM_ERASEBKGND if holder.visible => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        WM_PAINT if wparam.0 == 0 && holder.visible => repaint(ctx, holder),
        WM_PAINT if wparam.0 != 0 => paint(ctx, holder, wparam.0),
        TCM_INSERTITEMA => insert(ctx, holder, wparam.0, lparam.0),
        TCM_SETITEMA | TCM_GETITEMA => {
            let fields = match ctx.read_or_raise::<[u32; ITEM_WORDS]>(Va::new(lparam.0))? {
                Ok(fields) => fields,
                Err(reply) => return Ok(reply),
            };
            if message.0 == TCM_SETITEMA { set(ctx, holder, wparam.0, fields) } else { get(ctx, holder, wparam.0, lparam.0, fields) }
        }
        TCM_ADJUSTRECT if wparam.0 == 0 => {
            let tab = state_of(ctx.dll_mut(), holder)?;
            if tab.items.is_empty() {
                return Err(unsupported(API, User32Case::DerivedControlState));
            }
            let (font, row) = (tab.font, if tab.themed { ROW_EXTRA.wrapping_add(1) } else { ROW_EXTRA });
            let height = needs::font_height(ctx, API, font)?;
            let rect = read_rect_at(ctx, API, lparam.0)?;
            write_rect_at(ctx, API, lparam.0, inner(rect, height, row))?;
            Ok(Reply::Return(0))
        }
        // 隠れたタブでは何も起こらず、範囲の外でも 0。
        TCM_HIGHLIGHTITEM if lparam.0 == 0 => Ok(Reply::Return(0)),
        _ if application(message.0) => def_window_proc_a(ctx, (hwnd, message, wparam, lparam)),
        _ => Err(unsupported(API, User32Case::UnmeasuredControlMessage)),
    }
}

/// WM_CREATE: 状態を作り、親と自分へ問いと知らせを送って 0。
///
/// # 契約
/// - 拒む: 測っていない様式か、WM_NOTIFYFORMAT と WM_QUERYUISTATE に既定の処理と違う答えを返す親なら `End`
/// - 後: 見出しの無い状態を覚え、上の列を始めて 0 @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 状態を覚えた後で列を始める途中で止まる
fn create(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<Reply, End> {
    let Holder { hwnd, parent, style, visible: _ } = holder;
    if !sake_user32_core::tab::measured(style) {
        return Err(unsupported(API, User32Case::UnmeasuredControlStyle));
    }
    let themed = super::super::derived::class::common_controls_6(ctx, API)?;
    ctx.dll_mut().inherited.insert(hwnd, Inherited::Tab(Tab { themed, ..Tab::default() }));
    let ask = |message, wparam, lparam, answer| Step::Send(Send { hwnd: parent, message, wparam: Param::Value(wparam), lparam: Param::Value(lparam), check: Check::Equals(answer) });
    // comctl32 のタブは作成で WS_CLIPSIBLINGS を足す (guest/sheetinit.golden のシートのタブ)。
    let clipped = style | WS_CLIPSIBLINGS;
    let styles = [style, if themed { clipped | TCS_HOTTRACK } else { clipped }];
    let [before, change, after] = restyle(hwnd, GWL_STYLE, styles);
    let steps = vec![
        ask(WM_NOTIFYFORMAT, hwnd.0, NF_QUERY, NFR_ANSI),
        Step::Succeed,
        ask(WM_QUERYUISTATE, 0, 0, 0),
        before,
        Step::Error(WinError::INVALID_HANDLE),
        change,
        after,
        Step::Succeed,
    ];
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// TCM_INSERTITEMA: 見出しを並びの終わりに足す。
///
/// # 契約
/// - 拒む: 文字と像の他の欄か、並びの終わりでない位置なら `End`
/// - 後: 渡した文字と像 (利用者の値は 0) の見出しを足してその位置を返す。最初の見出しは選んだ見出しになる。TCITEMA か文字を読めなければ access violation の答え @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる
///
/// 篩型で絞らない: ゲストの値はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32, u32) -> Result<Reply, End>)]
fn insert(ctx: &mut Ctx<'_, '_, User>, holder: Holder, index: u32, lparam: u32) -> Result<Reply, End> {
    let [mask, _, _, text, _, image, _] = match ctx.read_or_raise::<[u32; ITEM_WORDS]>(Va::new(lparam))? {
        Ok(fields) => fields,
        Err(reply) => return Ok(reply),
    };
    if mask & !TCIF_IMAGE != TCIF_TEXT || index != count(state_of(ctx.dll_mut(), holder)?)? {
        return Err(unsupported(API, User32Case::TabItemForm));
    }
    let text = match text_at(ctx, API, text)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    // TCIF_IMAGE の無い見出しの像は無い (-1)。
    let image = if mask & TCIF_IMAGE != 0 { image } else { NONE };
    state_of(ctx.dll_mut(), holder)?.items.push(Item { text, image, param: 0 });
    Ok(Reply::Return(index))
}

/// タブ `holder` の見出しの長方形と、そのフォント。
///
/// # 契約
/// - 拒む: 版 6 のタブ、WM_SETFONT の無いフォント、ニーモニック (`&`) のある文字、幅を測れない文字、一行に入らない TCS_MULTILINE のタブなら `End`
/// - 後: [`sake_user32_core::tab::items`] の長方形 @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測る DC を作った後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder) -> Result<(Vec<[i32; 4]>, u32), End>)]
fn layout(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<(Vec<[i32; 4]>, u32), End> {
    let tab = state_of(ctx.dll_mut(), holder)?;
    if tab.themed || tab.font == 0 {
        return Err(unsupported(API, User32Case::UnmeasuredControlFace));
    }
    let (font, texts) = (tab.font, tab.items.iter().map(|item| item.text.clone()).collect::<Vec<_>>());
    if texts.iter().any(|text| text.contains(&b'&')) {
        return Err(unsupported(API, User32Case::ControlTextMarks));
    }
    let height = needs::font_height(ctx, API, font)?;
    let widths = crate::msgbox::measured(ctx, Hgdi(font), |ctx, dc| texts.iter().map(|text| needs::text_extent(ctx, API, dc.0, text).map(|(width, _)| width)).collect::<Result<Vec<_>, End>>())?;
    let items = sake_user32_core::tab::items(&widths, height).ok_or(unsupported(API, User32Case::UnmeasuredControlFace))?;
    if holder.style & TCS_MULTILINE != 0 {
        let whole = seq::window_bounds(ctx, holder.hwnd)?;
        let width = i32::try_from(whole.right).map_err(|_| unsupported(API, User32Case::UnmeasuredControlFace))?;
        if !sake_user32_core::tab::one_row(&items, width) {
            return Err(unsupported(API, User32Case::UnmeasuredControlFace));
        }
    }
    Ok((items, font))
}

/// TCM_GETITEMRECT: `index` 番目の見出しの長方形を `out` に書いて TRUE。
///
/// # 契約
/// - 拒む: [`layout`] の拒むもの、範囲の外、書けない番地なら `End`
/// - 後: 長方形を書いて TRUE @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 測った後で書けずに止まる
///
/// 篩型で絞らない: ゲストの値はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32, u32) -> Result<Reply, End>)]
fn item_rect(ctx: &mut Ctx<'_, '_, User>, holder: Holder, index: u32, out: u32) -> Result<Reply, End> {
    let (items, _) = layout(ctx, holder)?;
    let &rect = items.get(sake::guest::host_len(index)).ok_or(unsupported(API, User32Case::TabItemForm))?;
    write_rect_at(ctx, API, out, rect)?;
    Ok(Reply::Return(TRUE))
}

/// WM_PAINT (wParam の DC): タブを描いて 0。
///
/// # 契約
/// - 拒む: [`layout`] と [`sake_user32_core::tab::paint`] の拒むもの、DC でないハンドルなら `End`
/// - 後: 本体と見出しを DC に描く。DC に選んでいるフォントは変えない @test(sake::guests tabpaint::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ゲストの値はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32) -> Result<Reply, End>)]
fn paint(ctx: &mut Ctx<'_, '_, User>, holder: Holder, dc: u32) -> Result<Reply, End> {
    let refuse = || unsupported(API, User32Case::UnmeasuredControlFace);
    let (items, font) = layout(ctx, holder)?;
    let whole = seq::window_bounds(ctx, holder.hwnd)?;
    let client = (i32::try_from(whole.right).map_err(|_| refuse())?, i32::try_from(whole.bottom).map_err(|_| refuse())?);
    let tab = state_of(ctx.dll_mut(), holder)?;
    let texts: Vec<Vec<u8>> = tab.items.iter().map(|item| item.text.clone()).collect();
    let selected = sake::guest::host_len(tab.selected);
    let draws = sake_user32_core::tab::paint(client, &items, selected).ok_or_else(refuse)?;
    let mut ops = Vec::with_capacity(draws.len());
    for draw in draws {
        ops.push(match draw {
            Draw::Fill(rect, color) => Op::Fill(needs::logical_area(ctx, API, dc, rect)?, system_color(color)),
            Draw::Label { index, at: (x, y) } => {
                let area = needs::logical_area(ctx, API, dc, [x, y, x, y])?;
                Op::Text((area.left, area.top), texts.get(index).cloned().ok_or_else(refuse)?, system_color(BUTTON_TEXT), Smoothing::Font)
            }
        });
    }
    let before = needs::lend_font(ctx, Hgdi(dc), font).ok_or_else(refuse)?;
    let drawn = needs::draw_look(ctx, Hgdi(dc), &ops);
    needs::restore_font(ctx, Hgdi(dc), before);
    drawn?;
    Ok(Reply::Return(0))
}

/// 見えるタブの WM_PAINT: 消去を求められていれば自分へ WM_ERASEBKGND を送り、ウィンドウの DC に [`paint`] と同じに描いて、
/// 更新の領域を空にする。
///
/// # 契約
/// - 拒む: [`crate::derived::paint::begin`] の拒むもの、DC を作れないか、[`paint`] の拒むものなら `End`
/// - 後: 上の順の列を始めて 0 @test(sake::guests sheetshow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — DC を作った後で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder) -> Result<Reply, End>)]
fn repaint(ctx: &mut Ctx<'_, '_, User>, holder: Holder) -> Result<Reply, End> {
    let (whole, mut steps) = derived_paint::begin(ctx, holder.hwnd)?;
    let dc = needs::window_dc(ctx, holder.hwnd, Some(whole))?;
    steps.extend([Step::Derived { hwnd: holder.hwnd, dc, stage: Stage::Tabs }, Step::Effect(Effect::Validate(holder.hwnd))]);
    let thread = ctx.thread();
    seq::run(ctx, thread, steps, Done::Value(0))
}

/// [`repaint`] の列の、消去の後で描く段。
///
/// # 契約
/// - 拒む: [`holder`] と [`paint`] の拒むものなら `End`
/// - 後: ウィンドウの DC に描く @test(sake::guests sheetshow::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 描く途中で止まる
///
/// 篩型で絞らない: ハンドルはどの値でも (表を引くだけ)
pub(crate) fn repainted(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, dc: Hgdi) -> Result<(), End> {
    let holder = holder(ctx.dll(), API, hwnd.0)?;
    paint(ctx, holder, dc.0)?;
    Ok(())
}

/// `index` 番目の見出し。
///
/// # 契約
/// - 拒む: 範囲の外 (Windows で測っていない) なら `End`
/// - 後: その見出し @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: user
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 位置はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut User, Holder, u32) -> Result<&mut Item, End>)]
fn item(user: &mut User, holder: Holder, index: u32) -> Result<&mut Item, End> {
    state_of(user, holder)?.items.get_mut(sake::guest::host_len(index)).ok_or(unsupported(API, User32Case::TabItemForm))
}

/// TCM_SETITEMA: 見出しの利用者の値を替える。
///
/// # 契約
/// - 拒む: 利用者の値の他の欄か、範囲の外なら `End`
/// - 後: 利用者の値を替えて TRUE @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ゲストの値はどの値でも (写すだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32, [u32; _]) -> Result<Reply, End>)]
fn set(ctx: &mut Ctx<'_, '_, User>, holder: Holder, index: u32, [mask, _, _, _, _, _, param]: [u32; ITEM_WORDS]) -> Result<Reply, End> {
    if mask != TCIF_PARAM {
        return Err(unsupported(API, User32Case::TabItemForm));
    }
    item(ctx.dll_mut(), holder, index)?.param = param;
    Ok(Reply::Return(TRUE))
}

/// TCM_GETITEMA: 求めた欄を TCITEMA `out` に書く。
///
/// # 契約
/// - 拒む: 文字・像・利用者の値の他の欄、範囲の外、文字を求めて場所が 0 バイト、書けない番地なら `End`
/// - 後: 求めた欄と状態の 0 を書き、文字は [`cut`] を渡した番地に書いて TRUE @test(sake::guests qlieconf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字を書いた後で TCITEMA を書けずに止まる
///
/// 篩型で絞らない: ゲストの値はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, Holder, u32, u32, [u32; _]) -> Result<Reply, End>)]
fn get(ctx: &mut Ctx<'_, '_, User>, holder: Holder, index: u32, out: u32, [mask, _, state_mask, text, room, image, param]: [u32; ITEM_WORDS]) -> Result<Reply, End> {
    if mask & !(TCIF_TEXT | TCIF_IMAGE | TCIF_PARAM) != 0 {
        return Err(unsupported(API, User32Case::TabItemForm));
    }
    let found = item(ctx.dll_mut(), holder, index)?.clone();
    if mask & TCIF_TEXT != 0 {
        let bytes = cut(&found.text, sake::guest::host_len(room)).ok_or(unsupported(API, User32Case::TabItemForm))?;
        abi::write_bytes(ctx.core().process, ctx.env(), Va::new(text), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    }
    let image = if mask & TCIF_IMAGE != 0 { found.image } else { image };
    let param = if mask & TCIF_PARAM != 0 { found.param } else { param };
    let bytes: Vec<u8> = sake::guest::le_bytes(&[mask, 0, state_mask, text, room, image, param]);
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(out), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(Reply::Return(TRUE))
}

#[cfg(test)]
mod tests {
    use super::{Item, Tab};

    /// 画面の木が読む見出しは、並びの順の文字と、選んだ一つ。
    #[test]
    fn headings_name_the_selected_one() {
        let item = |text: &[u8]| Item { text: text.to_vec(), image: 0, param: 0 };
        let tab = Tab { items: vec![item(b"General"), item(b"&Sound")], selected: 1, ..Tab::default() };
        assert_eq!(tab.headings().collect::<Vec<_>>(), [(&b"General"[..], false), (&b"&Sound"[..], true)]);
    }
}
