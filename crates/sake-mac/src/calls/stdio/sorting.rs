//! `qsort`: 順は [`Sort`] が決め、要素の入れ替えはここで、比較はゲストの関数が行う。

use core::cmp::Ordering;

use sake_core::host::{Clock, Console};
use sake_files::store::Store;
use sake_guestmem::region::Region;
use sake_mac_core::sort::{Request, Sort};
use sake_mem::guest::len64;
use sake_process::input::Input;

use super::Done;
use crate::calls::{Service, Stop};
use crate::end::Case;

/// 確かめた範囲より大きい要素の長さと個数は扱わない。
const WIDEST: u64 = 1 << 16;
const MOST: u64 = 1 << 24;

/// 途中の整列。
#[derive(Clone, Debug)]
pub(super) struct Sorting {
    sort: Sort,
    base: u64,
    width: u64,
    compare: u64,
    /// ヒープ整列が要素を脇へ置く塊 (まだ要らなければ 0)。
    kept: u64,
}

impl<R: Region, S: Store, H: Clock + Console, I: Input> Service<'_, R, S, H, I> {
    /// `qsort(base, count, width, compare)`。
    pub(super) fn sort_start(&mut self, base: u64, count: u64, width: u64, compare: u64) -> Result<Done, Stop> {
        if count < 2 {
            return Ok(Done::Value(0));
        }
        if width == 0 || width > WIDEST || count > MOST || compare == 0 {
            return Err(Stop::Unmeasured(Case::Sort));
        }
        let count = usize::try_from(count).map_err(|_| Stop::Unmeasured(Case::Sort))?;
        self.libc.local.sorts.push(Sorting { sort: Sort::new(count), base, width, compare, kept: 0 });
        self.sorting(Ordering::Equal)
    }

    /// 比較関数の戻り値 (`int`) を受けて、次の比較へ。
    pub(super) fn sort_next(&mut self, answer: u64) -> Result<Done, Stop> {
        let [a, b, c, d, ..] = answer.to_le_bytes();
        self.sorting(i32::from_le_bytes([a, b, c, d]).cmp(&0))
    }

    fn sorting(&mut self, answer: Ordering) -> Result<Done, Stop> {
        loop {
            let sorting = self.libc.local.sorts.last_mut().ok_or(Stop::Unmeasured(Case::Sort))?;
            let (base, width, compare, kept) = (sorting.base, sorting.width, sorting.compare, sorting.kept);
            let at = |index: usize| base.wrapping_add(len64(index).wrapping_mul(width));
            match sorting.sort.step(answer) {
                Request::Compare(left, right) => return Ok(Done::Compare { at: compare, left: at(left), right: at(right) }),
                Request::Swap(left, right) => self.swap(at(left), at(right), width)?,
                Request::CompareKept(at_index) => return Ok(Done::Compare { at: compare, left: kept, right: at(at_index) }),
                Request::Keep(from) => {
                    let from = at(from);
                    let kept = self.kept()?;
                    self.copy(from, kept, width)?;
                }
                Request::Move { from, to } => self.copy(at(from), at(to), width)?,
                Request::Put(to) => self.copy(kept, at(to), width)?,
                Request::Done => {
                    if kept != 0 {
                        self.libc.heap.release(kept);
                    }
                    self.libc.local.sorts.pop();
                    return Ok(Done::Value(0));
                }
            }
        }
    }

    /// 脇の塊を (なければ確保して) 返す。
    fn kept(&mut self) -> Result<u64, Stop> {
        let sorting = self.libc.local.sorts.last().ok_or(Stop::Unmeasured(Case::Sort))?;
        if sorting.kept != 0 {
            return Ok(sorting.kept);
        }
        let at = self.allocate(sorting.width)?;
        self.libc.local.sorts.last_mut().ok_or(Stop::Unmeasured(Case::Sort))?.kept = at;
        Ok(at)
    }

    /// `from` の `width` バイトを `to` へ写す。
    fn copy(&mut self, from: u64, to: u64, width: u64) -> Result<(), Stop> {
        let size = usize::try_from(width).map_err(|_| Stop::Unmeasured(Case::Sort))?;
        let bytes = self.take(from, size)?;
        if bytes.len() < size || self.memory.copy_out(self.files, to, &bytes)? < size {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(())
    }

    /// `left` と `right` の `width` バイトを入れ替える。
    fn swap(&mut self, left: u64, right: u64, width: u64) -> Result<(), Stop> {
        let size = usize::try_from(width).map_err(|_| Stop::Unmeasured(Case::Sort))?;
        let (first, second) = (self.take(left, size)?, self.take(right, size)?);
        let whole = first.len() == size && second.len() == size;
        if !whole || self.memory.copy_out(self.files, left, &second)? < size || self.memory.copy_out(self.files, right, &first)? < size {
            return Err(Stop::Unmeasured(Case::Address));
        }
        Ok(())
    }
}
