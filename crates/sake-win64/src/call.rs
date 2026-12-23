//! 64 ビットの呼び出しを、32 ビットの stdcall の呼び出しにする計算。
//!
//! 引数は [`types`](crate::types) の表の種類の通りに狭め、形の変わる値を指す番地には写しを作る。どこを読み書きするかだけを答え、メモリには
//! 触れない (読み書きは呼ぶ側が行う)。

use crate::types::{Count, Direction, Function, Kind, Lost, Pointed, Value, narrow_word, widen_word};

/// 写しの一つの長さの上限 (バイト)。写しは 32 ビットのスタックに置く。
const MAX_COPY: usize = 0x1_0000;

/// 形の変わる値の並びの写し。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Copy {
    /// 64 ビットの形の値がある番地。
    pub at: u32,
    /// 値の種類。
    pub kind: Kind,
    /// 数。
    pub count: usize,
    /// 関数の使い方。
    pub direction: Direction,
}

/// 32 ビットの関数に積む引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arg {
    /// 一語。
    Word(u32),
    /// 二語 (下位が先)。
    Long(u64),
    /// 番地にある値を、そのまま積む (64 ビットでは 8 バイトを超える値を番地で渡す)。
    Inline {
        /// 番地。
        at: u32,
        /// 長さ (バイト)。
        len: usize,
    },
    /// 写しを作り、その番地を積む。
    Copy(Copy),
}

/// 大きさ `len` の、どちらの幅でも同じ値 `value` を積む形。
///
/// # 契約
/// - 拒む: 番地で渡す大きさの値で、番地が 32 ビットに収まらなければ [`Lost::Large`] @test(sake-win64::call tests::values_are_pushed_by_size)
/// - 後: 4 バイトまでは一語、8 バイトは二語、他は番地にある値 @test(sake-win64::call tests::values_are_pushed_by_size)
///
/// 篩型で絞らない: 値はどれでも (収まらなければ断る)
#[flux_rs::spec(fn(usize, u64) -> Result<Arg, Lost>)]
fn same(len: usize, value: u64) -> Result<Arg, Lost> {
    Ok(match len {
        1 | 2 | 4 => Arg::Word(low(value)),
        8 => Arg::Long(value),
        _ => Arg::Inline { at: narrow_word(Kind::Pointer, value)?, len },
    })
}

/// `value` の下の 32 ビット。
///
/// # 契約
/// - 後: 下の 32 ビット @test(sake-win64::call tests::values_are_pushed_by_size)
///
/// 篩型で絞らない: 値はどれでも (半分を取るだけ)
#[flux_rs::spec(fn(u64) -> u32)]
const fn low(value: u64) -> u32 {
    let [a, b, c, d, _, _, _, _] = value.to_le_bytes();
    u32::from_le_bytes([a, b, c, d])
}

/// 関数 `function` の 64 ビットの引数 `values` (小数の引数は XMM の下の 64 ビット) を、32 ビットの関数に積む引数にする。
///
/// # 契約
/// - 拒む: 引数の数が違えば [`Lost::Length`]。32 ビットに収まらない値、写せない番地、割り切れない長さか長すぎる並びなら [`Lost`] @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
/// - 後: 書いた順の引数。写しの長さをバイトで持つ引数は、32 ビットの形の長さになる @test(sake-win64::call tests::copies_follow_the_count)
///
/// 篩型で絞らない: 値はどれでも (収まらなければ断る)
#[flux_rs::spec(fn(&Function, &[u64]) -> Result<Vec<Arg>, Lost>)]
pub fn lower(function: &Function, values: &[u64]) -> Result<Vec<Arg>, Lost> {
    if values.len() != function.params.len() {
        return Err(Lost::Length);
    }
    let number = |at: usize| values.get(at).copied().map(low).and_then(|value| usize::try_from(value).ok()).ok_or(Lost::Length);
    let mut lowered = Vec::new();
    let mut lengths = Vec::new();
    for (param, value) in function.params.iter().zip(values) {
        lowered.push(match *param {
            Value::Word | Value::Single => Arg::Word(low(*value)),
            Value::Double => Arg::Long(*value),
            Value::Plain(Kind::Same(len)) => same(len, *value)?,
            Value::Plain(kind) => Arg::Word(narrow_word(kind, *value)?),
            Value::Pointed(_) if *value == 0 => Arg::Word(0),
            Value::Pointed(Pointed { direction, to, count }) => {
                let (narrow, wide) = to.sizes().ok_or(Lost::Length)?;
                let count = match count {
                    Count::One => 1,
                    Count::Param(at) => number(at)?,
                    Count::Bytes(at) => {
                        let bytes = number(at)?;
                        let count = bytes.checked_div(wide).filter(|count| count.checked_mul(wide) == Some(bytes)).ok_or(Lost::Length)?;
                        lengths.push((at, count.checked_mul(narrow).ok_or(Lost::Length)?));
                        count
                    }
                };
                if count.checked_mul(wide).is_none_or(|bytes| bytes > MAX_COPY) {
                    return Err(Lost::Length);
                }
                Arg::Copy(Copy { at: narrow_word(Kind::Pointer, *value)?, kind: to, count, direction })
            }
        });
    }
    for (at, bytes) in lengths {
        *lowered.get_mut(at).ok_or(Lost::Length)? = Arg::Word(u32::try_from(bytes).map_err(|_| Lost::Length)?);
    }
    Ok(lowered)
}

/// 32 ビットの関数の答え (EAX と EDX) を、RAX の値にする。
///
/// # 契約
/// - 拒む: 答えが無いか、小数か、形の変わる値を指す番地なら `None` @test(sake-win64::call tests::answers_are_widened)
/// - 後: 4 バイトまでの整数は上を 0 にし、8 バイトの値は EDX が上、大きさの -1 は幅いっぱいの -1、他は [`widen_word`] @test(sake-win64::call tests::answers_are_widened)
///
/// 篩型で絞らない: 値はどれでも (幅を広げるだけ)
#[flux_rs::spec(fn(Option<Value>, u32, u32) -> Option<u64>)]
#[must_use]
pub fn answer(value: Option<Value>, eax: u32, edx: u32) -> Option<u64> {
    match value? {
        Value::Word => Some(u64::from(eax)),
        Value::Plain(Kind::Same(8)) => Some(u64::from(edx) << 32 | u64::from(eax)),
        // 大きさの答えの -1 は失敗の印 (HeapSize)。32 ビットの大きさには無い値なので、幅いっぱいの -1 にする。
        Value::Plain(Kind::Unsigned) => Some(if eax == u32::MAX { u64::MAX } else { u64::from(eax) }),
        Value::Plain(kind) => Some(widen_word(kind, eax)),
        Value::Single | Value::Double | Value::Pointed(_) => None,
    }
}

impl Copy {
    /// 32 ビットと 64 ビットの長さ (バイト)。
    ///
    /// # 契約
    /// - 拒む: 表に無い構造体なら [`Lost::Length`]
    /// - 後: 一つの大きさと数の積 @test(sake-win64::call tests::copies_follow_the_count)
    ///
    /// 篩型で絞らない: 長さは表の値のまま
    #[flux_rs::spec(fn(&Copy) -> Result<(usize, usize), Lost>)]
    pub fn lengths(&self) -> Result<(usize, usize), Lost> {
        let (narrow, wide) = self.kind.sizes().ok_or(Lost::Length)?;
        Ok((narrow.checked_mul(self.count).ok_or(Lost::Length)?, wide.checked_mul(self.count).ok_or(Lost::Length)?))
    }

    /// 関数へ渡す写し。`wide` は番地にある 64 ビットの形の並び。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、写せない値があれば [`Lost`] @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    /// - 後: 32 ビットの形の並び。書くだけの関数へは 0 (番地の先はまだ値でない) @test(sake-win64::call tests::copies_come_back)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ断る)
    #[flux_rs::spec(fn(&Copy, &[u8]) -> Result<Vec<u8>, Lost>)]
    pub fn narrowed(&self, wide: &[u8]) -> Result<Vec<u8>, Lost> {
        let (narrow_len, wide_len) = self.lengths()?;
        if wide.len() != wide_len {
            return Err(Lost::Length);
        }
        if self.direction == Direction::Write || self.count == 0 {
            return Ok(vec![0; narrow_len]);
        }
        let mut out = Vec::new();
        for one in wide.chunks_exact(wide_len.checked_div(self.count).ok_or(Lost::Length)?) {
            out.extend(self.kind.narrowed(one)?);
        }
        Ok(out)
    }

    /// 関数が書いた写し `narrow` を、番地にあった 64 ビットの形の並び `wide` へ戻す。
    ///
    /// # 契約
    /// - 拒む: 長さが違うか、写せない値があれば [`Lost`] @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    /// - 後: 欄は広げた値、欄の間は変えない @test(sake-win64::call tests::copies_come_back)
    /// - 変える: wide
    /// - 失敗: 変えうる wide — 写せない値の前は写してある @test(sake-win64::call tests::what_cannot_be_lowered_is_named)
    ///
    /// 篩型で絞らない: 値はどれでも (合わなければ断る)
    #[flux_rs::spec(fn(&Copy, &[u8], &mut [u8]) -> Result<(), Lost>)]
    pub fn widened(&self, narrow: &[u8], wide: &mut [u8]) -> Result<(), Lost> {
        if self.lengths()? != (narrow.len(), wide.len()) {
            return Err(Lost::Length);
        }
        if self.count == 0 {
            return Ok(());
        }
        let sizes = self.kind.sizes().ok_or(Lost::Length)?;
        for (index, from) in narrow.chunks_exact(sizes.0).enumerate() {
            let start = index.saturating_mul(sizes.1);
            self.kind.widened(from, wide.get_mut(start..start.saturating_add(sizes.1)).ok_or(Lost::Length)?)?;
        }
        Ok(())
    }
}
