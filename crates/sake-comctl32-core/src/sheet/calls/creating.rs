//! `CreatePropertySheetPage`・`CreatePropertySheetPageA`・`CreatePropertySheetPageW`。

use std::marker::PhantomData;
use sake_winapi::encoding::{Encoding, Letters};
use sake_save::Save;
use sake_winapi::alloc::Allocate;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{PAGE_HEAD, PSPCB_ADDREF, Pages, Request, SheetPage, Told, add, mismatched, notify};
use crate::cases::Comctl32Case;
use crate::sheet::{AT_CALLBACK, AT_FLAGS, Duties, Header, SMALLEST, acceptable, narrowed, text_fields};

/// 資源の番号の最大 (`IS_INTRESOURCE`)。
const LARGEST_NUMBER: u32 = 0xFFFF;

/// 作る途中の写し。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Making {
    /// ページの写し。
    copy: Vec<u8>,
    /// 写す文字列の欄の位置と、終わりの 0 までのバイト。
    texts: Vec<(u32, Vec<u8>)>,
    /// 壊すときに使う欄。
    duties: Duties,
}

/// 作る途中の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Creating {
    /// ブロックを頼んだ。
    Allocating(Making),
    /// `PSPCB_ADDREF` を呼んだ。値はページ。
    Added(u32),
}

/// PROPSHEETPAGE の写しのページを作る (`L` なら文字列は UTF-16)。大きさと旗が受け取れなければ 0。他は写しを作り、親の数を 1 足し、
/// 大きさが 40 より大きければ `PSPCB_ADDREF` を呼び、ハンドルを返す。最後のエラーは変えない。
pub struct CreatePage<L>(PhantomData<L>);

impl<L: Letters> Operation for CreatePage<L> {
    type Args = (Va,);
    type State<'a> = Pages<'a>;
    type Ask = Request;
    type Next = Creating;

    fn start(mut state: Pages<'_>, (source,): (Va,)) -> Result<Step<Request, Creating>, Halt> {
        let [size, flags] = state.guest.words::<2>(source)?;
        if !acceptable(Header { size, flags }) {
            return Ok(Step::Done(Answer::new(0)));
        }
        let [callback, references] = state.guest.words::<2>(Va::new(source.get().wrapping_add(AT_CALLBACK)))?;
        let unreadable = Comctl32Case::UnreadablePage;
        let mut copy = refuse_fault(state.guest.read_vec(source, sake_num::host_len(size)), unreadable)?;
        let mut texts = Vec::new();
        for at in text_fields(flags).into_iter().flatten() {
            let field = word_at(&mut copy, at).ok_or(Halt::Refused(Comctl32Case::HeadingOutsidePage.into()))?;
            let text = u32::from_le_bytes(*field);
            if text > LARGEST_NUMBER {
                texts.push((at, refuse_fault(text_bytes::<L>(&mut state.guest, Va::new(text)), unreadable)?));
            }
        }
        let mut sizes = Vec::new();
        for (_, bytes) in &texts {
            sizes.push(length(bytes.len())?);
        }
        sizes.push(PAGE_HEAD.saturating_add(size));
        let making = Making { copy, texts, duties: Duties { flags, callback, references } };
        Ok(Step::Ask(Request::Allocate(Allocate(sizes)), Creating::Allocating(making)))
    }

    fn resume(state: Pages<'_>, next: Creating, reply: Told) -> Result<Step<Request, Creating>, Halt> {
        match (next, reply) {
            (Creating::Allocating(making), Told::Blocks(blocks)) => {
                let blocks = blocks.ok_or(Halt::Refused(Comctl32Case::OutOfHeap.into()))?;
                finish::<L>(state, making, blocks)
            }
            (Creating::Added(page), Told::Returned(_)) => Ok(Step::Done(Answer::new(page))),
            (Creating::Allocating(_) | Creating::Added(_), _) => Err(mismatched()),
        }
    }
}

/// 取ったブロック (文字列の順の後ろに、ページ) へ写しを書いて、ページを覚える。
fn finish<L: Letters>(mut state: Pages<'_>, Making { mut copy, texts, duties }: Making, mut blocks: Vec<u32>) -> Result<Step<Request, Creating>, Halt> {
    let page = blocks.pop().ok_or(mismatched())?;
    let size = copy.len();
    for ((at, bytes), block) in texts.into_iter().zip(&blocks) {
        state.guest.write(Va::new(*block), &bytes)?;
        let field = word_at(&mut copy, at).ok_or(mismatched())?;
        *field = block.to_le_bytes();
    }
    if L::ENCODING == Encoding::Wide && let Some(field) = word_at(&mut copy, AT_FLAGS) {
        *field = narrowed(duties.flags).to_le_bytes();
    }
    if let Some(count) = duties.counted() {
        add(&mut state.guest, count, 1)?;
    }
    state.guest.write(Va::new(page), &[0; 8])?;
    state.guest.write(Va::new(page.wrapping_add(PAGE_HEAD)), &copy)?;
    state.pages.insert(page, SheetPage { texts: blocks, kept: (L::ENCODING == Encoding::Ansi).then_some(duties) });
    Ok(match duties.call() {
        Some(target) if size > sake_num::host_len(SMALLEST) => Step::Ask(Request::Call(notify(target, PSPCB_ADDREF, page)), Creating::Added(page)),
        _ => Step::Done(Answer::new(page)),
    })
}

/// 長さをヒープの大きさにする。
fn length(len: usize) -> Result<u32, Halt> {
    u32::try_from(len).map_err(|_| Halt::Refused(Comctl32Case::OutOfHeap.into()))
}

/// 写し `copy` の `at` バイト目の語。
fn word_at(copy: &mut [u8], at: u32) -> Option<&mut [u8; 4]> {
    copy.get_mut(sake_num::host_len(at)..)?.first_chunk_mut()
}

/// 文字列 `text` の、終わりの 0 までのバイト (`L` なら UTF-16)。
fn text_bytes<L: Letters>(guest: &mut Guest<'_>, text: Va) -> Result<Vec<u8>, Halt> {
    let limit = usize::MAX;
    let mut bytes: Vec<u8> = if L::ENCODING == Encoding::Wide {
        let units = guest.wide_string(text, limit)?.ok_or(Halt::Refused(Comctl32Case::UnreadablePage.into()))?;
        units.iter().flat_map(|unit| unit.to_le_bytes()).collect()
    } else {
        guest.c_string(text, limit)?.ok_or(Halt::Refused(Comctl32Case::UnreadablePage.into()))?
    };
    bytes.extend(if L::ENCODING == Encoding::Wide { &[0, 0][..] } else { &[0][..] });
    Ok(bytes)
}
