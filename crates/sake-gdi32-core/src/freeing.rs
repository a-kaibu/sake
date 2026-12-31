//! 画素のメモリを返すことのある関数: `DeleteObject`・`SaveDC`・`RestoreDC` (guest/gdirandom.golden・
//! guest/gditext.golden)。
//!
//! 選んだまま消した DIB は、選んでいる DC が無くなるまで残り、無くなった時に画素のメモリを返す。

pub mod dc;
#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::alloc::Unmap;
use sake_winapi::args::{Hdc, Number};
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::objects::Deletion;

/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;

/// 処理の関数が借りる、オブジェクトの表。
pub trait Table {
    /// ハンドルを消すときにすること。
    fn deletion(&self, handle: Hgdi) -> Deletion;

    /// 消したものとしてハンドルを残す。
    fn keep_deleted(&mut self, handle: Hgdi);

    /// DC に選んだままのハンドルを消したことにする。
    fn doom(&mut self, handle: Hgdi);

    /// 表から消し、DIB なら画素のメモリの番地を返す。
    #[must_use]
    fn discard(&mut self, handle: Hgdi) -> Option<Va>;

    /// DC がビットマップを選んでいるか。ウィンドウと画面の DC は偽、DC でなければ `None`。
    fn holds_bitmap(&self, dc: Hgdi) -> Option<bool>;

    /// `DeleteDC` で消した DC か。
    fn is_dead_dc(&self, dc: Hgdi) -> bool;

    /// DC の状態を積んで深さを返す。DC でなければ `None`。
    fn save_dc(&mut self, dc: Hgdi) -> Option<u32>;

    /// 積んだ状態へ戻す。DC でなければ `None`、戻す先が無ければ偽。
    fn restore_dc(&mut self, dc: Hgdi, level: i32) -> Option<bool>;

    /// 選んだまま消したもののうち、選んでいる DC が無くなったものを消し、返すメモリを渡す。
    #[must_use]
    fn orphans(&mut self) -> Vec<Va>;
}

/// 領域を返した後に返す答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Unmapped {
    /// 関数の戻り値。
    value: u32,
}

/// 返すメモリがあれば返してから、値 `value` を答える。
fn answered(value: u32, bases: Vec<Va>) -> Step<Unmap, Unmapped> {
    if bases.is_empty() { Step::Done(Answer::new(value)) } else { Step::Ask(Unmap(bases), Unmapped { value }) }
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 表を変えた結果。返すメモリがあるのは、最後のエラーを変えない答えだけ。
#[must_use]
#[derive(Debug)]
pub enum Changed {
    /// このまま答える。
    Answered(Answer),
    /// メモリを返してから、値を答える。
    Freed {
        /// 関数の戻り値。
        value: u32,
        /// 返すメモリの番地。
        bases: Vec<Va>,
    },
}

impl Changed {
    /// 値 `value` を、返すメモリ `bases` を返してから答える。
    pub const fn freed(value: u32, bases: Vec<Va>) -> Self {
        Self::Freed { value, bases }
    }
}

/// 消した結果。
#[must_use]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Deleted {
    /// `DeleteObject` の戻り値。
    pub value: u32,
    /// 返すメモリの番地。
    pub bases: Vec<Va>,
}

/// オブジェクトを `DeleteObject` の規則で消す。返すメモリは呼び手が返す。
///
/// # Errors
///
/// DC のハンドル、DC に選んであるパレット、測っていない消し方。
pub fn delete(table: &mut dyn Table, object: Hgdi) -> Result<Deleted, Halt> {
    let done = |value| Deleted { value, bases: Vec::new() };
    Ok(match table.deletion(object) {
        Deletion::Refuse(case) => return Err(refused(case)),
        Deletion::Missing => done(FALSE),
        Deletion::Untouched => done(TRUE),
        Deletion::Keep => {
            table.keep_deleted(object);
            done(TRUE)
        }
        Deletion::Doom => {
            table.doom(object);
            done(TRUE)
        }
        // 閉じた WMF は画素のメモリを持たない。
        Deletion::Destroy => Deleted { value: FALSE, bases: table.discard(object).into_iter().collect() },
        Deletion::Remove => Deleted { value: TRUE, bases: table.discard(object).into_iter().collect() },
    })
}

/// 表を変えてから、要らなくなったメモリを返す関数。
pub trait Frees {
    /// 引数の組。
    type Args: PortableArgs;
    /// 借りる表。
    type Table: ?Sized + 'static;

    /// 表を変え、戻り値と返すメモリを渡す。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn change(table: &mut Self::Table, args: Self::Args) -> Result<Changed, Halt>;
}

/// [`Frees`] の関数の一手: 表を変え、返すメモリがあれば返してから答える。
pub struct Freeing<F>(PhantomData<F>);

impl<F: Frees> Operation for Freeing<F> {
    type Args = F::Args;
    type State<'a> = &'a mut F::Table;
    type Ask = Unmap;
    type Next = Unmapped;

    fn start(table: Self::State<'_>, args: Self::Args) -> Result<Step<Unmap, Unmapped>, Halt> {
        Ok(match F::change(table, args)? {
            Changed::Answered(answer) => Step::Done(answer),
            Changed::Freed { value, bases } => answered(value, bases),
        })
    }

    fn resume(_: Self::State<'_>, next: Unmapped, (): ()) -> Result<Step<Unmap, Unmapped>, Halt> {
        Ok(Step::Done(Answer::new(next.value)))
    }
}

/// `DeleteObject`。
///
/// 標準のオブジェクトは消さずに TRUE、作ったフォントは消したものにして TRUE、無いハンドルと消したフォントは FALSE (最後の
/// エラーは変えない)。DC に選んであるペン・ブラシ・ビットマップは、選んでいる DC が無くなるまで残して TRUE。他は消して、DIB なら
/// 画素のメモリを返して TRUE。
pub struct DeleteObject;

impl Frees for DeleteObject {
    type Args = (Hgdi,);
    type Table = dyn Table;

    fn change(table: &mut Self::Table, (object,): Self::Args) -> Result<Changed, Halt> {
        let Deleted { value, bases } = delete(table, object)?;
        Ok(Changed::freed(value, bases))
    }
}

/// `SaveDC`: DC の状態を積んで深さ (1 始まり) を返す。`DeleteDC` で消した DC は 0。NULL と DC でないハンドルは 0 と
/// `ERROR_INVALID_HANDLE` (guest/smalldc.golden)。
///
/// # Errors
///
/// 無い。
pub fn save_dc(table: &mut dyn Table, (dc,): (Hdc,)) -> Result<Answer, Halt> {
    let dc = Hgdi(dc.0);
    if table.is_dead_dc(dc) {
        return Ok(Answer::new(0));
    }
    Ok(match table.save_dc(dc) {
        Some(depth) => Answer::new(depth),
        None => Answer::fail(WinError::INVALID_HANDLE, 0),
    })
}

/// `RestoreDC`: 積んだ状態に戻す。負の数は今の深さからさかのぼる数、正の数は絶対の深さ。戻した深さとその上は捨てる。
///
/// DC で戻す先があれば TRUE。`DeleteDC` で消した DC、無い深さ、0 は FALSE (最後のエラーは変えない)。NULL と DC でないハンドルは
/// FALSE と `ERROR_INVALID_HANDLE` (guest/smalldc.golden)。
pub struct RestoreDc;

impl Frees for RestoreDc {
    type Args = (Hdc, Number);
    type Table = dyn Table;

    fn change(table: &mut Self::Table, (dc, level): Self::Args) -> Result<Changed, Halt> {
        let dc = Hgdi(dc.0);
        if table.is_dead_dc(dc) {
            return Ok(Changed::Answered(Answer::new(FALSE)));
        }
        let Some(restored) = table.restore_dc(dc, level.0.cast_signed()) else { return Ok(Changed::Answered(Answer::fail(WinError::INVALID_HANDLE, FALSE))) };
        Ok(Changed::freed(u32::from(restored), table.orphans()))
    }
}
