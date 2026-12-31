//! 呼び手の求めと勧める形式を比べて、写す先へ書くものを決める。

use super::BITS_AT;
use crate::answers::{NOERROR, NOTPOSSIBLE};
use crate::format::Fields;

/// 呼び手の求め。決めていない欄は `None`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Wish {
    /// wFormatTag。
    pub(super) tag: Option<u16>,
    /// nChannels。
    pub(super) channels: Option<u16>,
    /// nSamplesPerSec。
    pub(super) rate: Option<u32>,
    /// wBitsPerSample。
    pub(super) bits: Option<u16>,
    /// 決まりの無い旗があるか。
    pub(super) other: bool,
    /// 写す先のバイト数。
    pub(super) room: u32,
}

impl Wish {
    /// 形式 `[tag, channels, rate, bits]` が求めに合うか。
    ///
    /// # 契約
    /// - 後: 決めた欄が全て同じなら真 @kani(acm_wish_fits)
    pub(super) fn fits(&self, shape: &Fields) -> bool {
        self.tag.is_none_or(|tag| tag == shape.tag)
            && self.channels.is_none_or(|channels| channels == shape.channels)
            && self.rate.is_none_or(|rate| rate == shape.rate)
            && self.bits.is_none_or(|bits| bits == shape.bits)
    }
}

/// 決めていない欄へ、駆動部が写す先に書く値。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Filled {
    /// wFormatTag。
    pub(super) tag: Option<u16>,
    /// nChannels。
    pub(super) channels: Option<u16>,
    /// nSamplesPerSec。
    pub(super) rate: Option<u32>,
    /// wBitsPerSample。
    pub(super) bits: Option<u16>,
}

impl Filled {
    /// 前の駆動部の書いた `before` の上に、この値を書いた後の値。
    ///
    /// # 契約
    /// - 後: 欄ごとに、書いた値があればそれ、無ければ前の値 @kani(acm_filled_over)
    pub(super) fn over(self, before: Filled) -> Filled {
        Filled { tag: self.tag.or(before.tag), channels: self.channels.or(before.channels), rate: self.rate.or(before.rate), bits: self.bits.or(before.bits) }
    }

    /// 写す先の中の位置と、そこへ書くバイト。
    ///
    /// # 契約
    /// - 後: 値のある欄だけ @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmleft::the_default_host_matches_windows)
    pub(super) fn writes(self) -> Vec<(u32, Vec<u8>)> {
        let words = [(0, self.tag), (2, self.channels), (BITS_AT, self.bits)];
        let mut writes: Vec<(u32, Vec<u8>)> = words.into_iter().filter_map(|(at, word)| word.map(|word| (at, word.to_le_bytes().to_vec()))).collect();
        writes.extend(self.rate.map(|rate| (4, rate.to_le_bytes().to_vec())));
        writes
    }
}

/// 勧められなかった答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Refusal {
    /// 関数の値。
    pub(super) answer: u32,
    /// 断るまでに書いた値。
    pub(super) filled: Filled,
}

impl Refusal {
    /// 何も書かない答え。
    ///
    /// # 契約
    /// - 後: `answer` だけの答え @kani(acm_wish_fits)
    pub(super) const fn new(answer: u32) -> Refusal {
        Refusal { answer, filled: Filled { tag: None, channels: None, rate: None, bits: None } }
    }
}

/// 駆動部が、勧める形式 `shape` の欄を、種類・チャンネル・周波数・ビット数の順に求め `wish` と比べる。
///
/// # 契約
/// - 拒む: 決めた欄が違えば、その前までの決めていない欄を書いて ACMERR_NOTPOSSIBLE
/// - 後: 全ての決めた欄が同じ @kani(acm_wish_fits) @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn compare(wish: &Wish, shape: &Fields) -> Result<(), Refusal> {
    let (tag, channels, rate, bits) = (
        settled(wish.tag, shape.tag),
        settled(wish.channels, shape.channels),
        settled(wish.rate, shape.rate),
        settled(wish.bits, shape.bits),
    );
    let mut filled = Filled { tag: tag.1, ..Filled::default() };
    if tag.0 {
        filled.channels = channels.1;
        if channels.0 {
            filled.rate = rate.1;
            if rate.0 && bits.0 {
                return Ok(());
            }
        }
    }
    Err(Refusal { answer: NOTPOSSIBLE, filled })
}

/// 形式の一つの欄 `own` と、求めた値 `wished` を比べる。
///
/// # 契約
/// - 後: 求めた値が違わないかと、求めていないときに写す先へ書く `own` @kani(acm_wish_fits)
pub(super) fn settled<T: PartialEq>(wished: Option<T>, own: T) -> (bool, Option<T>) {
    match wished {
        Some(wished) => (wished == own, None),
        None => (true, Some(own)),
    }
}

/// 関数の値と、写す先へ書く位置と中身。
pub(super) type Written = (u32, Vec<(u32, Vec<u8>)>);

/// 勧めの答えを、関数の値と書くものにする。
///
/// # 契約
/// - 後: 勧めた形式の全てか、断るまでに駆動部が書いた欄 @test(sake::guests acmleft::the_default_host_matches_windows)
pub(super) fn written(answer: Result<Vec<u8>, Refusal>) -> Written {
    match answer {
        Ok(bytes) => (NOERROR, vec![(0, bytes)]),
        Err(refusal) => (refusal.answer, refusal.filled.writes()),
    }
}
