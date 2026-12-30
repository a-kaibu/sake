//! 表示リスト: 名前と、作っているリストと、リストの名前の並び (kikizake の GL.LIST と guest/gllist.golden、Windows 実機)。

use sake_save::Save;
use sake_num::{Absent, OrAbsent};
use sake_ordered::BTreeMap;
use std::rc::Rc;

use crate::context::Context;
use crate::error::GlError;
use crate::names::gl_enum;
use crate::number::truncated;
use crate::order::Order;
use crate::shared::Shared;

pub mod call;
pub mod calls;
mod record;

mod names;

pub use names::Names;
pub use record::Draft;
use names::{Run, rest, spans};

/// リストを呼ぶリストの深さの限り (GL_MAX_LIST_NESTING)。
pub const NESTING: u32 = 64;

gl_enum! {
    /// リストの作り方 (glNewList)。
    Making {
        /// 取っておくだけ。
        Compile = 0x1300,
        /// 取っておいて、すぐにも行う。
        Perform = 0x1301,
    }
}

gl_enum! {
    /// リストの名前の並びの、要素の型 (glCallLists)。
    NameKind {
        /// GL_BYTE。
        Byte = 0x1400,
        /// GL_UNSIGNED_BYTE。
        UnsignedByte = 0x1401,
        /// GL_SHORT。
        Short = 0x1402,
        /// GL_UNSIGNED_SHORT。
        UnsignedShort = 0x1403,
        /// GL_INT。
        Int = 0x1404,
        /// GL_UNSIGNED_INT。
        UnsignedInt = 0x1405,
        /// GL_FLOAT。
        Float = 0x1406,
        /// GL_2_BYTES。
        TwoBytes = 0x1407,
        /// GL_3_BYTES。
        ThreeBytes = 0x1408,
        /// GL_4_BYTES。
        FourBytes = 0x1409,
    }
}

impl NameKind {
    /// 一つの名前のバイトの数。
    ///
    /// # 契約
    /// - 後: 型の大きさ @test(names_are_read_by_their_kind)
    #[must_use]
    pub const fn size(self) -> u32 {
        match self {
            NameKind::Byte | NameKind::UnsignedByte => 1,
            NameKind::Short | NameKind::UnsignedShort | NameKind::TwoBytes => 2,
            NameKind::ThreeBytes => 3,
            NameKind::Int | NameKind::UnsignedInt | NameKind::Float | NameKind::FourBytes => 4,
        }
    }

    /// 並び `bytes` の名前。
    ///
    /// # 契約
    /// - 後: 符号のある型は符号を伸ばし、GL_FLOAT は 0 へ寄せ、GL_2_BYTES からは先のバイトを上にする。半端なバイトは捨てる @test(names_are_read_by_their_kind) @test(sake::guests gllist::the_default_host_matches_windows)
    #[must_use]
    pub fn names(self, bytes: &[u8]) -> Vec<u32> {
        let singles = || bytes.iter().copied();
        let pairs = || bytes.as_chunks::<2>().0.iter().copied();
        let words = || bytes.as_chunks::<4>().0.iter().copied();
        match self {
            NameKind::Byte => singles().map(|byte| i32::from(byte.cast_signed()).cast_unsigned()).collect(),
            NameKind::UnsignedByte => singles().map(u32::from).collect(),
            NameKind::Short => pairs().map(|pair| i32::from(i16::from_le_bytes(pair)).cast_unsigned()).collect(),
            NameKind::UnsignedShort => pairs().map(|pair| u32::from(u16::from_le_bytes(pair))).collect(),
            NameKind::Int | NameKind::UnsignedInt => words().map(u32::from_le_bytes).collect(),
            NameKind::Float => words().map(|word| truncated(f32::from_le_bytes(word)).cast_unsigned()).collect(),
            NameKind::TwoBytes => pairs().map(|pair| u32::from(u16::from_be_bytes(pair))).collect(),
            NameKind::ThreeBytes => bytes.as_chunks::<3>().0.iter().map(|[high, middle, low]| u32::from_be_bytes([0, *high, *middle, *low])).collect(),
            NameKind::FourBytes => words().map(u32::from_be_bytes).collect(),
        }
    }
}

/// 作り始めるリストの引数 (glNewList)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 名前。
    pub name: u32,
    /// 作り方の語。
    pub making: u32,
}

/// 名前の付いたリスト。
#[derive(Clone, Debug, Default, PartialEq, Save)]
pub struct Lists {
    /// 初めの名前ごとの続き。重ならない。中身のあるリストは一つずつ。
    runs: BTreeMap<u32, Run>,
}

impl Lists {
    /// 名前 `name` のあるリストの呼び出し。
    ///
    /// # 契約
    /// - 拒む: リストの無い名前は `None`
    /// - 後: 作った順の呼び出し @test(lists_come_in_runs)
    #[must_use]
    pub fn orders(&self, name: u32) -> Option<&Rc<[Order]>> {
        let (_, run) = self.runs.range(..=name).next_back()?;
        if name <= run.last { Some(&run.orders) } else { None }
    }

    /// リストが一つも無いか。
    ///
    /// # 契約
    /// - 後: 無ければ真 @test(lists_come_in_runs)
    #[must_use]
    pub const fn is_empty(&self) -> bool {
        self.runs.is_empty()
    }

    /// 空いている `count` 個の続いた名前を、空のリストにする (glGenLists)。
    ///
    /// # 契約
    /// - 拒む: 続いた空きが無いか、0 個なら `None`
    /// - 後: 1 から数えて最も小さい続きの初めの名前 @test(lists_come_in_runs) @test(sake::guests gllist::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Option<u32>)]
    pub fn reserve(&mut self, count: u32) -> Option<u32> {
        let more = count.checked_sub(1)?;
        let first = match self.runs.first_key_value() {
            None => 1,
            // 最も下の塊の下が空いていれば、その塊の直前に置く。最も下の塊が 0x80000000 以上なら下から探す (Windows は符号付きで比べる)。
            Some((lowest, _)) if *lowest > count && lowest.cast_signed() > 0 => lowest.saturating_sub(count),
            Some(_) => {
                let mut after = Some(1u32);
                for (start, run) in &self.runs {
                    if after.is_some_and(|free: u32| free.checked_add(more).is_some_and(|last| last < *start)) {
                        break;
                    }
                    after = run.last.checked_add(1);
                }
                after?
            }
        };
        let last = first.checked_add(more)?;
        self.runs.insert(first, Run { last, orders: Rc::default() });
        Some(first)
    }

    /// `first` から `count` 個の、32 ビットで回る名前に、最後の名前 0xffffffff のリストが入るか。
    ///
    /// # 契約
    /// - 後: リストがあって、入れば真 @test(lists_come_in_runs)
    #[must_use]
    pub fn reaches_the_last(&self, names: Names) -> bool {
        let Names { first, count } = names;
        u32::MAX.wrapping_sub(first) < count && self.orders(u32::MAX).is_some()
    }

    /// `first` から `count` 個の、32 ビットで回る名前のリストを消す (glDeleteLists)。
    ///
    /// # 契約
    /// - 後: その名前のリストは無く、他は残る @test(lists_come_in_runs)
    #[flux_rs::spec(fn(&mut Self, Names))]
    pub fn delete(&mut self, names: Names) {
        let Names { first, count } = names;
        // 名前が 32 ビットを越えて回る並びは、何も消さない。
        if first.checked_add(count).is_none() && first.wrapping_add(count) != 0 {
            return;
        }
        for gone in spans(first, count).into_iter().flatten() {
            let (from, to) = gone;
            let mut touched = Vec::new();
            for (start, run) in self.runs.range(..=to).rev() {
                if run.last < from {
                    break;
                }
                touched.push(*start);
            }
            for start in touched {
                let Some(run) = self.runs.remove(&start) else { continue };
                for (start, last) in rest((start, run.last), gone).into_iter().flatten() {
                    self.runs.insert(start, Run { last, orders: Rc::clone(&run.orders) });
                }
            }
        }
    }

    /// 名前 `name` のリストの呼び出しを `orders` にする (glEndList)。
    ///
    /// # 契約
    /// - 後: 前のリストは替わる @test(lists_come_in_runs)
    #[flux_rs::spec(fn(&mut Self, u32, Vec<Order>))]
    pub fn put(&mut self, name: u32, orders: Vec<Order>) {
        self.delete(Names { first: name, count: 1 });
        self.runs.insert(name, Run { last: name, orders: orders.into() });
    }
}

#[cfg(test)]
mod tests;
#[cfg(kani)]
mod proofs;
