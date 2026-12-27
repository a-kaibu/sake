//! DefDlgProc の DM_GETDEFID と DM_SETDEFID (Windows 実機 guest/dlgdefid.golden)。
//!
//! 既定の番号は、子のダイアログ (DS_CONTROL) へ送っても、一番外のダイアログのものを読み書きする。DM_SETDEFID は、送り先の直の子の
//! うち番号のもの (移す先) に符号を聞き、番号が今と違えば、今の番号のコントロール (元) に符号を聞き、どちらかが押しボタンなら
//! 一番外のダイアログの並びを移す先 (無ければ初め) から一周して既定の押しボタンを既定でなくし、移す先が押しボタンなら既定にする。そうでなければ元に
//! もう一度符号を聞き、既定でない押しボタンなら既定に戻す。

use crate::seq::Words;
use sake::end::End;
use sake::win::api::TRUE;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;

use super::DM_GETDEFID;
use super::items::Hidden;
use super::navigate::{Act, ask, follow};
use super::super::control::WM_GETDLGCODE;
use super::super::control::button::BM_SETSTYLE;
use super::super::seq::{self, Done, Step};
use super::super::{Family, Hwnd, Role, User};

/// DLGC_DEFPUSHBUTTON と DLGC_UNDEFPUSHBUTTON。
const PUSH: u32 = 0x0030;
/// DLGC_UNDEFPUSHBUTTON。
const DLGC_UNDEFPUSHBUTTON: u32 = 0x0020;
/// BS_DEFPUSHBUTTON。
const DEFAULT: u32 = 1;
/// 止めたときの名前。
const API: &str = "DefDlgProcA";

/// `dialog` を中に持つ一番外のダイアログ (子のダイアログでなければ自身)。
pub(super) fn root(user: &User, dialog: Hwnd) -> Hwnd {
    let mut at = dialog;
    loop {
        let Some(Family::Child { parent, .. }) = user.window(at.0).map(|window| window.family) else { return at };
        if !user.window(parent.0).is_some_and(|window| matches!(window.role, Role::Dialog(_))) {
            return at;
        }
        at = parent;
    }
}

/// DM_SETDEFID を始める。
///
/// # 契約
/// - 拒む: 使えない WS_EX_CONTROLPARENT の子のあるダイアログなら `End`
/// - 後: モジュールの説明の段を始め、終われば TRUE @test(sake::guests dlgdefid::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 列を始めた後で止まる
pub(super) fn set(ctx: &mut Ctx<'_, '_, User>, dialog: Hwnd, id: u32) -> Result<Reply, End> {
    let steps = match super::child_by_id(ctx.dll(), dialog, id) {
        Some(to) => vec![ask(to, WM_GETDLGCODE, 0, 0), follow(Act::Retarget { dialog, to, id })],
        None => moved(ctx, dialog, id, None)?,
    };
    let thread = ctx.at().thread;
    seq::run(ctx, thread, steps, Done::Value(TRUE))
}

/// 移す先 `to` (符号 `code`) が分かった後の段。
///
/// # 契約
/// - 拒む: 使えない WS_EX_CONTROLPARENT の子のあるダイアログなら `End`
/// - 後: 番号が今と同じなら空。違えば番号を置き換えて、元があればその符号を聞き ([`walked`] へ)、無ければ [`walked`] の段
///   @test(sake::guests dlgdefid::the_default_host_matches_windows)
pub(super) fn moved(ctx: &mut Ctx<'_, '_, User>, dialog: Hwnd, id: u32, to: Option<(Hwnd, u32)>) -> Result<Vec<Step>, End> {
    let outer = root(ctx.dll(), dialog);
    let current = super::modal(ctx.dll(), outer).ok_or(state("ダイアログが無い"))?.def_id;
    // 番号が今と同じで移す先があれば、一周せず、既定でない押しボタンだけを一番外に番号を聞いてから既定にする
    // (guest/dlgdefid.golden の二度目の set)。移す先が無ければ、番号が同じでも元を一周して戻す。
    if let (true, Some((to, code))) = (current == id, to) {
        return Ok(if code & DLGC_UNDEFPUSHBUTTON == 0 {
            Vec::new()
        } else {
            vec![get_def_id(outer), Step::tell(to, Words { message: BM_SETSTYLE, wparam: DEFAULT, lparam: 1 })]
        });
    }
    // 元は隠れた親の中を探さない (そのボタンには元の符号を聞かない。guest/sheettabs.golden の numbered)。一周は中も問う。
    let (all, _) = super::items::listed(ctx.dll(), outer, API)?;
    let old = all.iter().copied().find(|child| current != 0 && matches!(ctx.dll().window(child.0).map(|window| window.family), Some(Family::Child { id, .. }) if id == current));
    super::modal_mut(ctx.dll_mut(), outer)?.def_id = id;
    let target = Target { outer, to: to.map(|(to, _)| to), push: to.is_some_and(|(_, code)| code & PUSH != 0) };
    match old {
        Some(old) => Ok(vec![ask(old, WM_GETDLGCODE, 0, 0), follow(Act::Walk { target, old })]),
        None => walked(ctx.dll(), target, None),
    }
}

/// DM_SETDEFID の移す先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Target {
    /// 一番外のダイアログ。
    #[save(1)]
    outer: Hwnd,
    /// 移す先のコントロール。
    #[save(2)]
    to: Option<Hwnd>,
    /// 移す先が押しボタンか。
    #[save(3)]
    push: bool,
}

/// 元 (コントロールと符号) `old` が分かった後の、一周と既定を当てる段。
///
/// # 契約
/// - 拒む: 使えない WS_EX_CONTROLPARENT の子のあるダイアログなら `End`
/// - 後: 移す先も元も押しボタンでなければ、元があれば一番外への DM_GETDEFID だけ、無ければ空。違えば、並びを移す先 (無ければ初め) から一周して既定の押しボタンを外し、移す先が
///   押しボタンなら既定にし、そうでなければ一番外に DM_GETDEFID を送ってから元の符号を聞いて [`restored`] へ @test(sake::guests dlgdefid::the_default_host_matches_windows)
pub(super) fn walked(user: &User, target: Target, old: Option<(Hwnd, u32)>) -> Result<Vec<Step>, End> {
    let found = old.is_some();
    let old = old.filter(|(_, code)| code & PUSH != 0).map(|(old, _)| old);
    if !target.push && old.is_none() {
        return Ok(if found { vec![get_def_id(target.outer)] } else { Vec::new() });
    }
    let (all, _) = super::items::collected(user, target.outer, API, Hidden::Descend)?;
    let first = target.to.and_then(|to| all.iter().position(|child| *child == to)).absent(Absent::NotFound, 0);
    let mut steps = Vec::new();
    for child in all.iter().skip(first).chain(all.iter().take(first)) {
        steps.extend([ask(*child, WM_GETDLGCODE, 0, 0), follow(Act::Strip(*child))]);
    }
    match (target.to, old) {
        (Some(to), _) if target.push => steps.push(Step::tell(to, Words { message: BM_SETSTYLE, wparam: DEFAULT, lparam: 1 })),
        (_, Some(old)) => steps.extend([get_def_id(target.outer), ask(old, WM_GETDLGCODE, 0, 0), follow(Act::Restore(old))]),
        (_, None) => {}
    }
    Ok(steps)
}

/// 一番外のダイアログ `outer` に今の番号を聞く段 (答えは使わない。手続きに届くことを実機に合わせる)。
///
/// # 契約
/// - 後: `outer` へ DM_GETDEFID @test(sake::guests dlgdefid::the_default_host_matches_windows)
const fn get_def_id(outer: Hwnd) -> Step {
    Step::tell(outer, Words { message: DM_GETDEFID, wparam: 0, lparam: 0 })
}

/// 元 `old` の符号 `code` を受けて、既定でない押しボタンなら既定に戻す段。
///
/// # 契約
/// - 後: DLGC_UNDEFPUSHBUTTON なら BM_SETSTYLE、他は空 @test(sake::guests dlgdefid::the_default_host_matches_windows)
pub(super) fn restored(old: Hwnd, code: u32) -> Vec<Step> {
    if code & DLGC_UNDEFPUSHBUTTON != 0 { vec![Step::tell(old, Words { message: BM_SETSTYLE, wparam: DEFAULT, lparam: 1 })] } else { Vec::new() }
}
