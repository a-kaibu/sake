//! SetWindowLongA・SetWindowLongW の様式 (GWL_STYLE) と拡張様式 (GWL_EXSTYLE) の書き換え。

use std::collections::BTreeMap;

use super::{WS_EX_TOPMOST, offscreen};
use crate::end::End;
use crate::win::{Reply, state};
use crate::win::api::unsupported;
use crate::win::cases::User32Case;
use crate::win::ctx::Ctx;
use crate::win::user32::defproc::{WM_STYLECHANGED, WM_STYLECHANGING};
use crate::win::user32::family::WS_CHILD;
use crate::win::user32::frame::WS_CLIPSIBLINGS;
use crate::win::user32::seq::{self, Check, Done, Effect, Param, Send, Step};
use crate::win::user32::{Hwnd, User, Window, caption, create, frame};
use crate::win::user32::desktop::desktop_rect;

/// 重なるウィンドウへの様式 `value` の書き込みの後の様式。重なるウィンドウは WS_CLIPSIBLINGS を外せない (guest/dxutwin.golden の
/// restyle: 0x00CA0000 を書くと 0x04CA0000 のまま)。
///
/// # 契約
/// - 後: 子なら `value`、他は WS_CLIPSIBLINGS を足した様式 @kani(user_kept_style)
///
/// 篩型で絞らない: 様式はどの値でも (ビットを足すだけ)
#[flux_rs::sig(fn(u32, bool) -> u32)]
pub(in crate::win::user32) const fn kept_style(value: u32, child: bool) -> u32 {
    if child { value } else { value | WS_CLIPSIBLINGS }
}

/// 様式の書き換えで隠した (WS_VISIBLE だけを外した) ウィンドウの、前に得た DC の描ける範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DcRange {
    /// 見えていたときのまま。
    Kept,
    /// 隠した後に置き直すか GetDC を呼び、空になった。
    Empty,
}

/// 様式の書き換えで隠したウィンドウの表。ShowWindow や SetWindowPos で隠すのと違い、Windows は前に得た DC の描ける範囲を
/// 隠した時には作り直さない (Windows 実機 guest/restyle.golden の draw)。
#[derive(Debug, Default)]
pub(in crate::win) struct StyleHidden(BTreeMap<Hwnd, DcRange>);

impl StyleHidden {
    /// 様式の書き換えで `hwnd` を隠した。
    ///
    /// # 契約
    /// - 後: `hwnd` は隠れていて、前に得た DC でまだ描ける @test(sake::guests restyle::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win::user32) fn hide(&mut self, hwnd: Hwnd) {
        self.0.insert(hwnd, DcRange::Kept);
    }

    /// `hwnd` を見せたか、別の仕方で隠したか、壊した。
    ///
    /// # 契約
    /// - 後: `hwnd` は表に無い @test(sake::guests restyle::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win::user32) fn forget(&mut self, hwnd: Hwnd) {
        self.0.remove(&hwnd);
    }

    /// `hwnd` の DC の描ける範囲を作り直した。
    ///
    /// # 契約
    /// - 後: 隠れているかは変わらず、前に得た DC で描けない @test(sake::guests restyle::the_default_host_matches_windows)
    /// - 変える: self
    pub(in crate::win::user32) fn settle(&mut self, hwnd: Hwnd) {
        if let Some(range) = self.0.get_mut(&hwnd) {
            *range = DcRange::Empty;
        }
    }

    /// 隠れていても、前に得た DC で描けるか。
    ///
    /// # 契約
    /// - 後: 隠した後に描ける範囲を作り直していなければ真 @test(sake::guests restyle::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn drawable(&self, hwnd: Hwnd) -> bool {
        self.0.get(&hwnd) == Some(&DcRange::Kept)
    }

    /// 様式の書き換えで隠れているか。
    ///
    /// # 契約
    /// - 後: 表にあれば真 @test(sake::guests restyle::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win::user32) fn hidden(&self, hwnd: Hwnd) -> bool {
        self.0.contains_key(&hwnd)
    }
}

/// GWL_STYLE の書き換えのうち、様式のビットの他に起きること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) enum StyleRewrite {
    /// 様式のビットだけが替わる。
    Bits,
    /// WS_VISIBLE が外れて隠れる。活性化も Z 順の知らせも送らず、活性とフォーカスは残る (Windows 実機 guest/restyle.golden)。
    Hide,
}

/// SetWindowLongA の GWL_STYLE で書けると測った様式と、起きること: 今と同じ様式か、見える (`visible`)、題名の欄とメニュー (`menu`) の
/// あるウィンドウの WS_POPUP だけを替えた様式 (guest/sdlwindow.golden の setstyle、guest/fullwin.golden の style・plain) はビットだけ、
/// 見える、題名の欄がありメニューも子も無い (`children` が偽)、親の無いウィンドウの WS_VISIBLE だけを外した様式 (guest/restyle.golden) は隠す。
/// 隠れた、題名の欄とメニューのあるポップアップから枠 ([`frame::CAPTIONED_POPUP_BODY`] と最大化のボタン) を全て除いた様式 (体験版 4025。
/// guest/fullpop.golden の style) もビットだけ。
///
/// # 契約
/// - 拒む: 他の変化は `ChangeStyle` @kani(user_style_rewrite)
/// - 後: 同じ様式と WS_POPUP の変化と枠を全て除く変化は `Bits`、WS_VISIBLE を外す変化は `Hide` @kani(user_style_rewrite)
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, bool, bool, bool) -> Result<StyleRewrite, User32Case>)]
pub(in crate::win::user32) const fn style_rewrite_case(old: u32, new: u32, visible: bool, menu: bool, children: bool) -> Result<StyleRewrite, User32Case> {
    let captioned = old & frame::WS_CAPTION == frame::WS_CAPTION && old & WS_CHILD == 0;
    let bared = !visible && old & frame::WS_POPUP != 0 && old & !new == POPUP_FRAME && new & !old == 0;
    if old == new || (captioned && menu && (bared || (visible && old ^ new == frame::WS_POPUP))) {
        Ok(StyleRewrite::Bits)
    } else if old ^ new == frame::WS_VISIBLE && visible && captioned && !menu && !children {
        Ok(StyleRewrite::Hide)
    } else {
        Err(User32Case::ChangeStyle)
    }
}

/// 題名の欄のあるポップアップの枠の様式の全て (題名の欄・システムメニュー・最小化と最大化のボタン)。
const POPUP_FRAME: u32 = frame::CAPTIONED_POPUP_BODY | frame::WS_MAXIMIZEBOX;

/// SetWindowLongA の GWL_STYLE: WM_STYLECHANGING を送り、様式 ([`kept_style`]) を替え、WM_STYLECHANGED を送る (同じ様式でも送る。Windows 実機)。
/// 題名の欄を除けば、最後のエラーを 0 にし、DWM が枠を描かなくなった知らせの WM_DWMNCRENDERINGCHANGED (0) も投函する
/// (guest/fullpop.golden の style と、その後に取り出したもの)。
///
/// # 契約
/// - 拒む: 後の様式 ([`kept_style`]) が [`style_rewrite_case`] の拒む様式で [`offscreen::revealable`] でもなければ `End`
/// - 後: WM_STYLECHANGING (前と渡した様式) と WM_STYLECHANGED (前と後の様式) の間に様式を替える (画面の外で準備しているポップアップに WS_VISIBLE を足すなら見せ、見えるウィンドウから外すなら隠す) 列を始め、前の様式を返す。最後のエラーは、題名の欄を除けば 0 で、他は変えない @test(sake::guests fullpop::the_default_host_matches_windows) @test(sake::guests bgiwin::the_default_host_matches_windows) @test(the_sdlwindow_scenario_translated_matches_windows) @test(sake::guests dxutwin::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows) @test(sake::guests restyle::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_style(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, value: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let window = ctx.dll().window(hwnd.0).ok_or(state("様式を書くウィンドウが無い"))?;
    let old = window.style;
    let kept = kept_style(value, old & WS_CHILD != 0);
    let change = if offscreen::revealable(desktop_rect(ctx.dll().desktop.screen), window, kept) {
        Effect::Reveal(hwnd)
    } else {
        match style_rewrite_case(old, kept, window.visible, window.menu.is_some(), !window.children.is_empty()).map_err(|case| unsupported(api, case))? {
            StyleRewrite::Bits => Effect::Style { hwnd, value: kept },
            StyleRewrite::Hide => Effect::HideByStyle(hwnd),
        }
    };
    let send = |message, new| Step::Send(Send { hwnd, message, wparam: Param::Value(caption::GWL_STYLE), lparam: Param::Style([old, new]), check: Check::Nothing });
    let mut steps = vec![send(WM_STYLECHANGING, value), Step::Effect(change), send(WM_STYLECHANGED, kept)];
    if frame::captioned(old) && !frame::captioned(kept) {
        steps.push(Step::Succeed);
        create::post_rendering(ctx, at.thread, hwnd, false)?;
    }
    seq::run(ctx, at.thread, steps, Done::Value(old))
}

/// ウィンドウの様式を `value` に替え、拡張の様式を合わせる ([`edge_kept`])。
///
/// # 契約
/// - 後: 様式は `value`、拡張の様式は [`edge_kept`] @test(sake::guests fullpop::the_default_host_matches_windows)
/// - 変える: window
///
/// 篩型で絞らない: 様式はどの値でも (書くだけ)
#[flux_rs::spec(fn(&mut Window, u32))]
pub(in crate::win::user32) const fn restyle(window: &mut Window, value: u32) {
    window.style = value;
    window.ex_style = edge_kept(value, window.ex_style);
}

/// 様式を `style` に替えた後の拡張の様式: 題名の欄が無くなれば WS_EX_WINDOWEDGE も無くなる。
///
/// # 契約
/// - 後: 題名の欄があればそのまま、無ければ WS_EX_WINDOWEDGE だけを除いたもの @kani(user_style_rewrite) @test(sake::guests fullpop::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどのビットでも (比べて 1 ビットを除くだけ)
#[flux_rs::spec(fn(u32, u32) -> u32)]
pub(in crate::win::user32) const fn edge_kept(style: u32, ex_style: u32) -> u32 {
    if style & frame::WS_CAPTION == frame::WS_CAPTION { ex_style } else { ex_style & !frame::WS_EX_WINDOWEDGE }
}

/// 書き換えた後の拡張様式 ([`ex_style_rewrite`])。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(in crate::win::user32) struct ExStyles {
    /// WM_STYLECHANGED の STYLESTRUCT の後の様式。
    pub(in crate::win::user32) told: u32,
    /// ウィンドウの拡張様式。
    pub(in crate::win::user32) stored: u32,
}

/// SetWindowLongA の GWL_EXSTYLE に渡した拡張様式 `value` で変わった後の、WM_STYLECHANGED が知らせる拡張様式と、ウィンドウの拡張様式。
/// WS_EX_TOPMOST は SetWindowPos でしか変わらないので、今の拡張様式 `old` に足しても変わらない (Windows 実機 guest/fullwin.golden の
/// exstyle)。WS_EX_WINDOWEDGE は外しても残り、知らせるのは外した値 (guest/oncecapstyle.golden の second の前の様式)。
///
/// # 契約
/// - 拒む: 今と同じ拡張様式 (guest/ownedform.golden の exstyle) か、WS_EX_ACCEPTFILES を替えるか WS_EX_WINDOWEDGE を外す形か、最前面でないウィンドウの今の拡張様式に WS_EX_TOPMOST を足す形の他 (測っていない) は `RewriteExtendedStyle` @kani(user_ex_style_rewrite)
/// - 後: 上の二つの拡張様式 @test(sake::guests oncecapstyle::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
///
/// 篩型で絞らない: 様式はどのビットでも (比べるだけ)
#[flux_rs::spec(fn(u32, u32) -> Result<ExStyles, User32Case>)]
pub(in crate::win::user32) const fn ex_style_rewrite(old: u32, value: u32) -> Result<ExStyles, User32Case> {
    let edge = old & frame::WS_EX_WINDOWEDGE;
    if old & WS_EX_TOPMOST == 0 && value == old | WS_EX_TOPMOST {
        Ok(ExStyles { told: old, stored: old })
    } else if (old ^ (value | edge)) & !caption::WS_EX_ACCEPTFILES == 0 {
        Ok(ExStyles { told: value, stored: value | edge })
    } else {
        Err(User32Case::RewriteExtendedStyle)
    }
}

/// SetWindowLongA の GWL_EXSTYLE: WM_STYLECHANGING (後の様式は渡した値) と WM_STYLECHANGED (後の様式は変わった後の値) を送る。
///
/// # 契約
/// - 拒む: [`ex_style_rewrite`] の拒む形なら `End`
/// - 後: 上の列 (GWL_EXSTYLE、前と後の拡張様式) を始め、前の拡張様式を返す。最後のエラーは変えない @test(sake::guests ownedform::the_default_host_matches_windows) @test(sake::guests fullwin::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 列を始める途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<User>, &str, Hwnd, u32) -> Result<Reply, End>)]
pub(in crate::win::user32) fn set_ex_style(ctx: &mut Ctx<'_, '_, User>, api: &'static str, hwnd: Hwnd, value: u32) -> Result<Reply, End> {
    let at = ctx.at();
    let old = ctx.dll().window(hwnd.0).map_or(0, |window| window.ex_style);
    let ExStyles { told, stored } = ex_style_rewrite(old, value).map_err(|case| unsupported(api, case))?;
    let send = |message, after| Step::Send(Send { hwnd, message, wparam: Param::Value(caption::GWL_EXSTYLE), lparam: Param::Style([old, after]), check: Check::Nothing });
    seq::run(ctx, at.thread, vec![send(WM_STYLECHANGING, value), Step::Effect(Effect::ExStyle { hwnd, value: stored }), send(WM_STYLECHANGED, told)], Done::Value(old))
}
