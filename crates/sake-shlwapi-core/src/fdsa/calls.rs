//! FDSA の四つの関数 (序数 208 から 211)。構造体は呼び手が持つ 16 バイト。
//!
//! Windows 実機 (guest/shlmisc.golden・shlmisc.ja-golden) で測った決まり:
//! - Initialize は、伸ばす数 (1 より小さければ 1) で初めの配列の数が割り切れなければ FALSE で何も書かない。割り切れれば初めの配列を 0
//!   で埋め、数 0 の構造体を書いて TRUE。構造体の伸ばす数と要素の大きさは 8 ビットに切る。
//! - InsertItem は、番号が数より大きければ終わりに、負なら入れずに -1。一杯なら伸ばす数だけ大きいヒープの配列 (増えた所は 0) に
//!   移してから入れ、入れた番号を返す。伸ばす数が 0 なら -1。
//! - DeleteItem は後ろを詰めて TRUE (終わりの要素の跡は残る)。番号が範囲の外なら FALSE。
//! - Destroy は、ヒープの配列なら返して FALSE、初めの配列のままなら TRUE。構造体は変えない。
//! - どれも最後のエラーを変えない。印だけがあってヒープの配列の番地が 0xFFFFFFFF の Destroy は、解放に失敗して TRUE と
//!   ERROR_INVALID_HANDLE。

use sake_save::Save;
use sake_winapi::args::{DataLength, Index};
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::FdsaAt;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Operation, Step, refuse_fault};

use super::{Array, Insert, ON_HEAP, Shift, Start, narrowed, started};
use crate::heap::Heap;
use crate::cases::ShlwapiCase;

#[cfg(test)]
mod tests;

/// 無い番号 (-1)。
const NOWHERE: u32 = u32::MAX;
/// 0xFF で埋めた構造体の配列の番地。
const FILLED: u32 = u32::MAX;
/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;

/// 構造体を読む。読めなければ呼んだ位置の access violation。
fn read(guest: &mut Guest<'_>, at: FdsaAt) -> Result<Array, Halt> {
    Ok(Array::from_bytes(match at.width() {
        Word::Narrow => guest.read(at.at())?,
        Word::Wide => narrowed(guest.read(at.at())?).ok_or_else(shape)?,
    }))
}

/// 構造体を書く。
fn write(guest: &mut Guest<'_>, at: FdsaAt, array: Array) -> Result<(), Halt> {
    match at.width() {
        Word::Narrow => guest.write(at.at(), &array.bytes())?,
        Word::Wide => {
            let fields = array.wide_fields();
            guest.write(at.at(), &fields.count)?;
            guest.write(Va::new(at.at().get().wrapping_add(8)), &fields.rest)?;
        }
    }
    Ok(())
}

/// `from` から `len` バイトを `to` へ写す (重なってもよい)。触れられない配列は測っていない。
fn moved(guest: &mut Guest<'_>, Shift { from, to, len }: Shift) -> Result<(), Halt> {
    let len = usize::try_from(len).map_err(|_| Halt::Refused(ShlwapiCase::FdsaShape.into()))?;
    let bytes = refuse_fault(guest.read_vec(Va::new(from), len), ShlwapiCase::FdsaShape)?;
    refuse_fault(guest.write(Va::new(to), &bytes), ShlwapiCase::FdsaShape)
}

/// 測っていない形の構造体。
fn shape() -> Halt {
    Halt::Refused(ShlwapiCase::FdsaShape.into())
}

/// `FDSA_Initialize(大きさ, 伸ばす数, 構造体, 初めの配列, 数)`。
///
/// # 契約
/// - 拒む: 初めの配列の大きさが負か 32 ビットに収まらないか、書けなければ `Refused` (Windows 自身が落ちる)。書けない構造体はアクセス違反
/// - 後: [`started`] の構造体を書き、初めの配列を 0 で埋めて TRUE。拒む数は何も書かずに FALSE @test(sake-shlwapi-core::fdsa::calls tests::an_initialized_array_is_empty_and_zeroed) @test(sake::guests shlmisc::the_default_host_matches_windows)
pub fn fdsa_initialize(mut guest: Guest<'_>, (size, grow, at, items, count): (DataLength, DataLength, FdsaAt, Va, DataLength)) -> Result<Answer, Halt> {
    let Some((array, zeroed)) = started(Start { size: size.0.cast_signed(), grow: grow.0.cast_signed(), items: items.get(), count: count.0.cast_signed() }) else { return Ok(Answer::new(FALSE)) };
    let zeroed = usize::try_from(zeroed.ok_or_else(shape)?).map_err(|_| shape())?;
    refuse_fault(guest.write(items, &vec![0; zeroed]), ShlwapiCase::FdsaShape)?;
    write(&mut guest, at, array)?;
    Ok(Answer::new(TRUE))
}

/// `FDSA_DeleteItem(構造体, 番号)`。
///
/// # 契約
/// - 拒む: 触れられない配列は `Refused`。読み書きできない構造体はアクセス違反
/// - 後: [`Array::holds`] の番号なら後ろを一つ前へ写し、数を一つ減らして TRUE (終わりの要素の跡は残る)。他は FALSE @test(sake-shlwapi-core::fdsa::calls tests::deleting_closes_the_gap) @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 失敗: 詰めた後で構造体を書けなければ、配列は詰めたまま
pub fn fdsa_delete_item(mut guest: Guest<'_>, (at, index): (FdsaAt, Index)) -> Result<Answer, Halt> {
    let mut array = read(&mut guest, at)?;
    if !array.holds(index.0.cast_signed()) {
        return Ok(Answer::new(FALSE));
    }
    moved(&mut guest, array.closing(index.0.cast_signed()).ok_or_else(shape)?)?;
    array.count = array.count.saturating_sub(1);
    write(&mut guest, at, array)?;
    Ok(Answer::new(TRUE))
}

/// `FDSA_Destroy(構造体)`。
///
/// # 契約
/// - 拒む: 印のある、ヒープのブロックでない配列 (0xFFFFFFFF の他は測っていない) は `Refused`。読めない構造体はアクセス違反
/// - 後: 印があれば配列を返して FALSE、無ければ TRUE。0xFFFFFFFF の配列は TRUE で、最後のエラーは ERROR_INVALID_HANDLE @test(sake-shlwapi-core::fdsa::calls tests::only_a_heap_array_is_returned) @test(sake::guests shlmisc::the_default_host_matches_windows)
pub struct Destroy;

impl Operation for Destroy {
    type Args = (FdsaAt,);
    type State<'a> = Guest<'a>;
    type Ask = Heap;
    type Next = ();

    fn start(mut guest: Guest<'_>, (at,): (FdsaAt,)) -> Result<Step<Heap, ()>, Halt> {
        let array = read(&mut guest, at)?;
        Ok(if array.flags & ON_HEAP == 0 {
            Step::Done(Answer::new(TRUE))
        } else if array.items == FILLED {
            Step::Done(Answer::fail(WinError::INVALID_HANDLE, TRUE))
        } else {
            Step::Ask(Heap::Free(array.items), ())
        })
    }

    fn resume(_: Guest<'_>, (): (), freed: Option<u32>) -> Result<Step<Heap, ()>, Halt> {
        match freed {
            Some(_) => Ok(Step::Done(Answer::new(FALSE))),
            None => Err(Halt::Refused(ShlwapiCase::FdsaForeignItems.into())),
        }
    }
}

/// 要素を入れる先と要素。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Inserting {
    /// 構造体。
    pub at: FdsaAt,
    /// 入れる要素の番地。
    pub item: u32,
    /// 入れる番号。
    pub index: i32,
    /// 構造体 (配列を移したら、移した先)。
    pub array: Array,
}

/// InsertItem の、ヒープを待つ所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Grown {
    /// 持てる数 `capacity` の配列の確保を待つ。
    Allocating {
        /// 入れる先。
        inserting: Inserting,
        /// 移した後の持てる数。
        capacity: i32,
    },
    /// 前の配列を返すのを待つ。
    Freeing(Inserting),
}

/// 空きのある配列に要素を入れて構造体を書く。
fn put(guest: &mut Guest<'_>, Inserting { at, item, index, mut array }: Inserting) -> Result<Step<Heap, Grown>, Halt> {
    let opening = array.opening(index).ok_or_else(shape)?;
    moved(guest, opening)?;
    moved(guest, Shift { from: item, to: opening.from, len: u32::from(array.size) })?;
    array.count = array.count.checked_add(1).ok_or_else(shape)?;
    write(guest, at, array)?;
    Ok(Step::Done(Answer::new(index.cast_unsigned())))
}

/// `FDSA_InsertItem(構造体, 番号, 要素)`。
///
/// # 契約
/// - 拒む: [`Array::insert`] の拒む構造体、触れられない配列と要素、確保できない大きさは `Refused`。読み書きできない構造体はアクセス違反
/// - 後: [`Array::insert`] の番号に要素を入れ、後ろを一つずらし、数を一つ増やして番号を返す。伸ばしたら配列はヒープにあり、増えた所は 0。入れないなら -1 @test(sake-shlwapi-core::fdsa::calls tests::inserted_items_stay_in_order) @test(sake::guests shlmisc::the_default_host_matches_windows)
/// - 失敗: 配列を移した後で止まりうる
pub struct InsertItem;

impl Operation for InsertItem {
    type Args = (FdsaAt, Index, Va);
    type State<'a> = Guest<'a>;
    type Ask = Heap;
    type Next = Grown;

    fn start(mut guest: Guest<'_>, (at, index, item): (FdsaAt, Index, Va)) -> Result<Step<Heap, Grown>, Halt> {
        let array = read(&mut guest, at)?;
        let (index, capacity) = match array.insert(index.0.cast_signed()).ok_or_else(shape)? {
            Insert::Refused => return Ok(Step::Done(Answer::new(NOWHERE))),
            Insert::At { index, capacity } => (index, capacity),
        };
        let inserting = Inserting { at, item: item.get(), index, array };
        if capacity == array.capacity {
            return put(&mut guest, inserting);
        }
        let whole = array.offset(capacity).ok_or_else(shape)?;
        Ok(Step::Ask(Heap::Zeroed(whole), Grown::Allocating { inserting, capacity }))
    }

    fn resume(mut guest: Guest<'_>, next: Grown, reply: Option<u32>) -> Result<Step<Heap, Grown>, Halt> {
        match next {
            Grown::Allocating { mut inserting, capacity } => {
                let items = reply.ok_or(Halt::Refused(ShlwapiCase::OutOfHeap.into()))?;
                let Inserting { array, .. } = inserting;
                let used = array.offset(array.count).ok_or_else(shape)?;
                moved(&mut guest, Shift { from: array.items, to: items, len: used })?;
                inserting.array = Array { items, capacity, flags: array.flags | ON_HEAP, ..array };
                if array.flags & ON_HEAP != 0 {
                    return Ok(Step::Ask(Heap::Free(array.items), Grown::Freeing(inserting)));
                }
                put(&mut guest, inserting)
            }
            Grown::Freeing(inserting) => match reply {
                Some(_) => put(&mut guest, inserting),
                None => Err(Halt::Refused(ShlwapiCase::FdsaForeignItems.into())),
            },
        }
    }
}
