//! MCI の時の単位 (MCI_FORMAT_*) と、位置の直し方。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;

/// 位置と長さの単位 (MCI_FORMAT_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Unit {
    /// ミリ秒 (MCI_FORMAT_MILLISECONDS)。
    #[save(1)]
    Millis,
    /// バイト (MCI_FORMAT_BYTES)。
    #[save(2)]
    Bytes,
    /// フレーム (MCI_FORMAT_SAMPLES)。
    #[save(3)]
    Samples,
}

impl Unit {
    /// MCI_FORMAT_* の番号の単位。
    ///
    /// # 契約
    /// - 拒む: WAVE の装置に無い番号なら `None`
    /// - 後: 0 はミリ秒、8 はバイト、9 はフレーム @kani(mci_units)
    ///
    /// 篩型で絞らない: 番号はどの値でも (比べるだけ)
    #[must_use]
    pub const fn of(word: u32) -> Option<Unit> {
        match word {
            0 => Some(Unit::Millis),
            8 => Some(Unit::Bytes),
            9 => Some(Unit::Samples),
            _ => None,
        }
    }

    /// MCI_FORMAT_* の番号。
    ///
    /// # 契約
    /// - 後: [`Unit::of`] で同じ単位に戻る番号 @kani(mci_units)
    ///
    /// 篩型で絞らない: どの単位でも (番号を選ぶだけ)
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Unit::Millis => 0,
            Unit::Bytes => 8,
            Unit::Samples => 9,
        }
    }

    /// status の time format の答え。
    ///
    /// # 契約
    /// - 後: 単位の英語の名前 @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: どの単位でも (名前を選ぶだけ)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Unit::Millis => "milliseconds",
            Unit::Bytes => "bytes",
            Unit::Samples => "samples",
        }
    }

    /// `bytes` バイトの位置を、この単位にする。`rate` は一秒のバイト数、`block` は一フレームのバイト数。
    ///
    /// # 契約
    /// - 後: バイトはそのまま、フレームは切り捨て、ミリ秒は最も近い整数 (半分は切り上げ)。32 ビットの上限で止まる @kani(mci_positions) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (0 の割る数は 1 として割る)
    #[must_use]
    pub fn measure(self, bytes: u32, rate: u32, block: u32) -> u32 {
        match self {
            Unit::Millis => scaled(bytes, 1000, rate),
            Unit::Bytes => bytes,
            Unit::Samples => bytes.checked_div(block).absent(Absent::DividedByZero, bytes),
        }
    }

    /// この単位の `value` の位置のバイト。
    ///
    /// # 契約
    /// - 後: ミリ秒は最も近いバイト (半分は切り上げ)、フレームは掛け、フレームの初めへ切り捨てる。32 ビットの上限で止まる @kani(mci_positions) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 値はどれでも (上限で止まる)
    #[must_use]
    pub fn place(self, value: u32, rate: u32, block: u32) -> u32 {
        let bytes = match self {
            Unit::Millis => scaled(value, rate, 1000),
            Unit::Bytes => value,
            Unit::Samples => value.saturating_mul(block),
        };
        bytes.saturating_sub(bytes.checked_rem(block).absent(Absent::DividedByZero, 0))
    }
}

/// `value * times / over` の最も近い整数。
///
/// # 契約
/// - 後: 半分は切り上げた商。割る数が 0 なら 0、32 ビットに収まらなければ上限 @kani(mci_positions)
///
/// 篩型で絞らない: 値はどれでも (64 ビットで計算する)
fn scaled(value: u32, times: u32, over: u32) -> u32 {
    let product = u64::from(value).saturating_mul(u64::from(times)).saturating_add(u64::from(over >> 1));
    let quotient = product.checked_div(u64::from(over)).absent(Absent::DividedByZero, 0).min(u64::from(u32::MAX));
    let [b0, b1, b2, b3, _, _, _, _] = quotient.to_le_bytes();
    u32::from_le_bytes([b0, b1, b2, b3])
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests;
