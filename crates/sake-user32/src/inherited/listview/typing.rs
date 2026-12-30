//! 打った字で項目を探す入力 ([`super`])。決まりは [`sake_user32_core::listview::search`]。

use sake_user32_core::listview::rows::wide_bytes;
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::args::Hwnd;
use sake::win::ctx::Ctx;
use sake::win::kernel32::codepage::{self, cp932::Invalid};
use sake_save::Save;
use sake_user32_core::listview as model;
use sake_user32_core::listview::keys::{self, Listing};
use sake_user32_core::listview::scroll::View;
use sake_user32_core::listview::search::{self, Outcome, Typed};

use super::act::Act;
use super::keyboard::{held, steps_of};
use sake_user32_core::listview::notice::{Ask, Note};
use super::{API, WM_NOTIFY, notify, state_of, text, then, view::viewed};
use crate::cases::User32Case;
use crate::seq::{self, Check, Param, Send, Step};
use crate::{Encoding, User};

/// 親に文字を問う入れ物の大きさ (単位の数。実機の cchTextMax)。
const ROOM: u32 = 0x104;

/// 打った字で項目を探す段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Typing {
    /// LVN_INCREMENTALSEARCH の答え (lvfi.lParam) を受けた。
    Replied {
        /// 打った字の入れ物。
        typed: u32,
        /// 項目の数え始めの位置と項目の段の高さ。
        height: u32,
    },
    /// 探す順の `rank` 番目から項目を見る。
    Look {
        rank: u32,
        focus: u32,
        height: u32,
        /// 親に文字を問う入れ物 (まだ無ければ 0)。
        buffer: u32,
    },
    /// 親の答えた文字を見る。
    Answered {
        rank: u32,
        focus: u32,
        height: u32,
        buffer: u32,
    },
}

/// WM_CHAR: Ctrl と空白の後は文字を受け流して TRUE。フォーカスの無い一覧は何もしない。他は打った字で項目を探すか、空白の動きをする。
///
/// # 契約
/// - 拒む: 一覧が無いか、入れ物を取れなければ `End`
/// - 後: 知らせと選びの段 @test(sake::guests listtype::the_default_host_matches_windows) @test(sake::guests listkeys::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 打った字を覚えた後で止まる
pub(super) fn typed(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, character: u32) -> Result<Reply, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    if let Some(left) = list.swallow.taken() {
        list.swallow = left;
        return Ok(Reply::Return(sake::win::api::TRUE));
    }
    if model::next(&list.states(), None, model::FOCUSED).is_none() {
        return Ok(Reply::Return(0));
    }
    let wide = list.wide_window;
    let unit = unit_of(ctx, character, wide)?;
    let thread = ctx.at().thread;
    let time = ctx.dll().queues.get(&thread).map(|queue| queue.last.time).ok_or(sake::win::state("スレッドの列が無い"))?;
    let control = held(ctx).control;
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let outcome = list.search.typed(Typed { unit, time, double_click: crate::retrieve::DOUBLE_CLICK_TIME, control });
    match outcome {
        Outcome::Nothing => Ok(Reply::Return(0)),
        Outcome::Space => {
            let states = list.states();
            let pressed = keys::typed_space(Listing { states: &states, mark: list.mark, single: list.single, view: View::default() }, control);
            let steps = steps_of(list, hwnd, pressed);
            seq::answering(ctx, steps, 0)
        }
        Outcome::Search(query) => {
            let height = super::view::height_of(ctx.dll(), hwnd)?;
            let encoding = if state_of(ctx.dll_mut(), hwnd)?.unicode { Encoding::Wide } else { Encoding::Ansi };
            let typed = lent_text(ctx, &query.typed, encoding)?;
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let steps = vec![notify(list, hwnd, Note::Searching(typed), Check::ListText), then(hwnd, Act::Typing(Typing::Replied { typed, height }))];
            seq::answering(ctx, steps, 0)
        }
    }
}

/// WM_CHAR の wParam の字。A で作った一覧は既定の ANSI コードページのバイト。
fn unit_of(ctx: &Ctx<'_, '_, User>, character: u32, wide: bool) -> Result<u16, End> {
    if wide {
        return u16::try_from(character).map_err(|_| unsupported(API, User32Case::ListItemForm));
    }
    let byte = u8::try_from(character).map_err(|_| unsupported(API, User32Case::ListItemForm))?;
    let units = codepage::widen(&[byte], ctx.core().code_page, Invalid::Replace).ok_or(sake::win::state("置き換える変換の失敗"))?;
    units.first().copied().ok_or(unsupported(API, User32Case::ListItemForm))
}

/// `units` と終わりの NUL を、`encoding` の形でゲストのヒープに置いた番地。
fn lent_text(ctx: &mut Ctx<'_, '_, User>, units: &[u16], encoding: Encoding) -> Result<u32, End> {
    let mut bytes = match encoding {
        Encoding::Ansi => codepage::ansi(units, ctx.core().code_page).ok_or(unsupported(API, User32Case::TitleNotAnsi))?,
        Encoding::Wide => units.iter().flat_map(|unit| unit.to_le_bytes()).collect(),
    };
    bytes.extend_from_slice(&[0, 0]);
    let size = u32::try_from(bytes.len()).map_err(|_| unsupported(API, User32Case::ListItemForm))?;
    let at = ctx.heap_alloc_zeroed(size)?.ok_or(unsupported(API, User32Case::ListItemForm))?;
    abi::write_bytes(ctx.core().process, ctx.env(), Va::new(at), &bytes).or_unsupported(API, User32Case::UnreadableWritableMemory)?;
    Ok(at)
}

/// 貸した入れ物を返す (0 は無い)。
fn give_back(ctx: &mut Ctx<'_, '_, User>, at: u32) -> Result<(), End> {
    if at != 0 && !ctx.heap_free(at) {
        return Err(sake::win::state("貸した入れ物を返せない"));
    }
    Ok(())
}

/// 項目 `item` を選ぶ段。
fn chosen(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, item: u32, height: u32) -> Result<Vec<Step>, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let view = viewed(list, height);
    let states = list.states();
    let pressed = search::go(Listing { states: &states, mark: list.mark, single: list.single, view }, item);
    Ok(steps_of(list, hwnd, pressed))
}

/// 探す段を一つ進める。
pub(super) fn act(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, step: Typing, answer: u32) -> Result<Vec<Step>, End> {
    match step {
        Typing::Replied { typed, height } => {
            give_back(ctx, typed)?;
            let list = state_of(ctx.dll_mut(), hwnd)?;
            // lvfi.lParam が -1 なら一覧が探す。他は親の答えた項目で、項目の番号でなければ見つからない。
            match (answer, model::next(&list.states(), None, model::FOCUSED)) {
                (u32::MAX, Some(focus)) => Ok(vec![then(hwnd, Act::Typing(Typing::Look { rank: 0, focus, height, buffer: 0 }))]),
                (item, _) if item < list.count()? => chosen(ctx, hwnd, item, height),
                _ => Ok(Vec::new()),
            }
        }
        Typing::Look { rank, focus, height, buffer } => look(ctx, hwnd, (rank, focus, height), buffer),
        Typing::Answered { rank, focus, height, buffer } => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let encoding = if list.unicode { Encoding::Wide } else { Encoding::Ansi };
            let query = list.search.query();
            let item = search::order(search::From { count: list.count()?, focus }, query.after).get(sake::guest::host_len(rank)).copied();
            let Ok(held) = text::read(ctx, answer, encoding)? else {
                return Err(unsupported(API, User32Case::UnreadableWritableMemory));
            };
            match item {
                Some(item) if search::starts(&held, &query.needle) => {
                    give_back(ctx, buffer)?;
                    chosen(ctx, hwnd, item, height)
                }
                _ => look(ctx, hwnd, (rank.saturating_add(1), focus, height), buffer),
            }
        }
    }
}

/// 探す順の `rank` 番目から、文字を持つ項目を比べ、持たない項目は親に問う。
fn look(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (rank, focus, height): (u32, u32, u32), buffer: u32) -> Result<Vec<Step>, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let query = list.search.query();
    let order = search::order(search::From { count: list.count()?, focus }, query.after);
    let (parent, id, unicode) = (Hwnd(list.parent), list.id, list.unicode);
    for (rank, &item) in (0u32..).zip(&order).skip(sake::guest::host_len(rank)) {
        match list.row(item).and_then(|row| row.cell(0)) {
            Some(held) if search::starts(held, &query.needle) => {
                give_back(ctx, buffer)?;
                return chosen(ctx, hwnd, item, height);
            }
            Some(_) => {}
            None => {
                let buffer = if buffer == 0 {
                    let size = if unicode { wide_bytes(ROOM).ok_or(unsupported(API, User32Case::ListItemForm))? } else { ROOM };
                    ctx.heap_alloc_zeroed(size)?.ok_or(unsupported(API, User32Case::ListItemForm))?
                } else {
                    buffer
                };
                let ask = Ask { item, subitem: 0, buffer, room: ROOM };
                let send = Step::Send(Send { hwnd: parent, message: WM_NOTIFY, wparam: Param::Value(id), lparam: Param::ListAsk { list: hwnd, ask }, check: Check::ListText });
                return Ok(vec![send, then(hwnd, Act::Typing(Typing::Answered { rank, focus, height, buffer }))]);
            }
        }
    }
    give_back(ctx, buffer)?;
    Ok(Vec::new())
}
