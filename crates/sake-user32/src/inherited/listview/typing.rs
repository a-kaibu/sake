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
use sake_user32_core::listview as model;
use sake_user32_core::listview::keyboard::{self, Cursor, Found, Replied, Scan, TooMany};
use sake_user32_core::listview::search::{Outcome, Typed};

use sake_user32_core::listview::act::{Act, Typing};
use super::act::steps;
use super::keyboard::held;
use sake_user32_core::listview::notice::{Ask, Note};
use super::{API, WM_NOTIFY, notify, state_of, text, then};
use crate::cases::User32Case;
use crate::seq::{self, Check, Param, Send, Step};
use crate::{Encoding, User};

/// 親に文字を問う入れ物の大きさ (単位の数。実機の cchTextMax)。
const ROOM: u32 = 0x104;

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
            let todos = keyboard::typed_space(list, control);
            let steps = steps(list, hwnd, todos);
            seq::answering(ctx, steps, 0)
        }
        Outcome::Search(query) => {
            let height = super::view::height_of(ctx.dll(), hwnd)?;
            let encoding = if state_of(ctx.dll_mut(), hwnd)?.unicode { Encoding::Wide } else { Encoding::Ansi };
            let typed = lent_text(ctx, &query.typed, encoding)?;
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let steps = vec![notify(list, hwnd, Note::Searching(typed), Check::ListText(0, true)), then(hwnd, Act::Typing(Typing::Replied { typed, height }))];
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
    let todos = keyboard::chosen(list, Found { item, height });
    Ok(steps(list, hwnd, todos))
}

/// 項目の数が 32 ビットを超えた。
const fn overflowed() -> End {
    sake::win::state("一覧の項目の数が 32 ビットを超えた")
}

/// 探す段を一つ進める。
pub(super) fn act(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, step: Typing, answer: u32) -> Result<Vec<Step>, End> {
    match step {
        Typing::Replied { typed, height } => {
            give_back(ctx, typed)?;
            let list = state_of(ctx.dll_mut(), hwnd)?;
            match keyboard::replied(list, answer).ok_or_else(overflowed)? {
                Replied::Search { focus } => Ok(vec![then(hwnd, Act::Typing(Typing::Look { rank: 0, focus, height, buffer: 0 }))]),
                Replied::Choose(item) => chosen(ctx, hwnd, item, height),
                Replied::Nothing => Ok(Vec::new()),
            }
        }
        Typing::Look { rank, focus, height, buffer } => look(ctx, hwnd, (Cursor { rank, focus }, height), buffer),
        Typing::Answered { rank, focus, height, buffer } => {
            let list = state_of(ctx.dll_mut(), hwnd)?;
            let encoding = if list.unicode { Encoding::Wide } else { Encoding::Ansi };
            let Ok(held) = text::read(ctx, answer, encoding)? else {
                return Err(unsupported(API, User32Case::UnreadableWritableMemory));
            };
            let list = state_of(ctx.dll_mut(), hwnd)?;
            match keyboard::matched(list, Cursor { rank, focus }, &held).map_err(|TooMany| overflowed())? {
                Some(item) => {
                    give_back(ctx, buffer)?;
                    chosen(ctx, hwnd, item, height)
                }
                None => look(ctx, hwnd, (Cursor { rank: rank.saturating_add(1), focus }, height), buffer),
            }
        }
    }
}

/// 探す順の `at` から、持つ文字を比べ、持たない項目は親に問う。
fn look(ctx: &mut Ctx<'_, '_, User>, hwnd: Hwnd, (at, height): (Cursor, u32), buffer: u32) -> Result<Vec<Step>, End> {
    let list = state_of(ctx.dll_mut(), hwnd)?;
    let (parent, id, unicode) = (Hwnd(list.parent), list.id, list.unicode);
    match keyboard::scan(list, at).ok_or_else(overflowed)? {
        Scan::Found(item) => {
            give_back(ctx, buffer)?;
            chosen(ctx, hwnd, item, height)
        }
        Scan::Ask { rank, item } => {
            let buffer = if buffer == 0 {
                let size = if unicode { wide_bytes(ROOM).ok_or(unsupported(API, User32Case::ListItemForm))? } else { ROOM };
                ctx.heap_alloc_zeroed(size)?.ok_or(unsupported(API, User32Case::ListItemForm))?
            } else {
                buffer
            };
            let ask = Ask { item, subitem: 0, buffer, room: ROOM, text: true, image: 0, number: 0 };
            let send = Step::Send(Send { hwnd: parent, message: WM_NOTIFY, wparam: Param::Value(id), lparam: Param::ListAsk { list: hwnd, ask }, check: Check::ListText(0, true) });
            Ok(vec![send, then(hwnd, Act::Typing(Typing::Answered { rank, focus: at.focus, height, buffer }))])
        }
        Scan::Missed => {
            give_back(ctx, buffer)?;
            Ok(Vec::new())
        }
    }
}
