//! 数え上げと、語の詰め方や番号の計算。

/// 累計に足す。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tally {
    /// これまでの数。
    pub sum: u64,
    /// 足す数。
    pub more: u64,
}

impl Tally {
    /// 和。
    ///
    /// # 契約
    /// - 後: `sum + more` (`u64` の最大で止める) @test(tests::tallies_and_spans_saturate)
    #[must_use]
    pub const fn total(self) -> u64 {
        self.sum.saturating_add(self.more)
    }
}

/// `from` から `to` まで。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Since {
    /// 前の値。
    pub from: u64,
    /// 後の値。
    pub to: u64,
}

impl Since {
    /// 進んだ量。
    ///
    /// # 契約
    /// - 後: `to - from` (`to` が前なら 0) @test(tests::tallies_and_spans_saturate)
    #[must_use]
    pub const fn passed(self) -> u64 {
        self.to.saturating_sub(self.from)
    }
}

/// 実行してよい命令の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allowance {
    /// 借りた実行権の数。
    pub granted: u64,
    /// 全体の上限。
    pub limit: u64,
    /// これまでに実行した数。
    pub used: u64,
}

impl Allowance {
    /// 今回の数。
    ///
    /// # 契約
    /// - 後: `granted` と、上限の残りの小さい方 @test(tests::a_budget_stays_under_both_limits)
    #[must_use]
    pub fn allowed(self) -> u64 {
        self.granted.min(self.limit.saturating_sub(self.used))
    }
}

/// 上位と下位の 16 ビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halves16 {
    /// 上位。
    pub high: u16,
    /// 下位。
    pub low: u16,
}

impl Halves16 {
    /// 上位と下位を詰めた語。
    ///
    /// # 契約
    /// - 後: `high * 65536 + low` @test(tests::halves_pack_into_words)
    #[must_use]
    pub fn word(self) -> u32 {
        u32::from(self.high) << 16 | u32::from(self.low)
    }
}

/// 下位と上位の 32 ビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Halves32 {
    /// 下位。
    pub low: u32,
    /// 上位。
    pub high: u32,
}

impl Halves32 {
    /// 下位と上位を詰めた 64 ビットの語。
    ///
    /// # 契約
    /// - 後: `high * 2^32 + low` @test(tests::halves_pack_into_words)
    #[must_use]
    pub fn quad(self) -> u64 {
        u64::from(self.high) << 32 | u64::from(self.low)
    }
}

/// `value` を `unit` の倍数へ切り上げる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundUp {
    /// 切り上げる値。
    pub value: u32,
    /// 単位。
    pub unit: u32,
}

impl RoundUp {
    /// 切り上げた値。
    ///
    /// # 契約
    /// - 拒む: `unit` が 0 か、32 ビットに収まらなければ `None`
    /// - 後: `value` 以上で最も小さい `unit` の倍数 @test(tests::rounding_up_reaches_the_next_multiple)
    #[must_use]
    pub const fn apply(self) -> Option<u32> {
        match self.value.checked_next_multiple_of(self.unit) {
            Some(rounded) => Some(rounded),
            None => None,
        }
    }
}

/// `value` を `align` (2 の冪) の倍数へ切り下げる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RoundDown {
    /// 切り下げる値。
    pub value: u32,
    /// 揃え。
    pub align: u32,
}

impl RoundDown {
    /// 切り下げた値。
    ///
    /// # 契約
    /// - 前: `align` は 2 の冪 @caller
    /// - 後: `value` 以下で最も大きい `align` の倍数 @test(tests::rounding_down_reaches_the_last_multiple)
    #[must_use]
    pub const fn apply(self) -> u32 {
        self.value & !self.align.wrapping_sub(1)
    }
}

/// 4 の倍数のハンドルの数値と、表の添字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Numbered(pub u32);

impl Numbered {
    /// 数値の下位 2 ビットを除いた 4 の単位から 1 を引いた添字。
    ///
    /// # 契約
    /// - 拒む: 4 未満なら `None`
    /// - 後: `value / 4 - 1` @test(tests::handles_and_indexes_agree)
    #[must_use]
    pub const fn index(self) -> Option<u32> {
        (self.0 >> 2).checked_sub(1)
    }

    /// 添字 `index` の数値。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `(index + 1) * 4` で、[`Numbered::index`] の逆 @test(tests::handles_and_indexes_agree)
    #[must_use]
    pub const fn of_index(index: u32) -> Option<u32> {
        match index.checked_add(1) {
            Some(next) => next.checked_mul(4),
            None => None,
        }
    }
}

/// `mask` の `index` 番のビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bit {
    /// 語。
    pub mask: u8,
    /// ビットの番号。
    pub index: u8,
}

impl Bit {
    /// 立っているか。
    ///
    /// # 契約
    /// - 後: `index` が 8 未満で、そのビットが 1 のときだけ真 @test(tests::a_bit_is_read_at_its_index)
    #[must_use]
    pub const fn is_set(self) -> bool {
        self.index < 8 && (self.mask >> (self.index & 7)) & 1 == 1
    }
}

/// 二つのマスクの共通の部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Common {
    /// 片方。
    pub one: u8,
    /// もう片方。
    pub other: u8,
}

impl Common {
    /// 両方に立つビット。
    ///
    /// # 契約
    /// - 後: `one` と `other` の両方に立つビットだけ @test(tests::common_bits_are_in_both)
    #[must_use]
    pub const fn mask(self) -> u8 {
        self.one & self.other
    }
}

/// 64 ビットの集まりから `mask` を除く。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Without {
    /// 元の集まり。
    pub bits: u64,
    /// 除くビット。
    pub mask: u64,
}

impl Without {
    /// 除いた集まり。
    ///
    /// # 契約
    /// - 後: `mask` のビットは 0、他は `bits` のまま @test(tests::removed_members_are_gone)
    #[must_use]
    pub const fn apply(self) -> u64 {
        self.bits & !self.mask
    }
}

/// PCM の音の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pcm {
    /// 一秒の標本の数。
    pub rate: u32,
    /// チャンネルの数。
    pub channels: u16,
    /// 一標本のバイト数。
    pub sample_bytes: u16,
}

impl Pcm {
    /// 一秒のバイト数。
    ///
    /// # 契約
    /// - 後: `rate * channels * sample_bytes` (32 ビットの最大で止める) @test(tests::a_second_of_sound_has_every_sample)
    #[must_use]
    pub fn bytes_per_second(self) -> u32 {
        self.rate.saturating_mul(u32::from(self.channels)).saturating_mul(u32::from(self.sample_bytes))
    }
}

/// 10 進の数字を読み進める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decimal {
    /// これまでの値。
    pub value: u32,
    /// 次の数字の文字 (`0` から `9`)。
    pub digit: u8,
}

impl Decimal {
    /// 数字を一つ足した値。
    ///
    /// # 契約
    /// - 前: `digit` は `0` から `9` の文字 @caller
    /// - 後: `value * 10 + 数` を 32 ビットで回り込ませた値 @test(tests::digits_read_as_a_wrapping_number)
    #[must_use]
    pub fn read(self) -> u32 {
        self.value.wrapping_mul(10).wrapping_add(u32::from(self.digit.wrapping_sub(b'0')))
    }
}

/// 番地に結び付けた印。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stamp {
    /// 印の元。
    pub magic: u32,
    /// 置いた番地。
    pub at: u32,
}

impl Stamp {
    /// 印の値。
    ///
    /// # 契約
    /// - 後: `magic` と `at` の排他的論理和で、番地が違えば値も違う @test(tests::stamps_differ_by_address)
    #[must_use]
    pub const fn value(self) -> u32 {
        self.magic ^ self.at
    }
}

/// 二つ並べた領域の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Twice(pub u32);

impl Twice {
    /// 二つぶん。
    ///
    /// # 契約
    /// - 後: 2 倍 (32 ビットの最大で止める) @test(tests::twice_is_the_sum_with_itself)
    #[must_use]
    pub const fn total(self) -> u32 {
        self.0.saturating_mul(2)
    }
}

/// 幅の揃った要素の並び。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cells {
    /// 要素の数。
    pub count: usize,
    /// 一つのバイト数。
    pub width: usize,
}

impl Cells {
    /// 全体のバイト数。
    ///
    /// # 契約
    /// - 後: `count * width` (`usize` の最大で止める) @test(tests::cells_take_their_width_each)
    #[must_use]
    pub const fn bytes(self) -> usize {
        self.count.saturating_mul(self.width)
    }

    /// 終わりの要素を一つ足した全体のバイト数。
    ///
    /// # 契約
    /// - 後: `(count + 1) * width` (`usize` の最大で止める) @test(tests::cells_take_their_width_each)
    #[must_use]
    pub const fn terminated_bytes(self) -> usize {
        self.count.saturating_add(1).saturating_mul(self.width)
    }
}

/// 容量と、使った分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Room {
    /// 容量。
    pub capacity: usize,
    /// 使った分。
    pub used: usize,
}

impl Room {
    /// 残り。
    ///
    /// # 契約
    /// - 後: `capacity - used` (使い過ぎなら 0) @test(tests::room_left_is_what_is_not_used)
    #[must_use]
    pub const fn left(self) -> usize {
        self.capacity.saturating_sub(self.used)
    }
}

/// 全体と、済んだ分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remaining {
    /// 全体。
    pub total: u32,
    /// 済んだ分。
    pub done: u32,
}

impl Remaining {
    /// 残り。
    ///
    /// # 契約
    /// - 後: `total - done` (超えていれば 0) @test(tests::the_remainder_is_what_is_not_done)
    #[must_use]
    pub const fn left(self) -> u32 {
        self.total.saturating_sub(self.done)
    }
}

/// 32 ビットの語の下位と上位の 16 ビット。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Word(pub u32);

impl Word {
    /// 下位 16 ビット。
    ///
    /// # 契約
    /// - 後: 65536 で割った余り @test(tests::a_word_splits_into_its_halves)
    #[must_use]
    pub const fn low(self) -> u32 {
        self.0 & 0xFFFF
    }

    /// 上位 16 ビット。
    ///
    /// # 契約
    /// - 後: 65536 で割った商 @test(tests::a_word_splits_into_its_halves)
    #[must_use]
    pub const fn high(self) -> u32 {
        self.0 >> 16
    }

    /// 下位 8 ビット。
    ///
    /// # 契約
    /// - 後: 256 で割った余り @test(tests::a_word_splits_into_its_halves)
    #[must_use]
    pub const fn low_byte(self) -> u32 {
        self.0 & 0xFF
    }
}

#[cfg(test)]
mod tests;
