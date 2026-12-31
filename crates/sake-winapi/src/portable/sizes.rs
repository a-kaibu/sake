//! ポインタの幅の数の引数。

use super::{Class, Lost, Portable};
use crate::args::{FromArg, Hcrypt};
use crate::word::Word;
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

/// 倍精度の小数のビット列。32 ビットの呼び出しでは二語。x64 の呼び出しでは XMM レジスタで渡るので、32 ビットだけの行 (narrow) の
/// 引数にする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DoubleBits(pub u64);

impl Portable for DoubleBits {
    const CLASS: Class = Class::Full;
    const WORDS: usize = 2;

    fn from_slot(slot: u64, _: Word) -> Result<Self, Lost> {
        Ok(DoubleBits(slot))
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
