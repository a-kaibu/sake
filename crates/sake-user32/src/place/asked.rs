//! ウィンドウを動かす前に WM_WINDOWPOSCHANGING で手続きに尋ね、手続きの残した WINDOWPOS に従う段。

use sake_user32_core::setpos::{Relocation, Rewrite, relocation};
use super::{HWND_TOP, MOVE_FLAGS, MOVED_HIDDEN, SWP_NOACTIVATE, SWP_NOCOPYBITS, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_NCCALCSIZE, placed, sending, spanned};
use sake::end::End;
use sake_num::{Absent, OrAbsent};
use sake::win::api::unsupported;
use crate::cases::User32Case;
use sake::win::ctx::Ctx;
use crate::family::Family;
use crate::input::{WM_WINDOWPOSCHANGED, WM_WINDOWPOSCHANGING};
use crate::seq::{self, Check, Effect, Param, Step, WindowPos};
use crate::derived::Derived;
use crate::child::shift::WM_CHILDACTIVATE;
use crate::{Hwnd, Role, User};

/// 手続きが WINDOWPOS の旗 (`sent` から `asked`) に足した、長方形の変え方。
///
/// Windows は、手続きが足した SWP_NOMOVE なら今の左上を、SWP_NOSIZE なら今の大きさを保つ (Windows 実機 guest/flatform.golden。
/// VCL の TCustomForm.WMWindowPosChanging が SWP_NOMOVE を足す)。
///
/// # 契約
/// - 拒む: 旗の足した SWP_NOMOVE・SWP_NOSIZE の他が変わっていれば `None` @kani(user_kept_by_procedure)
/// - 後: 左上を保つか、大きさを保つか @kani(user_kept_by_procedure)
pub(crate) const fn kept_by_procedure(sent: u32, asked: u32) -> Option<Kept> {
    if asked & !(SWP_NOMOVE | SWP_NOSIZE) != sent & !(SWP_NOMOVE | SWP_NOSIZE) || asked & sent != sent {
        return None;
    }
    Some(Kept { origin: asked & SWP_NOMOVE != 0, size: asked & SWP_NOSIZE != 0 })
}

/// 動かすウィンドウの保つもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Kept {
    /// 左上。
    pub(crate) origin: bool,
    /// 大きさ。
    pub(crate) size: bool,
}

/// 隠れたウィンドウ `hwnd` を、覚えた移す先へ動かすことを尋ねる段。`given` は渡した位置と大きさ、`flags` は渡した旗。
///
/// # 契約
/// - 後: WM_WINDOWPOSCHANGING を送り、戻ったら [`requested`] の列へ続く段 @test(sake::guests movewin::the_default_host_matches_windows) @test(sake::guests qlieconf::the_default_host_matches_windows)
pub(crate) const fn asking(hwnd: Hwnd, given: [i32; 4], flags: u32) -> Step {
    sending(hwnd, WM_WINDOWPOSCHANGING, Param::Value(0), Param::Pos(WindowPos { hwnd, after: HWND_TOP, rect: given, flags }), Check::Requested(hwnd))
}

/// ウィンドウ `hwnd` が、大きさの変わったときに前の画素を写さない (SWP_NOCOPYBITS) ものか。同じ様式 (CS_VREDRAW | CS_HREDRAW) の
/// クラスでも、COMBOBOX を受け継いだ欄 (Common-Controls 6 の引き継いだ欄も。guest/qlieconf6.golden) だけが付け、EDIT を受け継いだ欄は付けない (guest/wizmemo.ja-golden)。
///
/// # 契約
/// - 後: COMBOBOX を受け継いだ欄なら真 @test(sake::guests qlieconf6::the_default_host_matches_windows) @test(sake::guests japan::wizrun::the_japanese_host_matches_windows) @test(sake::guests japan::wizmemo::the_japanese_host_matches_windows)
#[flux_rs::spec(fn(&User, Hwnd) -> bool)]
fn discards(user: &User, hwnd: Hwnd) -> bool {
    let derived = matches!(user.roles.of(hwnd), Role::Derived(derived) if matches!(**derived, Derived::ComboBox(_)));
    derived || crate::inherited::combo::themed(user, hwnd)
}

/// 隠れたウィンドウか見える子を動かす WM_WINDOWPOSCHANGING (中身 `sent`) に手続きが `asked` を残した後の段。
///
/// # 契約
/// - 拒む: 移す先を覚えていないウィンドウ、長方形の変わる見える最上位のウィンドウ、見える子の [`crate::child::shift::covers_old`] の拒む移す先、[`kept_by_procedure`] の拒む書き換え、旗の他を書き換えた WINDOWPOS なら `End`
/// - 後: 旗 0 の子は WM_WINDOWPOSCHANGED の前に並びの上へ出して WM_CHILDACTIVATE を送る。手続きがウィンドウを壊していれば移す先を忘れて空。他は、WM_GETMINMAXINFO の答えに収めた移す先と、保つものに従って移す先の長方形を決めて覚え、[`relocation`] の決める列 (変わらなければ移す先を忘れる、位置だけなら運ぶ、大きさが変われば WM_NCCALCSIZE) と、見える子なら描き直しと、WM_WINDOWPOSCHANGED、変わったときはメニューの行の WM_UAHINITMENU と、最上位のウィンドウならまだのアイコンを尋ねる段と、フォーカスのあるウィンドウなら最後のエラーを 0 にする段 (guest/childnest.golden の child.moved) を返す @test(sake::guests childnest::the_default_host_matches_windows) @test(sake::guests movequiet::the_default_host_matches_windows) @test(sake::guests flatform::the_default_host_matches_windows) @test(sake::guests movewin::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 移す先を覚えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, &[u8], &[u8]) -> Result<Vec<Step>, End>)]
pub(crate) fn requested(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, sent: &[u8], asked: &[u8]) -> Result<Vec<Step>, End> {
    const API: &str = "SetWindowPos";
    let rewritten = || unsupported(API, User32Case::WindowPosRewritten);
    let (body, flags) = sent.split_last_chunk::<4>().ok_or(rewritten())?;
    let (asked_body, asked_flags) = asked.split_last_chunk::<4>().ok_or(rewritten())?;
    let kept = kept_by_procedure(u32::from_le_bytes(*flags), u32::from_le_bytes(*asked_flags)).filter(|_| body == asked_body).ok_or(rewritten())?;
    let Some(window) = ctx.dll().window(hwnd.0) else {
        ctx.dll_mut().placing.remove(&hwnd);
        return Ok(Vec::new());
    };
    let (now, client, child) = (window.window, window.client(), matches!(window.family, Family::Child { .. }));
    let row = crate::menu::init::has_row(ctx.dll(), hwnd);
    let given = ctx.dll().placing.get(&hwnd).copied().ok_or(sake::win::state("移す先の長方形が無い"))?;
    let (left, top) = if kept.origin { (now.left, now.top) } else { (given.left, given.top) };
    let [_, _, width, height] = seq::position(if kept.size { now } else { given });
    let target = spanned([left, top, width, height]);
    let shown = ctx.dll().windows.shown(hwnd);
    let mut alone = None;
    if shown && target != now {
        if !child {
            return Err(unsupported("MoveWindow", User32Case::MoveVisibleOtherWindow));
        }
        crate::child::shift::covers_old(ctx.dll(), hwnd, target).map_err(|case| unsupported(API, case))?;
        alone = crate::child::shift::shown::repaints(ctx.dll(), hwnd, now);
    }
    ctx.dll_mut().placing.insert(hwnd, target);
    // 見える子は描き直すので、SWP_NOREDRAW が付かない (Windows 実機 guest/formstay.golden の align)。
    let base = if shown { MOVE_FLAGS } else { MOVED_HIDDEN };
    let mut steps = match relocation(Rewrite { base, moved: (now.left, now.top) != (left, top), sized: now.size() != target.size() }) {
        Relocation::Same if child && activates(*flags) => return Ok(vec![sending(hwnd, WM_CHILDACTIVATE, Param::Value(0), Param::Value(0), Check::Nothing), Step::Effect(Effect::Unplace(hwnd))]),
        Relocation::Same => return Ok(vec![Step::Effect(Effect::Unplace(hwnd))]),
        Relocation::Moved { placed: flags } => {
            if let Some(parent) = alone {
                crate::child::shift::shown::slid(ctx.dll(), (hwnd, parent), now, placed(hwnd, flags))?
            } else {
                vec![Step::Effect(Effect::Slide(hwnd)), placed(hwnd, flags)]
            }
        }
        Relocation::Sized { calc, placed: flags } => {
            let copied = if discards(ctx.dll(), hwnd) { SWP_NOCOPYBITS } else { 0 };
            let (calc, flags) = (calc | copied, flags | copied);
            let after = sending(hwnd, WM_WINDOWPOSCHANGED, Param::Value(0), Param::Reshaped { hwnd, after: HWND_TOP, flags, since: client }, Check::Nothing);
            // 子の枠と中を描き直す列は、前の画素を運んで描き直す所を求める ([`Check::Resize`])。
            let paints = match alone {
                Some(parent) => crate::child::shift::shown::repaints_child(ctx.dll(), hwnd, parent, (now, target))?,
                None => shown,
            };
            let check = if paints { Check::Resize(hwnd) } else { Check::CalcSize(hwnd) };
            let calculate = sending(hwnd, WM_NCCALCSIZE, Param::Value(1), Param::CalcSize { hwnd, after: HWND_TOP, flags: calc }, check);
            if let Some(parent) = alone {
                crate::child::shift::shown::resized(ctx.dll(), (hwnd, parent), (now, target), [calculate, after])?
            } else {
                let mut steps = vec![calculate];
                if shown && crate::child::shift::shown::deferred(ctx.dll(), hwnd) {
                    steps.push(Step::Effect(Effect::Postponed(hwnd)));
                } else if shown {
                    steps.extend(crate::reshape::repaint(hwnd, row));
                }
                // メニューの行の数が変われば、左上が同じでもクライアントの原点は動く (Windows 実機 guest/formbar.golden)。
                steps.push(after);
                steps
            }
        }
    };
    // SWP_NOACTIVATE の無い子は WM_WINDOWPOSCHANGED の前に WM_CHILDACTIVATE を受ける。旗 0 の HWND_TOP は並びの上へも出る
    // (guest/sheetpage.golden)、SWP_NOZORDER は並びを保つ (guest/rebar.golden の foreign)。
    if child && (u32::from_le_bytes(*flags) == 0 || activates(*flags)) {
        let at = steps.iter().position(|step| matches!(step, Step::Send(send) if send.message == WM_WINDOWPOSCHANGED)).absent(Absent::NotFound, steps.len());
        let tail = steps.split_off(at);
        let raise = (u32::from_le_bytes(*flags) == 0).then_some(Step::Effect(Effect::Reorder { hwnd, slot: crate::child::arrange::Slot::Top }));
        steps.push(sending(hwnd, WM_CHILDACTIVATE, Param::Value(0), Param::Value(0), Check::Nothing));
        steps.extend(raise.into_iter().chain(tail));
    }
    // メニューの行のあるウィンドウは、位置だけの変化でも行を描き直す WM_UAHINITMENU を送る (Windows 実機 guest/formmenu.golden の moved)。
    if row {
        steps.push(crate::menu::init::init_step(hwnd));
    }
    if !child {
        steps.push(Step::AskIcons(hwnd));
    }
    if crate::family::holds_focus(ctx.dll(), hwnd) {
        steps.push(Step::Succeed);
    }
    Ok(steps)
}

/// 並びを保って前面にする (SWP_NOZORDER で SWP_NOACTIVATE が無い) 置き方か。
///
/// # 契約
/// - 後: 旗に SWP_NOZORDER があり SWP_NOACTIVATE が無ければ真 @test(sake::guests rebar::the_default_host_matches_windows)
const fn activates(flags: [u8; 4]) -> bool {
    let flags = u32::from_le_bytes(flags);
    flags & SWP_NOZORDER != 0 && flags & SWP_NOACTIVATE == 0
}
