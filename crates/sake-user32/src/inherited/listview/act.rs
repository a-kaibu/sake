//! 親の答えを待って進める段 ([`super`])。

use sake_user32_core::listview::state::ListView;
use crate::User;
use crate::cases::User32Case;
use crate::Encoding;
use crate::seq::Check;
use crate::seq::Step;
use sake::end::End;
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake_user32_core::listview as model;
use sake_user32_core::listview::act::{Act, Stuck, Table, Todo, advance};
use sake_user32_core::listview::edits;
use sake_user32_core::listview::keyboard::Keyed;
use sake_user32_core::listview::notice::Note;
use super::{API, LVIF_IMAGE, LVIF_TEXT, WS_VISIBLE, items::cell_at, cells, fetch, header, view::height_of, notify, keyboard::pressed_key, state::state_of, then, notify_from_header};
use sake_user32_core::listview::items_face::Cell;
use sake_user32_core::listview::repaint::{self, Stale};
use sake_user32_core::invalidate::Change;

/// 親の答え `answer` を受けて段 `act` を行い、続きの段を返す。
///
/// # 契約
/// - 拒む: 一覧が無いか、ゲストのメモリを読み書きできなければ `End`
/// - 後: 状態を変えて、続きの知らせの段 @test(sake::guests listview::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 状態を変えた後で止まる
#[flux_rs::spec(fn(&mut Ctx<User>, Hwnd, Act, u32) -> Result<Vec<Step>, End>)]
pub(crate) fn act(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, act: Act, answer: u32) -> Result<Vec<Step>, End> {
    // 親が知らせの中で一覧を壊した後の段は、何もしない。
    if !ctx.dll().inherited.contains_key(&hwnd) {
        return Ok(Vec::new());
    }
    let height = height_of(ctx.dll(), hwnd)?;
    Ok(match act {
        Act::Edit { item, mask, subitem, text, param, image, wide } => {
            if subitem == 0 && answer != 0 {
                return Ok(vec![Step::Finish(0)]);
            }
            let cell = if mask & LVIF_TEXT != 0 {
                match cell_at(ctx, text, encoding_of(wide))? {
                    Ok(cell) => edits::Cell::Set(cell),
                    Err(_) => return Err(unsupported(API, User32Case::UnreadableWritableMemory)),
                }
            } else {
                edits::Cell::Keep
            };
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let changed = edits::apply(&mut list.rows, edits::Edit { item, mask, subitem, cell, param, image });
            if mask & (LVIF_TEXT | LVIF_IMAGE) != 0 {
                stale(ctx, hwnd, Stale::Cell(Cell { item, column: subitem }))?;
            }
            let list = state_of(ctx.dll_mut(), hwnd)?;
            changed.map(|changed| notify(list, hwnd, Note::Edited { item, after: true, changed }, Check::Nothing)).into_iter().collect()
        }
        Act::Copy { buffer, room, wanted, wide, lent } => vec![Step::Finish(fetch::deliver(ctx, hwnd, answer, (buffer, room, wanted, wide, lent))?)],
        Act::Cell { item, column, lent } => cells::draw(ctx, hwnd, answer, Cell { item, column }, lent)?,
        Act::Lay(buffer) => header::placing::moved(ctx, hwnd, buffer)?,
        Act::DrawHeader(head) => header::draw(ctx, Hwnd(head))?,
        Act::Pressed { vk, held } => pressed_key(state_of(ctx.dll_mut(), hwnd)?, hwnd, Keyed { vk, held, taken: answer != 0, height }),
        // 親がフォーカスを手放すのを拒んで移らなかった項目は、見えるようにしない。
        Act::Show(item) => {
            let visible = ctx.dll().window(hwnd.0).is_some_and(|window| window.style & WS_VISIBLE != 0);
            let list = state_of(ctx.dll_mut(), hwnd)?;
            if list.row(item).is_some_and(|row| row.state & model::FOCUSED != 0) {
                let top = list.view(height).shown(item);
                // 画面に出した一覧の送りの描き直しは測っていない。
                if visible && top != list.view(height).top {
                    return Err(unsupported(API, User32Case::VisibleControlRepaint));
                }
                list.top = Some(top);
            }
            Vec::new()
        }
        Act::Press(step) => super::press::act(ctx, hwnd, step, answer)?,
        Act::Typing(step) => super::typing::act(ctx, hwnd, step, answer)?,
        Act::Resize { .. } | Act::Start { .. } | Act::Asked { .. } | Act::Released { .. } | Act::Commit { .. } | Act::DeleteAll | Act::Cleared | Act::DropLast | Act::Remove(_) | Act::Inserted(_) | Act::Clear | Act::Release { .. } | Act::Unfocus { .. } | Act::Follow(_) | Act::Format => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let before = list.states();
            let table = Table { rows: &mut list.rows, mark: &mut list.mark, top: &mut list.top, columns: &mut list.columns, unicode: &mut list.unicode, single: list.single, head: list.head };
            let todos = match advance(table, act, answer) {
                Some(Ok(todos)) => todos,
                Some(Err(Stuck::Case(case))) => return Err(unsupported(API, case)),
                Some(Err(Stuck::State(why))) => return Err(sake::win::state(why)),
                None => return Err(sake::win::state("状態だけで決まらない段")),
            };
            let after = list.states();
            for part in repaint::changed(&before, &after) {
                stale(ctx, hwnd, part)?;
            }
            steps(state_of(ctx.dll_mut(), hwnd)?, hwnd, todos)
        }
    })
}

/// 画面に出した一覧の古くなった所の描き直しを、消去と共に求める。
///
/// # 契約
/// - 拒む: 一覧が無ければ `End`
/// - 後: 見えない一覧とクライアントに見えない所は変えず、他はその長方形を更新の領域に足す @test(sake::guests listshow::the_default_host_matches_windows)
/// - 失敗: 何も変えない
pub(super) fn stale(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, part: Stale) -> Result<(), End> {
    let (width, height) = ctx.dll().window(hwnd.0).ok_or(sake::win::state("一覧のウィンドウが無い"))?.client().size();
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let Some(area) = list.stale_area(sake_geom::Size { width, height }, part) else { return Ok(()) };
    crate::validate::change(ctx, hwnd, &[area], Change::Add { erase: true })
}

/// core の続きを、送る段にする。
pub(super) fn steps(list: &ListView, hwnd: Hwnd, todos: Vec<Todo>) -> Vec<Step> {
    let mut out = Vec::new();
    for todo in todos {
        out.push(match todo {
            Todo::Notify { note: Note::Heading { code, item, width, .. }, answer } => notify_from_header(list, hwnd, code, item, width, check_of(answer)),
            Todo::Notify { note, answer } => notify(list, hwnd, note, check_of(answer)),
            Todo::Then(act) => then(hwnd, act),
            Todo::Finish(value) => Step::Finish(value),
        });
    }
    out
}

const fn check_of(answer: bool) -> Check {
    if answer { Check::Answer } else { Check::Nothing }
}

/// UTF-16 の呼び方か ANSI の呼び方か。
const fn encoding_of(wide: bool) -> Encoding {
    if wide { Encoding::Wide } else { Encoding::Ansi }
}
