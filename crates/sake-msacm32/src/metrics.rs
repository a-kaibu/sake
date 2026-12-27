//! 管理の数 (acmMetrics)。決まりは Windows 実機 (guest/acmstream.golden・guest/acmadmin.golden・guest/acmedge.golden) で測った。

use sake_msacm32_core::host::Counts;
use sake_num::{Absent, OrAbsent as _};
use sake::guest::Va;
use sake::win::args::{AcmHandle, InfoClass};
use super::{Msacm32, own};
use super::driver::{AcmDriver, SUPPORT_CODEC, INVALHANDLE, INVALPARAM, NOERROR, NOTPOSSIBLE, NOTSUPPORTED, Place, every, load, put};
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;

#[cfg(kani)]
mod proofs;

/// 数の関数。
pub static APIS: [Api; 1] = [api!(Msacm32, "acmMetrics", acm_metrics)];

/// ACM_METRIC_DRIVER_PRIORITY。
const PRIORITY: u32 = 101;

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
    /// そのうち、このプロセスだけの圧縮の駆動部と変換だけの駆動部の数。
    local: [u32; 2],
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
/// - 後: 知らない問いは MMSYSERR_NOTSUPPORTED で何も書かない。駆動部の数の問い (1〜6・20〜24) は NULL だけが答えを持ち、20〜22 はこのプロセスだけの駆動部。フィルターと使えなくした駆動部とハードウェアの圧縮は 0。装置の問い (30・31) は音の装置でない相手には MMSYSERR_INVALHANDLE と 0xFFFFFFFF。50 は形式の最も大きいバイト数、51 はフィルターが無いので ACMERR_NOTPOSSIBLE、100 と 101 は HACMDRIVERID だけが答えを持つ @kani(acm_metric_answers) @test(sake::guests acmedge::the_default_host_matches_windows)
///
/// 篩型で絞らない: 問いはどの値でも (比べるだけ)
const fn measure(metric: u32, subject: Subject, facts: Facts) -> Measure {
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
///
/// 篩型で絞らない: 数はどの値でも (置くだけ)
const fn counted(value: u32) -> Measure {
    Measure { answer: NOERROR, value: Some(value), clears: true }
}

/// 相手が答えを持たない問いの答え。
///
/// # 契約
/// - 後: MMSYSERR_INVALHANDLE で、最後のエラーは変わらない @kani(acm_metric_answers)
///
/// 篩型で絞らない: 数はどの値でも (置くだけ)
const fn absent(value: Option<u32>) -> Measure {
    Measure { answer: INVALHANDLE, value, clears: false }
}

impl Msacm32 {
    /// 足した駆動部のハンドル `object` の種類。
    ///
    /// # 契約
    /// - 拒む: 足した駆動部のハンドルでなければ `None`
    /// - 後: HACMDRIVERID か HACMDRIVER か HACMSTREAM @test(sake::guests acmuser::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
    fn own_subject(&self, object: u32) -> Option<Subject> {
        if self.flows.contains_key(&object) {
            return Some(Subject::Stream);
        }
        if self.opened_own.contains_key(&object) {
            return Some(Subject::Opened);
        }
        self.own_id(object).map(|_| Subject::Listed)
    }

    /// ハンドル `object` の種類と駆動部。
    ///
    /// # 契約
    /// - 拒む: 渡していないか閉じたハンドルなら `None`
    /// - 後: NULL は駆動部の無い [`Subject::All`] @test(sake::guests acmedge::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: ハンドルはどの値でも (表に無ければ拒む)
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

/// 並びを確かめて知らせた後の、駆動部 `object` の優先の順位の答え。最後のエラーは、知らせの間に変わったまま。
///
/// # 契約
/// - 拒む: 書けない出力先なら `End`
/// - 後: 今の並びの順位を書いて MMSYSERR_NOERROR。知らせの間に外した駆動部は MMSYSERR_INVALHANDLE @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ハンドルと番地はどの値でも (表に無ければ答えを断る)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, u32, u32) -> Result<Reply, End>)]
pub(super) fn priority(ctx: &mut Ctx<'_, '_, Msacm32>, object: u32, out: u32) -> Result<Reply, End> {
    let state = ctx.dll();
    let own = state.own_facts(object).map(|facts| facts.priority);
    let Some(priority) = own.or(Place::listed(object).map(Place::priority)) else { return Ok(Reply::Return(INVALHANDLE)) };
    put(ctx, "acmMetrics", out, 0, priority)?;
    Ok(Reply::Return(NOERROR))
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
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, (AcmHandle, InfoClass, Va)) -> Result<Reply, End>)]
fn acm_metrics(ctx: &mut Ctx<'_, '_, Msacm32>, (object, metric, out): (AcmHandle, InfoClass, Va)) -> Result<Reply, End> {
    let state = ctx.dll();
    let own = state.own_facts(object.0);
    let subject = if own.is_some() { state.own_subject(object.0).map(|subject| (subject, None)) } else { state.subject(object.0) };
    let Some((subject, place)) = subject else { return Ok(Reply::Return(INVALHANDLE)) };
    if out.get() == 0 {
        return Ok(Reply::Return(INVALPARAM));
    }
    load(ctx)?;
    if metric.0 == PRIORITY
        && matches!(subject, Subject::Listed)
        && let Some(reply) = own::refresh(ctx, own::Refreshed::Priority { object: object.0, out: out.get() })?
    {
        return Ok(reply);
    }
    let state = ctx.dll();
    let (mut codecs, mut converters, mut most) = (0u32, 0u32, state.own_largest(None).absent_default(Absent::Empty));
    for (_, driver) in every() {
        let kind = if driver.is_codec() { &mut codecs } else { &mut converters };
        *kind = kind.saturating_add(1);
        most = most.max(driver.largest());
    }
    let mut local = [0u32; 2];
    for (among, global) in [(true, false), (false, true)] {
        for (_, support) in state.own_ids(global) {
            let at = usize::from(support & SUPPORT_CODEC == 0);
            let count = if at == 0 { &mut codecs } else { &mut converters };
            *count = count.saturating_add(1);
            if among && let Some(count) = local.get_mut(at) {
                *count = count.saturating_add(1);
            }
        }
    }
    let built_in = place.and_then(Place::driver);
    let facts = Facts {
        codecs,
        converters,
        local,
        largest: own.map(|own| own.largest).absent_with(Absent::Declined, || built_in.map(AcmDriver::largest).absent(Absent::Unset, most)),
        support: own.map(|own| own.support).absent_with(Absent::Declined, || built_in.map(AcmDriver::support).absent(Absent::Unset, 0)),
        priority: own.map(|own| own.priority).absent_with(Absent::Declined, || place.map(Place::priority).absent(Absent::Unset, 0)),
    };
    let measure = measure(metric.0, subject, facts);
    if measure.clears {
        ctx.set_last_error(WinError::SUCCESS)?;
    }
    if let Some(value) = measure.value {
        put(ctx, "acmMetrics", out.get(), 0, value)?;
    }
    Ok(Reply::Return(measure.answer))
}
