//! 管理の数 (acmMetrics) の答え。決まりは Windows 実機 (guest/acmstream.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。

use crate::answers::{INVALHANDLE, NOERROR, NOTPOSSIBLE, NOTSUPPORTED};
use crate::host::Counts;

pub mod asking;
#[cfg(kani)]
mod proofs;

/// ACM_METRIC_DRIVER_PRIORITY。
pub const PRIORITY: u32 = 101;

/// 聞く相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Subject {
    /// NULL (管理の全て)。
    All,
    /// HACMDRIVERID。
    Listed,
    /// HACMDRIVER。
    Opened,
    /// HACMSTREAM。
    Stream,
}

/// 答えに使う数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Facts {
    /// 圧縮の駆動部の数。
    pub codecs: u32,
    /// 変換だけの駆動部の数。
    pub converters: u32,
    /// そのうち、このプロセスだけの圧縮の駆動部と変換だけの駆動部の数。
    pub local: [u32; 2],
    /// 相手の (NULL なら全ての) 形式の最も大きいバイト数。
    pub largest: u32,
    /// 相手の fdwSupport。
    pub support: u32,
    /// 相手の優先の順位。
    pub priority: u32,
}

/// acmMetrics の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Measure {
    /// 関数の値。
    pub answer: u32,
    /// 書く数。書かなければ `None`。
    pub value: Option<u32>,
    /// 最後のエラーが 0 になるか。
    pub clears: bool,
}

/// 相手 `subject` への問い `metric` の答え。
///
/// # 契約
/// - 後: 知らない問いは MMSYSERR_NOTSUPPORTED で何も書かない。駆動部の数の問い (1〜6・20〜24) は NULL だけが答えを持ち、20〜22 はこのプロセスだけの駆動部。フィルターと使えなくした駆動部とハードウェアの圧縮は 0。装置の問い (30・31) は音の装置でない相手には MMSYSERR_INVALHANDLE と 0xFFFFFFFF。50 は形式の最も大きいバイト数、51 はフィルターが無いので ACMERR_NOTPOSSIBLE、100 と 101 は HACMDRIVERID だけが答えを持つ @kani(acm_metric_answers) @test(sake::guests acmedge::the_default_host_matches_windows)
#[must_use]
pub const fn measure(metric: u32, subject: Subject, facts: Facts) -> Measure {
    let [local_codecs, local_converters] = facts.local;
    match (metric, subject) {
        (1, Subject::All) => counted(Counts { codecs: facts.codecs, converters: facts.converters }.total()),
        (2, Subject::All) => counted(facts.codecs),
        (3, Subject::All) => counted(facts.converters),
        (20, Subject::All) => counted(Counts { codecs: local_codecs, converters: local_converters }.total()),
        (21, Subject::All) => counted(local_codecs),
        (22, Subject::All) => counted(local_converters),
        (4..=6 | 23 | 24, Subject::All) => counted(0),
        (30 | 31, Subject::All | Subject::Listed | Subject::Opened | Subject::Stream) => absent(Some(u32::MAX)),
        (50, Subject::All | Subject::Listed | Subject::Opened) => Measure { answer: NOERROR, value: Some(facts.largest), clears: false },
        (51, Subject::All | Subject::Listed | Subject::Opened) => Measure { answer: NOTPOSSIBLE, value: Some(0), clears: false },
        (50 | 51, Subject::Stream) => absent(None),
        (100, Subject::Listed) => Measure { answer: NOERROR, value: Some(facts.support), clears: false },
        (PRIORITY, Subject::Listed) => counted(facts.priority),
        (1..=6 | 20..=24, Subject::Listed | Subject::Opened | Subject::Stream) | (100 | PRIORITY, Subject::All | Subject::Opened | Subject::Stream) => absent(Some(0)),
        (0 | 7..=19 | 25..=29 | 32..=49 | 52..=99 | 102.., Subject::All | Subject::Listed | Subject::Opened | Subject::Stream) => Measure { answer: NOTSUPPORTED, value: None, clears: false },
    }
}

/// 駆動部を数えた答え。
///
/// # 契約
/// - 後: MMSYSERR_NOERROR で、最後のエラーが 0 になる @kani(acm_metric_answers)
const fn counted(value: u32) -> Measure {
    Measure { answer: NOERROR, value: Some(value), clears: true }
}

/// 相手が答えを持たない問いの答え。
///
/// # 契約
/// - 後: MMSYSERR_INVALHANDLE で、最後のエラーは変わらない @kani(acm_metric_answers)
const fn absent(value: Option<u32>) -> Measure {
    Measure { answer: INVALHANDLE, value, clears: false }
}
