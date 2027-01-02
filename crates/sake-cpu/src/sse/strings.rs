//! SSE4.2 の文字列の比較 (PCMPESTRM・PCMPESTRI・PCMPISTRM・PCMPISTRI) の計算。手順は Intel SDM の「String Compare」の節の通り:
//! 比べ方ごとに二つ目の欄ごとの答え (IntRes1) を作り、極性を掛けた答え (IntRes2) から番号か覆いを作る。

use sake_isa::Operands;

use crate::alu::{Update, low32};
use crate::inst::sse::Lane;
use crate::state::{Flags, Masked};

use super::lanes::{count, lane, signed, with_lane};

/// 命令の即値。ビット 0・1 は欄の形、2・3 は比べ方、4・5 は極性、6 は出力の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Control(pub u8);

/// 文字列を入れた 128 ビットと、そこから比べる欄の数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Text {
    /// 値。
    pub value: u128,
    /// 有効な欄の数 (欄の数まで)。
    pub length: u32,
}

impl Control {
    /// 欄の幅。
    #[must_use]
    const fn lane(self) -> Lane {
        if self.0 & 1 == 0 { Lane::B } else { Lane::W }
    }

    /// 欄の数。
    ///
    /// # 契約
    /// - 後: バイトなら 16、語なら 8 @test(string_comparisons_match_the_definitions)
    #[must_use]
    pub const fn elements(self) -> u32 {
        count(self.lane())
    }

    /// 欄の値 (符号つきの形なら符号を保つ)。
    fn value(self, text: u128, index: u32) -> i64 {
        let raw = lane(text, self.lane(), index);
        if self.0 & 2 == 0 { raw.cast_signed() } else { signed(self.lane(), raw) }
    }

    /// 終端の 0 の欄の番号 (無ければ欄の数) を長さにした文字列。
    ///
    /// # 契約
    /// - 後: 初めの 0 の欄の番号か、欄の数 @test(string_comparisons_match_the_definitions)
    #[must_use]
    pub fn terminated(self, value: u128) -> Text {
        let mut length = 0;
        while length < self.elements() && lane(value, self.lane(), length) != 0 {
            length = length.wrapping_add(1);
        }
        Text { value, length }
    }

    /// レジスタの長さ `count` の文字列。長さは絶対値で、欄の数まで。
    ///
    /// # 契約
    /// - 後: 長さは `count` の絶対値と欄の数の小さい方 @test(string_comparisons_match_the_definitions)
    #[must_use]
    pub fn counted(self, value: u128, count: i64) -> Text {
        // 欄の数まで切った値は 32 ビットに収まる。
        let length = low32(count.unsigned_abs().min(u64::from(self.elements())));
        Text { value, length }
    }

    /// 二つ目の欄 `at` の答え (極性を掛ける前)。
    fn aggregated(self, Operands { a, b }: Operands<Text>, at: u32) -> bool {
        let valid_b = at < b.length;
        let value = self.value(b.value, at);
        match self.0 >> 2 & 3 {
            // どれかと等しい。
            0 => valid_b && (0..a.length).any(|of| self.value(a.value, of) == value),
            // 範囲 (一つ目の偶数番と次の奇数番) のどれかに入る。
            1 => valid_b && (0..a.length / 2).any(|pair| {
                let low = pair.wrapping_mul(2);
                self.value(a.value, low) <= value && value <= self.value(a.value, low.wrapping_add(1))
            }),
            // 同じ位置どうしが等しい。両方が終わった後は等しい。
            2 => match (at < a.length, valid_b) {
                (true, true) => self.value(a.value, at) == value,
                (false, false) => true,
                (true, false) | (false, true) => false,
            },
            // `at` から一つ目の文字列が始まる。一つ目が終われば一致で、欄の外に出た分は比べない。
            _ => (0..self.elements().saturating_sub(at)).all(|of| {
                let from = at.wrapping_add(of);
                of >= a.length || from < b.length && self.value(a.value, of) == self.value(b.value, from)
            }),
        }
    }

    /// 極性を掛けた欄ごとの答え (IntRes2) と、フラグ。CF は答えが 0 でないか、ZF・SF は二つ目・一つ目が欄の数より短いか、OF は答えのビット 0。
    ///
    /// # 契約
    /// - 後: 欄の数のビットの答えとフラグの変更 (AF・PF は 0) @test(string_comparisons_match_the_definitions)
    #[must_use]
    pub fn compare(self, strings: Operands<Text>) -> (u16, Update) {
        let mut result = 0_u16;
        for at in 0..self.elements() {
            let found = self.aggregated(strings, at);
            let flipped = match self.0 >> 4 & 3 {
                1 => !found,
                3 => found != (at < strings.b.length),
                _ => found,
            };
            if flipped {
                result |= 1_u16.unbounded_shl(at);
            }
        }
        let set = [(result != 0, Flags::CF), (strings.b.length < self.elements(), Flags::ZF), (strings.a.length < self.elements(), Flags::SF), (result & 1 != 0, Flags::OF)];
        let value = set.iter().fold(0, |all, (on, flag)| if *on { all | flag } else { all });
        (result, Update::new(Masked { mask: Flags::STATUS, value }, 0))
    }

    /// 答えの立っている欄の番号 (ビット 6 が 0 なら下から、1 なら上から)。無ければ欄の数。
    ///
    /// # 契約
    /// - 後: 一番下か上の立ったビットの番号、`result` が 0 なら欄の数 @test(string_comparisons_match_the_definitions)
    #[must_use]
    pub const fn index(self, result: u16) -> u32 {
        match result.checked_ilog2() {
            None => self.elements(),
            Some(highest) => {
                if self.0 & 0x40 == 0 {
                    result.trailing_zeros()
                } else {
                    highest
                }
            }
        }
    }

    /// 答えの覆い (ビット 6 が 0 ならビットの並び、1 なら欄ごとの全ての 1)。
    ///
    /// # 契約
    /// - 後: 0 で広げた答えか、立ったビットの欄を全て 1 にした値 @test(string_comparisons_match_the_definitions)
    #[must_use]
    pub fn mask(self, result: u16) -> u128 {
        if self.0 & 0x40 == 0 {
            return u128::from(result);
        }
        let mut all = 0;
        for at in 0..self.elements() {
            if result.unbounded_shr(at) & 1 != 0 {
                all = with_lane(all, self.lane(), at, u64::MAX);
            }
        }
        all
    }
}
