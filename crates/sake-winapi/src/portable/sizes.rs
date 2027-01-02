//! ポインタの幅の数の引数。

use super::{Class, Lost, Portable};
use crate::args::{FromArg, Hcrypt};
use crate::word::Word;
use sake_mem::guest::Va;
use sake_save::Save;
use sake_win64::types::{Kind, narrow_word};

/// SIZE_T。ポインタの幅の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SizeT(pub u64);

impl Portable for SizeT {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(SizeT(slot))
    }
}

/// ptrdiff_t (GLintptr・GLsizeiptr)。ポインタの幅の、符号のある数。32 ビットの呼び出しの一語は符号を広げて読む。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PtrDiff(pub i64);

impl Portable for PtrDiff {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
        Ok(match width {
            Word::Narrow => Self(i64::from(Class::Address.word(slot)?.cast_signed())),
            Word::Wide => Self(slot.cast_signed()),
        })
    }
}

impl PtrDiff {
    /// 32 ビットの数。収まらない値は、同じ符号の端の値 (どの中身の大きさも超えるので、確かめの答えは同じ)。
    ///
    /// # 契約
    /// - 後: 収まる値はそのまま @test(a_difference_keeps_its_sign)
    #[must_use]
    pub fn clamped(self) -> i32 {
        match i32::try_from(self.0) {
            Ok(value) => value,
            Err(core::num::TryFromIntError { .. }) if self.0 < 0 => i32::MIN,
            Err(core::num::TryFromIntError { .. }) => i32::MAX,
        }
    }
}

/// SIZE_T の大きさのうち、ゲストの 4 GiB の番地の空間で数えられるもの。x64 の呼び出しがそれより大きい値を渡せば、
/// 関数を呼ばずに理由を言って止まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ByteSize(pub u32);

impl Portable for ByteSize {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(ByteSize)
    }
}

/// DWORD_PTR の CPU のマスク。x64 は 64 個の CPU のビットを持つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AffinityMask(pub u64);

impl Portable for AffinityMask {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(AffinityMask(slot))
    }
}

/// TRACEHANDLE (64 ビットの整数)。32 ビットの呼び出しでは二語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceHandle(pub u64);

impl Portable for TraceHandle {
    const CLASS: Class = Class::Full;
    const WORDS: usize = 2;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(TraceHandle(slot))
    }
}

/// LARGE_INTEGER を値で渡す引数 (64 ビットの整数)。32 ビットの呼び出しでは二語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LargeInteger(pub u64);

impl Portable for LargeInteger {
    const CLASS: Class = Class::Full;
    const WORDS: usize = 2;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(LargeInteger(slot))
    }
}

/// UINT_PTR の番号 (メニューの項目の番号かサブメニューのハンドル)。sake が使うのは 32 ビットに収まる値と、全ビットが立つ -1。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PointerId(pub u32);

impl Portable for PointerId {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        narrow_word(Kind::Unsigned, slot).map(PointerId)
    }
}

/// HCRYPTPROV・HCRYPTKEY・HCRYPTHASH は ULONG_PTR。sake が作るハンドルは 32 ビットに収まる。
impl Portable for Hcrypt {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(Self::from_arg)
    }
}

/// LONG_PTR。ポインタの幅の値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LongPtr(pub u64);

impl Portable for LongPtr {
    const CLASS: Class = Class::Full;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(LongPtr(slot))
    }
}

/// 配列の要素の番号 (GLint)。負の番号の意味は呼び出した側の幅で変わる。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ArrayIndex {
    /// 番号。
    pub value: i32,
    /// 呼び出した側のポインタの幅。
    pub width: Word,
}

impl ArrayIndex {
    /// 番地の計算に使う 32 ビットの値。x64 の呼び出しの負の番号は、手前を指さないので `None`。
    ///
    /// # 契約
    /// - 後: x64 の負の番号だけが `None`。他は番号の 2 の補数の値 @test(only_a_wide_negative_index_has_no_offset)
    #[must_use]
    pub const fn offset(self) -> Option<u32> {
        match self.width {
            Word::Wide if self.value < 0 => None,
            Word::Wide | Word::Narrow => Some(self.value.cast_unsigned()),
        }
    }
}

impl FromArg for ArrayIndex {
    fn from_arg(word: u32) -> Self {
        Self { value: word.cast_signed(), width: Word::Narrow }
    }
}

impl Portable for ArrayIndex {
    const CLASS: Class = Class::Low;

    fn from_slot(slot: u64, width: Word) -> Result<Self, Lost> {
        Class::Low.word(slot).map(|word| Self { value: word.cast_signed(), width })
    }
}

/// 値で渡す GUID (16 バイトの構造体)。32 ビットの呼び出しでは四語、x64 では写しを指す番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuidValue {
    /// スタックに積まれた四語。
    Words([u32; 4]),
    /// 写しの番地。
    At(Va),
}

impl Portable for GuidValue {
    const CLASS: Class = Class::Full;
    const WORDS: usize = 4;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Class::Address.word(slot).map(|address| GuidValue::At(Va::new(address)))
    }

    fn from_words(words: &[u64], width: Word) -> Result<Self, Lost> {
        match *words {
            [slot] => Self::from_slot(slot, width),
            [a, b, c, d] => Ok(GuidValue::Words([Class::Single.word(a)?, Class::Single.word(b)?, Class::Single.word(c)?, Class::Single.word(d)?])),
            _ => Err(Lost::Nested("GUID")),
        }
    }
}
