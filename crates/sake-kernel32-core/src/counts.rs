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

/// 64 ビットの語の下位と上位。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Quad(pub u64);

impl Quad {
    /// 下位と上位の 32 ビット。
    ///
    /// # 契約
    /// - 後: [`Halves32::quad`] の逆 @test(tests::a_quad_splits_into_its_halves)
    #[must_use]
    pub const fn halves(self) -> Halves32 {
        let [a, b, c, d, e, f, g, h] = self.0.to_le_bytes();
        Halves32 { low: u32::from_le_bytes([a, b, c, d]), high: u32::from_le_bytes([e, f, g, h]) }
    }
}

/// 長さと、足す長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Grown {
    /// これまでの長さ。
    pub len: usize,
    /// 足す長さ。
    pub more: usize,
}

impl Grown {
    /// 足した長さ。
    ///
    /// # 契約
    /// - 後: `len + more` (`usize` の最大で止める) @test(tests::grown_lengths_add_up)
    #[must_use]
    pub const fn total(self) -> usize {
        self.len.saturating_add(self.more)
    }
}

/// 表の先頭と、要素の番号と幅。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot {
    /// 表の先頭の番地。
    pub table: u32,
    /// 要素の番号。
    pub index: u32,
    /// 要素の幅。
    pub width: u32,
}

impl Slot {
    /// 要素の番地。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `table + index * width` @test(tests::a_slot_is_found_at_its_index)
    #[must_use]
    pub const fn address(self) -> Option<u32> {
        match self.index.checked_mul(self.width) {
            Some(offset) => self.table.checked_add(offset),
            None => None,
        }
    }
}

/// 要素の数と、一つが取る単位の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Units {
    /// 要素の数。
    pub count: usize,
    /// 一つが取る単位の数。
    pub per: usize,
}

impl Units {
    /// 単位の総数。
    ///
    /// # 契約
    /// - 拒む: `usize` に収まらなければ `None`
    /// - 後: `count * per` @test(tests::units_count_every_element)
    #[must_use]
    pub const fn total(self) -> Option<usize> {
        self.count.checked_mul(self.per)
    }
}

/// 右へずらす語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shifted {
    /// 語。
    pub value: u32,
    /// ずらすビット数。
    pub by: u32,
}

impl Shifted {
    /// 右へずらした語。
    ///
    /// # 契約
    /// - 拒む: `by` が 32 以上なら `None`
    /// - 後: `value` を 2 の `by` 乗で割った商 @test(tests::shifting_right_divides_by_a_power_of_two)
    #[must_use]
    pub const fn right(self) -> Option<u32> {
        self.value.checked_shr(self.by)
    }
}

/// クラスタで数える容量。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Clusters {
    /// クラスタの数。
    pub clusters: u32,
    /// クラスタのセクタの数。
    pub sectors: u32,
    /// セクタのバイト数。
    pub bytes: u32,
}

impl Clusters {
    /// 全体のバイト数。
    ///
    /// # 契約
    /// - 後: 三つの積 (`u64` の最大で止める) @test(tests::clusters_hold_all_their_bytes)
    #[must_use]
    pub fn total(self) -> u64 {
        u64::from(self.clusters).saturating_mul(u64::from(self.sectors)).saturating_mul(u64::from(self.bytes))
    }
}

/// 番号のポインタを、決まった値で混ぜる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Scrambled {
    /// 語。
    pub value: u32,
    /// 混ぜる値。
    pub cookie: u32,
}

impl Scrambled {
    /// 混ぜた語 (EncodePointer)。
    ///
    /// # 契約
    /// - 後: `value` と `cookie` の排他的論理和を `cookie` の下位 5 ビットだけ右へ回した語 @test(tests::decoding_undoes_encoding)
    #[must_use]
    pub const fn encoded(self) -> u32 {
        (self.value ^ self.cookie).rotate_right(self.cookie & 0x1F)
    }

    /// 混ぜる前の語 (DecodePointer)。
    ///
    /// # 契約
    /// - 後: [`Scrambled::encoded`] の逆 @test(tests::decoding_undoes_encoding)
    #[must_use]
    pub const fn decoded(self) -> u32 {
        self.value.rotate_left(self.cookie & 0x1F) ^ self.cookie
    }
}

/// 経った時間を `step` の刻みに揃える。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stepped {
    /// 時間。
    pub ticks: u64,
    /// 刻み。
    pub step: u64,
}

impl Stepped {
    /// 刻みの下へ揃えた時間。
    ///
    /// # 契約
    /// - 後: `ticks` 以下で最も大きい `step` の倍数 (`step` が 0 なら `ticks`) @test(tests::a_stepped_time_is_a_multiple)
    #[must_use]
    pub const fn floor(self) -> u64 {
        match self.ticks.checked_rem(self.step) {
            Some(over) => self.ticks.saturating_sub(over),
            None => self.ticks,
        }
    }
}

/// 版の番号 (major、minor、build)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packed {
    /// 大きい版の番号。
    pub major: u32,
    /// 小さい版の番号。
    pub minor: u32,
    /// ビルドの番号。
    pub build: u32,
}

impl Packed {
    /// GetVersion の語。
    ///
    /// # 契約
    /// - 前: `major` と `minor` は 256 未満、`build` は 65536 未満 @caller
    /// - 後: 下位のバイトから major、minor、上位の 16 ビットが build @test(tests::a_packed_version_keeps_its_parts)
    #[must_use]
    pub const fn word(self) -> u32 {
        (self.build << 16) | (self.minor << 8) | self.major
    }
}

/// 割る単位の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Per {
    /// 量。
    pub value: u64,
    /// 一つの単位の量。
    pub unit: u64,
}

impl Per {
    /// 単位が丸ごと入る数。
    ///
    /// # 契約
    /// - 後: `value` を `unit` で割った商 (`unit` が 0 なら 0) @test(tests::whole_units_fit_in_the_value)
    #[must_use]
    pub const fn whole(self) -> u64 {
        if let Some(whole) = self.value.checked_div(self.unit) {
            return whole;
        }
        0
    }
}

/// 同じ量を何回か。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Times {
    /// 量。
    pub value: u64,
    /// 回数。
    pub times: u32,
}

impl Times {
    /// 全部の量。
    ///
    /// # 契約
    /// - 後: 積 (`u64` の最大で止める) @test(tests::times_add_up_the_same_amount)
    #[must_use]
    pub fn total(self) -> u64 {
        self.value.saturating_mul(u64::from(self.times))
    }
}

/// 終わりの 0 を足し、最小の数に満たした要素の大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Terminated {
    /// 要素の数。
    pub count: u32,
    /// 最小の要素の数。
    pub least: u32,
    /// 一つの幅。
    pub width: u32,
}

impl Terminated {
    /// 大きさ。
    ///
    /// # 契約
    /// - 拒む: 32 ビットに収まらなければ `None`
    /// - 後: `max(count + 1, least) * width` @test(tests::a_terminated_block_has_room_for_the_zero)
    #[must_use]
    pub fn size(self) -> Option<u32> {
        self.count.checked_add(1).map(|count| count.max(self.least)).and_then(|count| count.checked_mul(self.width))
    }
}

/// 最小の長さに満たして後ろに足した長さ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Padded {
    /// 中身の長さ。
    pub len: usize,
    /// 最小の長さ。
    pub least: usize,
    /// 後ろに足す長さ。
    pub more: usize,
}

impl Padded {
    /// 長さ。
    ///
    /// # 契約
    /// - 拒む: `usize` に収まらなければ `None`
    /// - 後: `max(len, least) + more` @test(tests::padding_never_shrinks)
    #[must_use]
    pub fn total(self) -> Option<usize> {
        self.len.max(self.least).checked_add(self.more)
    }
}

/// ページの中の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InPage(pub u32);

impl InPage {
    /// そのページの残りのバイト数。
    ///
    /// # 契約
    /// - 後: 次のページの先頭までの数 (1 から 4096) @test(tests::the_rest_of_a_page_ends_at_the_next)
    #[must_use]
    pub const fn rest(self) -> u32 {
        crate::memory::pages::PAGE.saturating_sub(self.0 & 0xFFF)
    }
}

/// ビットの番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BitAt(pub u32);

impl BitAt {
    /// その番号のビットだけが立つ語。
    ///
    /// # 契約
    /// - 後: 番号を 32 で割った余りの位置のビット @test(tests::a_bit_mask_has_one_bit)
    #[must_use]
    pub const fn mask(self) -> u32 {
        1u32.wrapping_shl(self.0)
    }
}

/// 10 進の数字を 16 ビットで読み進める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Digit16 {
    /// これまでの値。
    pub value: u16,
    /// 次の数字の文字 (`0` から `9`)。
    pub digit: u8,
}

impl Digit16 {
    /// 数字を一つ足した値。
    ///
    /// # 契約
    /// - 前: `digit` は `0` から `9` の文字 @caller
    /// - 拒む: 16 ビットに収まらなければ `None`
    /// - 後: `value * 10 + 数` @test(tests::short_digits_stop_at_their_limit)
    #[must_use]
    pub fn read(self) -> Option<u16> {
        self.value.checked_mul(10)?.checked_add(u16::from(self.digit.wrapping_sub(b'0')))
    }
}

/// 10 進の上の桁と下の桁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tens {
    /// 上の桁。
    pub first: u32,
    /// 下の桁。
    pub second: u32,
}

impl Tens {
    /// 二桁の値。
    ///
    /// # 契約
    /// - 後: `first * 10 + second` (32 ビットの最大で止める) @test(tests::tens_and_ones_make_a_number)
    #[must_use]
    pub const fn value(self) -> u32 {
        self.first.saturating_mul(10).saturating_add(self.second)
    }
}

/// 番号の下の 16 ビットの 16 進の 4 桁。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hex4(pub u32);

impl Hex4 {
    /// 上の桁から順の小文字の 16 進。
    ///
    /// # 契約
    /// - 後: 下の 16 ビットを 4 桁にした文字 (0-9a-f) @test(tests::hex_digits_match_the_formatter)
    #[must_use]
    pub fn digits(self) -> [u8; 4] {
        let [low, high, _, _] = self.0.to_le_bytes();
        let digit = |nibble: u8| match nibble & 0xF {
            decimal @ 0..=9 => b'0'.wrapping_add(decimal),
            // b'W' は b'a' より 10 小さい。
            letter => b'W'.wrapping_add(letter),
        };
        [digit(high >> 4), digit(high), digit(low >> 4), digit(low)]
    }
}

#[cfg(test)]
mod tests;
