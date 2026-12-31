//! SAFEARRAY の記述のブロックの並びと、放すものを持つ要素の順の進み方。
//!
//! 記述は一つのブロックで、先頭の [`HIDDEN`] バイトに型 (記述のすぐ前の語) か IID を置き、その後ろに記述の [`head`] バイトと、
//! 範囲 [`BOUND`] バイトずつを次元の逆の順に並べる。SafeArrayCreateVector だけは、データがその範囲のすぐ後ろに続く。
//! 並びは Windows 実機 (guest/samake.golden・guest/sause.golden・guest/saown.golden) で測った。

use core::ops::Range;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_winapi::word::Word;

use crate::layout::{self, Bound, CREATE_VECTOR, Owned, VT_DISPATCH};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// 記述の前の、型か IID の置き場所の大きさ。
pub const HIDDEN: u32 = 16;
/// 範囲の前までの記述の大きさ。64 ビットは pvData の前に 4 バイトの詰め物があり、pvData が 8 バイト。
///
/// # 契約
/// - 後: 32 ビットは 16、64 ビットは 24 @test(prop::the_lengths_add_up)
#[must_use]
pub const fn head(word: Word) -> u32 {
    match word {
        Word::Narrow => 16,
        Word::Wide => 24,
    }
}

/// 記述の番地から pvData の欄まで。
///
/// # 契約
/// - 後: 欄は [`head`] の終わりで終わる @test(prop::the_lengths_add_up)
#[must_use]
pub const fn data_field(word: Word) -> u32 {
    head(word).saturating_sub(word.size())
}
/// 範囲一つの大きさ。
pub const BOUND: u32 = 8;
/// SafeArrayCreateVector の配列の、記述の番地からデータまで (範囲は一つ)。
///
/// # 契約
/// - 後: 記述と範囲一つのすぐ後ろ @test(prop::the_lengths_add_up)
#[must_use]
pub const fn vector_data(word: Word) -> u32 {
    head(word).saturating_add(BOUND)
}
/// 記述とデータを合わせた大きさの上限 (SafeArrayCreateVector)。
const VECTOR_MOST: u32 = 0x7FFF_FFFF;
/// 型か IID の置き場所と、記述の旗と要素の大きさまで。
pub const FRONT: usize = 24;
/// IDispatch の IID の最初の語 (IUnknown は 0)。
const IID_DISPATCH: u32 = 0x0002_0400;
/// IID の残り。
const IID_REST: [u8; 12] = [0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];

/// 次元の数 `dims` の範囲のバイトの数。
///
/// # 契約
/// - 後: 次元ごとに [`BOUND`] バイト @test(prop::the_lengths_add_up)
#[must_use]
pub fn bounds_len(dims: u16) -> u32 {
    u32::from(dims).saturating_mul(BOUND)
}

/// 次元の数 `dims` の添字 (32 ビット) のバイトの数。
///
/// # 契約
/// - 後: 次元ごとに 4 バイト @test(prop::the_lengths_add_up)
#[must_use]
pub fn indices_len(dims: u16) -> u32 {
    u32::from(dims).saturating_mul(4)
}

/// 次元の数 `dims` の、型か IID の置き場所から最後の範囲までのバイトの数。
///
/// # 契約
/// - 後: [`HIDDEN`] と [`head`] と範囲 @test(prop::the_lengths_add_up)
#[must_use]
pub fn whole_len(dims: u16, word: Word) -> u32 {
    bounds_len(dims).saturating_add(HIDDEN).saturating_add(head(word))
}

/// 次元の数 `dims` の記述の後ろに `room` バイトのデータを続けるブロックの大きさ。
///
/// # 契約
/// - 後: [`whole_len`] と `room` の和。32 ビットを超えれば一番大きい値 (ヒープが断る) @test(prop::the_lengths_add_up)
#[must_use]
pub fn block_len(dims: u16, room: u32, word: Word) -> u32 {
    whole_len(dims, word).saturating_add(room)
}

/// 左から 1 で数えた次元 `dim` の範囲の、記述の番地からの位置。
///
/// # 契約
/// - 拒む: 0 か `dims` を超える次元は `None`
/// - 後: 右の次元から順に並ぶ範囲の位置 @test(prop::the_bounds_are_stored_from_the_right)
#[must_use]
pub fn bound_at(dims: u16, dim: u32, word: Word) -> Option<u32> {
    let stored = u32::from(dims).checked_sub(dim).filter(|_| dim != 0)?;
    Some(stored.saturating_mul(BOUND).saturating_add(head(word)))
}

/// 大きさ `element` の要素が範囲 `bound` だけ並ぶ、データが記述に続く配列の、データのバイトの数。
///
/// # 契約
/// - 拒む: 記述と合わせて 0x7FFFFFFF を超えれば `None`
/// - 後: 大きさと数の積 @test(prop::a_vector_fits_with_its_descriptor)
#[must_use]
pub fn vector_room(element: u32, bound: Bound, word: Word) -> Option<u32> {
    layout::size(element, &[bound]).filter(|room| *room <= VECTOR_MOST.saturating_sub(vector_data(word)))
}

/// 記述に書く、範囲の前の欄。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Front {
    /// 次元の数。
    pub dims: u16,
    /// 型 (SafeArrayAllocDescriptor は `None`)。
    pub vartype: Option<u16>,
    /// 要素の大きさ。
    pub element: u32,
    /// 前に置くものの旗の他の旗。
    pub features: u16,
}

impl Front {
    /// 型か IID の置き場所から、要素の大きさまでのバイト。
    ///
    /// # 契約
    /// - 後: IID を置く型は IID、型を置く型は置き場所の終わりの語に型、他は 0。旗には置いたものの旗が加わる @test(prop::the_front_reads_back)
    #[must_use]
    pub fn bytes(self) -> [u8; FRONT] {
        let kept = self.vartype.map(layout::hidden).absent(Absent::Omitted, 0);
        let hidden: [u32; 4] = match self.vartype {
            Some(vartype) if kept == layout::HAVE_IID => {
                let first = if vartype == VT_DISPATCH { IID_DISPATCH } else { 0 };
                let [a, b, c, d, e, f, g, h, i, j, k, l] = IID_REST;
                [first, u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]), u32::from_le_bytes([i, j, k, l])]
            }
            Some(vartype) if kept == layout::HAVE_VARTYPE => [0, 0, 0, u32::from(vartype)],
            _ => [0; 4],
        };
        let ([a, b], [c, d]) = (self.dims.to_le_bytes(), (self.features | kept).to_le_bytes());
        let [first, second, third, fourth] = hidden;
        let words = [first, second, third, fourth, u32::from_le_bytes([a, b, c, d]), self.element];
        let mut bytes = [0; FRONT];
        for (into, word) in bytes.as_chunks_mut::<4>().0.iter_mut().zip(words) {
            *into = word.to_le_bytes();
        }
        bytes
    }
}

/// データが記述と同じブロックにある旗を消した `features`。
///
/// # 契約
/// - 後: [`CREATE_VECTOR`] の他は変わらない @test(prop::only_the_vector_flag_goes)
#[must_use]
pub const fn detached(features: u16) -> u16 {
    features & !CREATE_VECTOR
}

/// 要素にすること。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub enum Job {
    /// 放す。
    Drop,
    /// 前の値を放して (0 の要素は何も持たない)、番地 `from` から写す。
    Replace {
        /// 元の要素の番地。
        from: u32,
    },
}

/// 配列のデータ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Data {
    /// 始めの番地。
    pub at: u32,
    /// 要素の大きさ。
    pub element: u32,
}

/// 残りの要素。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Elements {
    owned: Owned,
    /// 次の要素の番地。
    at: u32,
    /// 要素の大きさ。
    stride: u32,
    /// 残りの数。
    left: u32,
    job: Job,
}

/// 進めた要素一つ。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Element {
    /// 放すもの。
    pub owned: Owned,
    /// 番地。
    pub at: u32,
    /// すること。
    pub job: Job,
}

impl Elements {
    /// データ `data` の `bytes` (始めからのバイトの範囲) の要素。
    ///
    /// # 契約
    /// - 後: 範囲に収まる要素だけ。範囲が空か要素の大きさが 0 なら一つも無い @kani(safearray_elements_stay_inside) @test(prop::the_elements_stay_inside)
    #[must_use]
    pub fn new(owned: Owned, data: Data, bytes: Range<u32>, job: Job) -> Elements {
        let left = bytes.end.saturating_sub(bytes.start).checked_div(data.element).absent(Absent::DividedByZero, 0);
        Elements { owned, at: data.at.wrapping_add(bytes.start), stride: data.element, left, job }
    }

    /// 次の要素と、その後の残り。
    ///
    /// # 契約
    /// - 拒む: 残っていなければ `None`
    /// - 後: 残りは一つ少なく、番地と元の番地が要素一つ分進む @kani(safearray_elements_stay_inside) @test(prop::the_elements_stay_inside)
    #[must_use]
    pub fn step(self) -> Option<(Element, Elements)> {
        let left = self.left.checked_sub(1)?;
        let job = match self.job {
            Job::Drop => Job::Drop,
            Job::Replace { from } => Job::Replace { from: from.wrapping_add(self.stride) },
        };
        let element = Element { owned: self.owned, at: self.at, job: self.job };
        Some((element, Elements { at: self.at.wrapping_add(self.stride), left, job, ..self }))
    }
}
