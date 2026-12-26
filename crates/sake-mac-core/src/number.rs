//! `strtol` の仲間の計算: 文字列の先頭の数を読む。ゲストのメモリを知らない。
//!
//! 読み方は C の `strtol` で、知らない基数と数字の無い形は macOS の答え (kikizake の組 `dynamic`) のとおり `EINVAL`。

use sake_num::{Absent, OrAbsent as _};

/// errno の `EINVAL` と `ERANGE`。
pub const INVALID: u8 = 22;
/// errno の `ERANGE`。
pub const RANGE: u8 = 34;

/// 読んだ結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Number {
    /// 数字の表す大きさ。64 ビットを超えたら [`Number::over`]。
    magnitude: u64,
    over: bool,
    negative: bool,
    /// 読み終えた位置 (終わりを指すポインタの、文字列の先頭からの距離)。何も変えられなければ 0。
    pub end: usize,
    /// 数を読めなかった (知らない基数か、数字が無い)。
    none: bool,
}

/// 読んだ値と、errno に書く値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value {
    /// RAX に置く 64 ビット。
    pub bits: u64,
    /// errno に書く値 (成功は書かない)。
    pub errno: Option<u8>,
}

impl Number {
    fn errno(self, over: bool) -> Option<u8> {
        if over { Some(RANGE) } else { self.none.then_some(INVALID) }
    }

    /// `long` の値 (`strtol`・`atol`・`atoi`)。収まらなければ端の値。
    ///
    /// # 契約
    /// - 後: 収まる数はその値、超える数は端の値と `ERANGE` @test(numbers_read_back)
    #[must_use]
    pub fn signed(self) -> Value {
        // (負の数は、大きさが 2^63 まで収まる)
        let limit = if self.negative { 1 << 63 } else { u64::MAX >> 1 };
        let over = self.over || self.magnitude > limit;
        let magnitude = if over { limit } else { self.magnitude };
        let bits = if self.negative { magnitude.wrapping_neg() } else { magnitude };
        Value { bits, errno: self.errno(over) }
    }

    /// `unsigned long` の値 (`strtoul`)。`-` は値を 2 の補数にする。
    ///
    /// # 契約
    /// - 後: 収まる数はその値 (`-` なら補数)、超える数は `ULONG_MAX` と `ERANGE` @test(numbers_read_back)
    #[must_use]
    pub fn unsigned(self) -> Value {
        let bits = if self.over { u64::MAX } else if self.negative { self.magnitude.wrapping_neg() } else { self.magnitude };
        Value { bits, errno: self.errno(self.over) }
    }
}

/// `text` (0 の手前まで) の先頭の数を `base` (0 は書き方で決まる) で読む。
///
/// # 契約
/// - 後: 空白、符号、`0x` (基数 0 か 16 で、後ろが 16 進の数字)、数字の順に読み、`end` は最後の数字の後ろ。
///   数字が無いか基数が 2..=36 でなければ `end` は 0 @test(numbers_read_back)
///
/// 篩型で絞らない: どの文字列と基数でも
#[must_use]
pub fn read(text: &[u8], base: i32) -> Number {
    const NONE: Number = Number { magnitude: 0, over: false, negative: false, end: 0, none: true };
    let spaces = text.iter().take_while(|byte| matches!(byte, b' ' | 9..=13)).count();
    let after = text.get(spaces..).absent(Absent::PastEnd, &[]);
    let negative = after.first() == Some(&b'-');
    let signed = match after.first() {
        Some(b'+' | b'-') => after.get(1..).absent(Absent::PastEnd, &[]),
        _ => after,
    };
    let hex = signed.first() == Some(&b'0') && matches!(signed.get(1), Some(b'x' | b'X'));
    let prefixed = hex && signed.get(2).is_some_and(u8::is_ascii_hexdigit);
    let (base, digits) = match base {
        0 | 16 if prefixed => (16, signed.get(2..).absent(Absent::PastEnd, &[])),
        0 if signed.first() == Some(&b'0') => (8, signed),
        0 => (10, signed),
        other => (other, signed),
    };
    let Some(base) = u32::try_from(base).ok().filter(|base| (2..=36).contains(base)) else {
        return NONE;
    };
    let mut count = 0_usize;
    let mut magnitude = 0_u64;
    let mut over = false;
    for digit in digits.iter().map_while(|byte| char::from(*byte).to_digit(base)) {
        count = count.saturating_add(1);
        match magnitude.checked_mul(u64::from(base)).and_then(|value| value.checked_add(u64::from(digit))) {
            Some(value) => magnitude = value,
            None => over = true,
        }
    }
    if count == 0 {
        return NONE;
    }
    let end = text.len().saturating_sub(digits.len()).saturating_add(count);
    Number { magnitude, over, negative, end, none: false }
}

#[cfg(test)]
mod tests;

#[cfg(kani)]
mod proofs;
