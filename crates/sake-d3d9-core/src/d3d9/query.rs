//! IDirect3DQuery9 の状態。作れる種類と、開閉による進み方と、答えのバイト。

use sake_num::{Absent, OrAbsent as _, host_len};
use sake_save::Save;

use super::tally::occluded;

/// D3DISSUE_END。
const ISSUE_END: u32 = 1;
/// D3DISSUE_BEGIN。
const ISSUE_BEGIN: u32 = 2;
/// 一度も開閉していないクエリの答えのバイト。
const UNSET: u8 = 0xDD;

/// 作れるクエリの種類 (D3DQUERYTYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Asked {
    /// D3DQUERYTYPE_EVENT。
    Event,
    /// D3DQUERYTYPE_OCCLUSION。
    Occlusion,
    /// D3DQUERYTYPE_TIMESTAMP。
    Timestamp,
    /// D3DQUERYTYPE_TIMESTAMPDISJOINT。
    Disjoint,
    /// D3DQUERYTYPE_TIMESTAMPFREQ。
    Frequency,
    /// D3DQUERYTYPE_MEMORYPRESSURE。
    Pressure,
}

impl Asked {
    /// D3DQUERYTYPE の語 `word` の種類。
    ///
    /// # 契約
    /// - 拒む: 作れない種類なら `None`
    /// - 後: [`Asked::word`] の逆 @test(tests::only_the_listed_words_make_queries) @kani(d3d9_query_kinds)
    #[must_use]
    #[flux_rs::spec(fn(u32) -> Option<Self>)]
    pub const fn from_word(word: u32) -> Option<Asked> {
        match word {
            8 => Some(Asked::Event),
            9 => Some(Asked::Occlusion),
            10 => Some(Asked::Timestamp),
            11 => Some(Asked::Disjoint),
            12 => Some(Asked::Frequency),
            19 => Some(Asked::Pressure),
            _ => None,
        }
    }

    /// D3DQUERYTYPE の語。
    ///
    /// # 契約
    /// - 後: [`Asked::from_word`] の逆 @test(tests::only_the_listed_words_make_queries) @kani(d3d9_query_kinds)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v >= 8 && v <= 19})]
    pub const fn word(self) -> u32 {
        match self {
            Asked::Event => 8,
            Asked::Occlusion => 9,
            Asked::Timestamp => 10,
            Asked::Disjoint => 11,
            Asked::Frequency => 12,
            Asked::Pressure => 19,
        }
    }

    /// 答えのバイト数。
    ///
    /// # 契約
    /// - 後: GetDataSize の答え @test(tests::the_answer_has_the_reported_size) @kani(d3d9_query_kinds)
    #[must_use]
    #[flux_rs::spec(fn(Self) -> u32{v: v == 4 || v == 8 || v == 20})]
    pub const fn size(self) -> u32 {
        match self {
            Asked::Event | Asked::Occlusion | Asked::Disjoint => 4,
            Asked::Timestamp | Asked::Frequency => 8,
            Asked::Pressure => 20,
        }
    }
}

/// クエリの進み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Progress {
    /// 一度も開閉していない。
    Fresh,
    /// 開いている。
    Open,
    /// 閉じた。答えの初めの八バイト。
    Ended(u64),
}

/// 閉じたときに答えになる、今の時計。
#[derive(Clone, Copy, Debug)]
pub struct Clock {
    /// 性能カウンタの値。
    pub now: u64,
    /// 性能カウンタの周波数。
    pub frequency: u64,
}

/// Issue の旗が、装置の画素の数え方に求めること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Counting {
    /// 何もしない。
    Untouched,
    /// 0 から数え始める。
    Restart,
}

/// IDirect3DQuery9 の状態。
#[derive(Debug, Save)]
pub struct Query {
    /// 装置のオブジェクト。
    device: u32,
    /// 種類。
    asked: Asked,
    /// 進み方。
    progress: Progress,
}

impl Query {
    /// 装置 `device` の、まだ開閉していないクエリ。
    #[must_use]
    pub const fn new(device: u32, asked: Asked) -> Self {
        Query { device, asked, progress: Progress::Fresh }
    }

    /// 装置のオブジェクト。
    #[must_use]
    pub const fn device(&self) -> u32 {
        self.device
    }

    /// 種類。
    #[must_use]
    pub const fn asked(&self) -> Asked {
        self.asked
    }

    /// Issue の旗 `flags` が、装置の画素の数え方に求めること。
    ///
    /// # 契約
    /// - 後: 隠れた面を数えるクエリを開き直すなら [`Counting::Restart`] @test(tests::issuing_follows_the_flags)
    #[must_use]
    pub fn counting(&self, flags: u32) -> Counting {
        if flags & ISSUE_BEGIN != 0 && self.asked == Asked::Occlusion { Counting::Restart } else { Counting::Untouched }
    }

    /// Issue の旗 `flags` が閉じることを含むか。閉じるなら、数えた画素を装置から取り出して [`Query::issue`] に渡す。
    ///
    /// # 契約
    /// - 後: D3DISSUE_END があれば真 @test(tests::issuing_follows_the_flags)
    #[must_use]
    pub const fn ends(flags: u32) -> bool {
        flags & ISSUE_END != 0
    }

    /// Issue の旗 `flags` を当てる。`drawn` は閉じるときに取り出した、開いてから描いた画素の数。
    ///
    /// # 契約
    /// - 後: D3DISSUE_END があれば閉じて答えが出来る。無くて D3DISSUE_BEGIN があれば開く。どちらも無ければ何も変えない @test(tests::issuing_follows_the_flags)
    pub fn issue(&mut self, flags: u32, drawn: Option<u64>, clock: Clock) {
        if Self::ends(flags) {
            self.progress = Progress::Ended(match self.asked {
                Asked::Event => 1,
                Asked::Occlusion => drawn.map(occluded).absent(Absent::Windows("d3d9query"), 0),
                Asked::Timestamp => clock.now,
                Asked::Frequency => clock.frequency,
                Asked::Disjoint | Asked::Pressure => 0,
            });
        } else if flags & ISSUE_BEGIN != 0 {
            self.progress = Progress::Open;
        }
    }

    /// 今の答えの、決まっている初めのバイト。後ろは全て 0。
    ///
    /// # 契約
    /// - 拒む: 開いていれば `None`
    /// - 後: 開閉の前は種類の大きさの 0xDD の並び、閉じた後は初めの八バイト (MEMORYPRESSURE の三つの値は、追い出しも効率の悪い割り当ても無い 0) @test(tests::the_answer_has_the_reported_size)
    #[must_use]
    #[flux_rs::spec(fn(&Self) -> Option<Vec<u8>>)]
    pub fn answer(&self) -> Option<Vec<u8>> {
        match self.progress {
            Progress::Open => None,
            Progress::Fresh => Some(vec![UNSET; host_len(self.asked.size())]),
            Progress::Ended(value) => Some(value.to_le_bytes().to_vec()),
        }
    }
}

pub mod calls;
#[cfg(test)]
mod tests;
