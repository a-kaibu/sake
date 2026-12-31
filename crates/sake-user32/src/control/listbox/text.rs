//! 一覧の項目のメッセージ (LB_*)。

use sake::end::End;
use sake::guest::Va;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state};
use sake_user32_core::listbox::Key;

use super::{LB_ERR, change, refit, rows, run, standard};
use crate::control::paint::repaint_steps;
use crate::derived::list::{Note, note_step};
use crate::seq::Step;
use crate::{Hwnd, User};

/// LB_ADDSTRING。
const LB_ADDSTRING: u32 = 0x0180;
/// LB_INSERTSTRING。
const LB_INSERTSTRING: u32 = 0x0181;
/// LB_DELETESTRING。
const LB_DELETESTRING: u32 = 0x0182;
/// LB_RESETCONTENT。
const LB_RESETCONTENT: u32 = 0x0184;
/// LB_SETCURSEL。
const LB_SETCURSEL: u32 = 0x0186;
/// LB_GETCURSEL。
const LB_GETCURSEL: u32 = 0x0188;
/// LB_GETTEXT。
const LB_GETTEXT: u32 = 0x0189;
/// LB_GETTEXTLEN。
const LB_GETTEXTLEN: u32 = 0x018A;
/// LB_GETCOUNT。
const LB_GETCOUNT: u32 = 0x018B;
/// LB_GETTOPINDEX。
const LB_GETTOPINDEX: u32 = 0x018E;
/// LB_GETITEMRECT。
const LB_GETITEMRECT: u32 = 0x0198;
/// LB_GETITEMDATA。
const LB_GETITEMDATA: u32 = 0x0199;
/// LB_SETITEMDATA。
const LB_SETITEMDATA: u32 = 0x019A;
/// LB_GETITEMHEIGHT。
const LB_GETITEMHEIGHT: u32 = 0x01A1;

/// 数 `count` の 32 ビット。
///
/// # 契約
/// - 拒む: 収まらなければ内部の不変条件の違反
/// - 後: 同じ数 @test(sake::guests listplain::the_default_host_matches_windows)
fn word(count: usize) -> Result<u32, End> {
    u32::try_from(count).map_err(|_| state("一覧の項目の数"))
}

/// 無い番号の答え (ERROR_INVALID_INDEX と LB_ERR)。
///
/// # 契約
/// - 後: 最後のエラーを替えて LB_ERR @test(sake::guests listplain::the_default_host_matches_windows)
fn missing(ctx: &mut Ctx<'_, '_, User>) -> Result<Option<Reply>, End> {
    ctx.fail(WinError::INVALID_INDEX, LB_ERR).map(Some)
}

/// 項目を問い、替えるメッセージの答え。他のメッセージは `None`。
///
/// # 契約
/// - 拒む: 読み書きできない番地、測っていない形なら `End`
/// - 後: guest/listplain.golden の答え @test(sake::guests listplain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を替えた後で止まる
pub(super) fn message(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (message, wparam, lparam): (u32, u32, u32)) -> Result<Option<Reply>, End> {
    let index = usize::try_from(wparam).map_err(|_| state("一覧の番号"))?;
    let answer = |value| Ok(Some(Reply::Return(value)));
    match message {
        LB_ADDSTRING => add(ctx, hwnd, None, lparam).map(Some),
        LB_INSERTSTRING => add(ctx, hwnd, (wparam != LB_ERR).then_some(index), lparam).map(Some),
        LB_DELETESTRING => delete(ctx, hwnd, index),
        LB_RESETCONTENT => {
            let held = !standard(ctx.dll(), hwnd)?.list.items().is_empty();
            change(ctx.dll_mut(), hwnd, sake_user32_core::listbox::Standard::reset)?;
            let steps = refit(ctx, hwnd)?;
            if held {
                ctx.set_last_error(WinError::SUCCESS)?;
            }
            run(ctx, steps, 0).map(Some)
        }
        LB_GETCOUNT => answer(word(standard(ctx.dll(), hwnd)?.list.items().len())?),
        LB_GETCURSEL => answer(match standard(ctx.dll(), hwnd)?.list.selected() {
            Some(at) => word(at)?,
            None => LB_ERR,
        }),
        LB_GETTOPINDEX => answer(word(standard(ctx.dll(), hwnd)?.list.top())?),
        LB_GETTEXTLEN => match standard(ctx.dll(), hwnd)?.list.items().get(index) {
            Some(item) => answer(word(item.text.len())?),
            None => missing(ctx),
        },
        LB_GETTEXT => {
            let Some(mut bytes) = standard(ctx.dll(), hwnd)?.list.items().get(index).map(|item| item.text.clone()) else { return missing(ctx) };
            let length = word(bytes.len())?;
            bytes.push(0);
            write(ctx, lparam, &bytes, length).map(Some)
        }
        LB_GETITEMDATA => match standard(ctx.dll(), hwnd)?.list.items().get(index) {
            Some(item) => answer(item.data),
            None => missing(ctx),
        },
        LB_SETITEMDATA => {
            if change(ctx.dll_mut(), hwnd, |found| found.list.set_data(index, lparam))? { answer(1) } else { missing(ctx) }
        }
        LB_GETITEMHEIGHT => answer(standard(ctx.dll(), hwnd)?.height),
        LB_GETITEMRECT => {
            let found = standard(ctx.dll(), hwnd)?;
            let (top, height, count) = (found.list.top(), found.height, found.list.items().len());
            let width = ctx.dll().window(hwnd.0).ok_or(state("一覧のウィンドウが無い"))?.client().size().0;
            let rect = sake_user32_core::listbox::item_rect(index, top, sake_geom::Size { width, height }).filter(|_| index == 0 || index < count);
            let Some(rect) = rect else { return missing(ctx) };
            write(ctx, lparam, &rect.bytes(), 1).map(Some)
        }
        LB_SETCURSEL => select(ctx, hwnd, (wparam != LB_ERR).then_some(index)).map(Some),
        _ => Ok(None),
    }
}

/// 中身 `bytes` をゲストの番地 `to` に書いて `value` を返す。
///
/// # 契約
/// - 拒む: 台帳の外のページなら `End`
/// - 後: 書いて `value`。書けなければ access violation @test(sake::guests listplain::the_default_host_matches_windows)
fn write(ctx: &mut Ctx<'_, '_, User>, to: u32, bytes: &[u8], value: u32) -> Result<Reply, End> {
    Ok(match ctx.write_or_raise(Va::new(to), bytes)? {
        Ok(()) => Reply::Return(value),
        Err(reply) => reply,
    })
}

/// 文字 `text` の項目を番号 `at` (`None` は終わり) に足す。
///
/// # 契約
/// - 拒む: 読めない番地、長すぎる文字なら `End`
/// - 後: 足して番号を返す。番号が数を超えれば ERROR_INVALID_INDEX と LB_ERR @test(sake::guests listplain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 足した後で止まる
fn add(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, at: Option<usize>, text: u32) -> Result<Reply, End> {
    let bytes = match crate::control::messages::control_text(ctx, super::API, text)? {
        Ok(bytes) => bytes,
        Err(reply) => return Ok(reply),
    };
    let visible = rows(ctx.dll(), hwnd)?;
    let placed = change(ctx.dll_mut(), hwnd, |found| found.list.insert(at, bytes).map(|at| (at, found.added(visible))))?;
    let Some((at, clears)) = placed else { return ctx.fail(WinError::INVALID_INDEX, LB_ERR) };
    let steps = refit(ctx, hwnd)?;
    if clears {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    run(ctx, steps, word(at)?)
}

/// 番号 `index` の項目を消す。
///
/// # 契約
/// - 拒む: 枠を変えられなければ `End`
/// - 後: 残りの数。残れば親に WM_DELETEITEM。無い番号は ERROR_INVALID_INDEX と LB_ERR @test(sake::guests listplain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 消した後で止まる
fn delete(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, index: usize) -> Result<Option<Reply>, End> {
    let visible = rows(ctx.dll(), hwnd)?;
    let data = standard(ctx.dll(), hwnd)?.list.items().get(index).map(|item| item.data);
    let Some(left) = change(ctx.dll_mut(), hwnd, |found| found.list.delete(index, visible))? else { return missing(ctx) };
    let mut steps = Vec::new();
    if left > 0 {
        let data = data.ok_or(state("消した項目のデータ"))?;
        steps.push(note_step(ctx.dll(), Note::Removed { list: hwnd, item: word(index)?, data })?);
    }
    steps.extend(refit(ctx, hwnd)?);
    steps.push(Step::Succeed);
    run(ctx, steps, word(left)?).map(Some)
}

/// 項目 `chosen` を選ぶ (LB_SETCURSEL)。
///
/// # 契約
/// - 拒む: 描き直せなければ `End`
/// - 後: 選んで番号を返し、最後のエラーは 0。無い番号は LB_ERR で変えない。`None` は選びを無くして LB_ERR @test(sake::guests listplain::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 選んだ後で止まる
fn select(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, chosen: Option<usize>) -> Result<Reply, End> {
    let visible = rows(ctx.dll(), hwnd)?;
    if !change(ctx.dll_mut(), hwnd, |found| found.list.select(chosen, visible))? {
        return Ok(Reply::Return(LB_ERR));
    }
    let steps = repaint_steps(ctx.dll(), hwnd)?;
    ctx.set_last_error(WinError::SUCCESS)?;
    let value = match chosen {
        Some(at) => word(at)?,
        None => LB_ERR,
    };
    run(ctx, steps, value)
}

/// キー `key` の移る先が今の選びと違えば選んで真。
///
/// # 契約
/// - 拒む: 一覧でないウィンドウは内部の不変条件の違反
/// - 後: 選びが変われば真 @test(sake::guests listplain::the_default_host_matches_windows)
pub(super) fn pressed_key(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, key: Key) -> Result<bool, End> {
    let visible = rows(ctx.dll(), hwnd)?;
    change(ctx.dll_mut(), hwnd, |found| {
        let to = found.list.moved(key, visible);
        to.is_some() && to != found.list.selected() && found.list.select(to, visible)
    })
}
