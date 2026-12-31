//! 一覧のマウスとキーとフォーカス。
//!
//! クライアントの左ボタンは押した行を選び、項目を押して離すと LBN_SELCHANGE (同じ項目でも。項目の無い所は知らせない)、二度押しは選びを替えずに LBN_DBLCLK。キーと打った字は、選びが
//! 変わったときだけ LBN_SELCHANGE。フォーカスの出入りは描き直して LBN_SETFOCUS・LBN_KILLFOCUS (guest/listplain.golden)。

use sake::end::End;
use sake::win::ctx::Ctx;
use sake::win::{Reply, state};
use sake_user32_core::listbox::{Key, Line, Press};
use sake_user32_core::control::Hold;

use super::{change, light, rows, run, standard, text};
use crate::control::paint::repaint_steps;
use crate::control::button::WM_LBUTTONDBLCLK;
use crate::derived::view::command;
use crate::seq::{Effect, Step};
use crate::{Hwnd, User};

/// LBN_SELCHANGE。
const LBN_SELCHANGE: u32 = 1;
/// LBN_DBLCLK。
const LBN_DBLCLK: u32 = 2;
/// LBN_SETFOCUS。
const LBN_SETFOCUS: u32 = 4;
/// LBN_KILLFOCUS。
const LBN_KILLFOCUS: u32 = 5;

/// 押した所 `lparam` の行の項目を選ぶ。行に項目が無ければ偽。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: 項目があれば選んで真 @test(sake::guests listplain::the_default_host_matches_windows)
fn point(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, lparam: u32) -> Result<bool, End> {
    let visible = rows(ctx.dll(), hwnd)?;
    let y = sake_user32_core::listbox::point_row(lparam);
    let found = standard(ctx.dll(), hwnd)?;
    let Some(at) = y.and_then(|y| found.list.at(y, Line(found.height))) else { return Ok(false) };
    light(ctx, hwnd)?;
    change(ctx.dll_mut(), hwnd, |found| found.list.select(Some(at), visible))
}

/// 描き直して、親に知らせ `code` を送る (`None` は送らない) 段。
///
/// # 契約
/// - 拒む: 子でない一覧は内部の不変条件の違反
/// - 後: 描き直す段と知らせの段 @test(sake::guests listplain::the_default_host_matches_windows)
fn told(ctx: &Ctx<'_, '_, User>, hwnd: Hwnd, code: Option<u32>) -> Result<Vec<Step>, End> {
    let mut steps = repaint_steps(ctx.dll(), hwnd)?;
    if let Some(code) = code {
        steps.push(command(ctx.dll(), hwnd, code)?);
    }
    Ok(steps)
}

/// 入力のメッセージの答え。他のメッセージは `None`。
///
/// # 契約
/// - 拒む: 描き直せなければ `End`
/// - 後: このファイルの頭の規則 @test(sake::guests listplain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 選びを替えた後で止まる
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (message, wparam, lparam): (u32, u32, u32)) -> Result<Option<Reply>, End> {
    let press = standard(ctx.dll(), hwnd)?.press;
    let steps = match message {
        crate::input::WM_LBUTTONDOWN => {
            let chosen = point(ctx, hwnd, lparam)?;
            change(ctx.dll_mut(), hwnd, |found| found.press = if chosen { Press::Hit } else { Press::Missed })?;
            let mut steps = vec![Step::Effect(Effect::Capture { hwnd, hold: Hold::Mouse }), Step::Focus(hwnd)];
            if chosen {
                steps.extend(repaint_steps(ctx.dll(), hwnd)?);
            }
            steps
        }
        // 二度押しは選びを替えず、知らせるだけ (選びは前の WM_LBUTTONDOWN が済ませている)。
        WM_LBUTTONDBLCLK => vec![command(ctx.dll(), hwnd, LBN_DBLCLK)?],
        crate::input::WM_MOUSEMOVE if press != Press::Up => {
            if point(ctx, hwnd, lparam)? {
                change(ctx.dll_mut(), hwnd, |found| found.press = Press::Hit)?;
                repaint_steps(ctx.dll(), hwnd)?
            } else {
                Vec::new()
            }
        }
        crate::input::WM_LBUTTONUP if press != Press::Up => {
            change(ctx.dll_mut(), hwnd, |found| found.press = Press::Up)?;
            let mut steps = vec![Step::Effect(Effect::Release(hwnd))];
            if press == Press::Hit {
                steps.push(command(ctx.dll(), hwnd, LBN_SELCHANGE)?);
            }
            steps
        }
        crate::input::WM_MOUSEMOVE | crate::input::WM_LBUTTONUP | crate::input::WM_KEYUP | crate::control::button::WM_CAPTURECHANGED => Vec::new(),
        crate::input::WM_KEYDOWN => match Key::from_vk(wparam) {
            Some(key) => {
                if text::pressed_key(ctx, hwnd, key)? { told(ctx, hwnd, Some(LBN_SELCHANGE))? } else { Vec::new() }
            }
            None => Vec::new(),
        },
        crate::input::api::WM_CHAR => {
            let typed = u8::try_from(wparam).map_err(|_| state("一覧に打った字"))?;
            let visible = rows(ctx.dll(), hwnd)?;
            let moved = change(ctx.dll_mut(), hwnd, |found| {
                let to = found.list.found(typed);
                to.is_some() && to != found.list.selected() && found.list.select(to, visible)
            })?;
            if moved {
                light(ctx, hwnd)?;
            }
            if moved { told(ctx, hwnd, Some(LBN_SELCHANGE))? } else { Vec::new() }
        }
        crate::seq::WM_SETFOCUS => {
            light(ctx, hwnd)?;
            told(ctx, hwnd, Some(LBN_SETFOCUS))?
        }
        crate::seq::WM_KILLFOCUS => {
            change(ctx.dll_mut(), hwnd, sake_user32_core::listbox::Standard::douse)?;
            told(ctx, hwnd, Some(LBN_KILLFOCUS))?
        }
        _ => return Ok(None),
    };
    run(ctx, steps, 0).map(Some)
}
