//! 管理の数 (acmMetrics)。決まりは Windows 実機 (guest/acmstream.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。

use super::Msacm32;
use super::driver::{AcmDriver, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED, Place, every, load, put};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::{Api, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// 数の関数。
pub static APIS: [Api; 1] = [api!(Msacm32, "acmMetrics", acm_metrics)];

/// 聞く相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Subject {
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
struct Facts {
    /// 圧縮の駆動部の数。
    codecs: u32,
    /// 変換だけの駆動部の数。
    converters: u32,
    /// 相手の (NULL なら全ての) 形式の最も大きいバイト数。
    largest: u32,
    /// 相手の fdwSupport。
    support: u32,
    /// 相手の優先の順位。
    priority: u32,
}

/// acmMetrics の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Measure {
    /// 関数の値。
    answer: u32,
    /// 書く数。書かなければ `None`。
    value: Option<u32>,
    /// 最後のエラーが 0 になるか。
    clears: bool,
}

/// 相手 `subject` への問い `metric` の答え。
///
/// # 契約
/// - 後: 知らない問いは MMSYSERR_NOTSUPPORTED で何も書かない。駆動部の数の問い (1〜6・20〜24) は NULL だけが答えを持ち、使えなくした駆動部とこのプロセスだけの駆動部とハードウェアの圧縮は 0。装置の問い (30・31) は音の装置でない相手には MMSYSERR_INVALHANDLE と 0xFFFFFFFF。50 は形式の最も大きいバイト数、51 はフィルターが無いので ACMERR_NOTPOSSIBLE、100 と 101 は HACMDRIVERID だけが答えを持つ @kani(acm_metric_answers) @test(sake::guests acmedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 問いはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, Subject, Facts) -> Measure)]
const fn measure(metric: u32, subject: Subject, facts: Facts) -> Measure {
    match (metric, subject) {
        (1, Subject::All) => counted(facts.codecs.saturating_add(facts.converters)),
        (2, Subject::All) => counted(facts.codecs),
        (3, Subject::All) => counted(facts.converters),
        (4..=6 | 20..=24, Subject::All) => counted(0),
        (30 | 31, Subject::All | Subject::Listed | Subject::Opened | Subject::Stream) => absent(Some(u32::MAX)),
        (50, Subject::All | Subject::Listed | Subject::Opened) => Measure { answer: NOERROR, value: Some(facts.largest), clears: false },
        (51, Subject::All | Subject::Listed | Subject::Opened) => Measure { answer: NOTPOSSIBLE, value: Some(0), clears: false },
        (50 | 51, Subject::Stream) => absent(None),
        (100, Subject::Listed) => Measure { answer: NOERROR, value: Some(facts.support), clears: false },
        (101, Subject::Listed) => counted(facts.priority),
        (1..=6 | 20..=24, Subject::Listed | Subject::Opened | Subject::Stream) | (100 | 101, Subject::All | Subject::Opened | Subject::Stream) => absent(Some(0)),
        (0 | 7..=19 | 25..=29 | 32..=49 | 52..=99 | 102.., Subject::All | Subject::Listed | Subject::Opened | Subject::Stream) => Measure { answer: NOTSUPPORTED, value: None, clears: false },
    }
}

/// 駆動部を数えた答え。
///
/// # 契約
/// - 後: MMSYSERR_NOERROR で、最後のエラーが 0 になる @kani(acm_metric_answers)
///
/// 篩型で絞らない: 数はどの値でも (置くだけ)
#[flux_rs::spec(fn(u32) -> Measure)]
const fn counted(value: u32) -> Measure {
    Measure { answer: NOERROR, value: Some(value), clears: true }
}

/// 相手が答えを持たない問いの答え。
///
/// # 契約
/// - 後: MMSYSERR_INVALHANDLE で、最後のエラーは変わらない @kani(acm_metric_answers)
///
/// 篩型で絞らない: 数はどの値でも (置くだけ)
#[flux_rs::spec(fn(Option<u32>) -> Measure)]
const fn absent(value: Option<u32>) -> Measure {
    Measure { answer: INVALHANDLE, value, clears: false }
}

impl Msacm32 {
    /// ハンドル `object` の種類と駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: NULL は駆動部の無い [`Subject::All`] @test(sake::guests acmedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    #[flux_rs::spec(fn(&Self, u32) -> Option<(Subject, Option<Place>)>)]
    fn subject(&self, object: u32) -> Option<(Subject, Option<Place>)> {
        if object == 0 {
            return Some((Subject::All, None));
        }
        if let Some(place) = Place::listed(object) {
            return Some((Subject::Listed, Some(place)));
        }
        if let Some(place) = self.open.get(&object) {
            return Some((Subject::Opened, Some(*place)));
        }
        self.streams.get(&object).map(|stream| (Subject::Stream, Some(stream.place())))
    }
}

/// acmMetrics。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 知らないハンドルは MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM、他は [`measure`] の答え @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書いた後で数を書けないことがある
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn acm_metrics(ctx: &mut Ctx<'_, '_, Msacm32>, (object, metric, out): (u32, u32, u32)) -> Result<Reply, End> {
    let Some((subject, place)) = ctx.dll().subject(object) else { return Ok(Reply::Return(INVALHANDLE)) };
    if out == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    load(ctx)?;
    let (mut codecs, mut converters, mut most) = (0u32, 0u32, 0u32);
    for (_, driver) in every() {
        let kind = if driver.is_codec() { &mut codecs } else { &mut converters };
        *kind = kind.saturating_add(1);
        most = most.max(driver.largest());
    }
    let own = place.and_then(Place::driver);
    let facts = Facts {
        codecs,
        converters,
        largest: own.map_or(most, AcmDriver::largest),
        support: own.map_or(0, AcmDriver::support),
        priority: place.map_or(0, Place::priority),
    };
    let measure = measure(metric, subject, facts);
    if measure.clears {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if let Some(value) = measure.value {
        put(ctx, "acmMetrics", out, 0, value)?;
    }
    Ok(Reply::Return(measure.answer))
}
