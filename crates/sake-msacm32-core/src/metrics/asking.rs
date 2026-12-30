//! acmMetrics の関数。答えの数を決めるのは [`measure`]。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_winapi::args::{AcmHandle, InfoClass};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::{Facts, PRIORITY, Subject, measure};
use crate::answers::{INVALHANDLE, INVALPARAM, NOERROR};
use crate::builtin::{AcmDriver, Place, SUPPORT_CODEC, every};
use crate::driven::{View, put};
use crate::script::Whom;
use crate::state::handles::Handles;
use crate::visit::{Visit, notify, refresh};

/// 聞いたハンドルと問いと書く先。
#[derive(Clone, Copy, Debug, Save)]
pub struct Asked {
    /// ハンドル。
    object: u32,
    /// 問い。
    metric: u32,
    /// 書く先。
    out: u32,
}

/// acmMetrics の続き。
#[derive(Clone, Debug, Save)]
pub enum Next {
    /// 駆動部の一覧を初めて使うので、最後のエラーを 0 にした後。
    Loaded(Asked),
    /// 並びが変わったことを知らせてから、優先の順位を答える。
    Notifying {
        /// 呼び手の引数。
        asked: Asked,
        /// まだ知らせていない駆動部。
        rest: Vec<Whom>,
    },
}

/// acmMetrics。
///
/// # 契約
/// - 後: 知らないハンドルは MMSYSERR_INVALHANDLE、出力先が NULL なら MMSYSERR_INVALPARAM。他は、初めて一覧を使うなら最後のエラーを 0 にし、[`measure`] の答えを書く。並んだ駆動部の優先の順位は、全てのプロセスの駆動部が二つあれば並びを入れ替えて知らせた後の順位で、知らせの間に外した駆動部は MMSYSERR_INVALHANDLE @test(prop_the_metrics_answer_for_any_handle) @test(sake::guests acmstream::the_default_host_matches_windows) @test(sake::guests acmedge::the_default_host_matches_windows) @test(sake::guests acmuser::the_default_host_matches_windows)
pub enum Metrics {}

impl Operation for Metrics {
    type Args = (AcmHandle, InfoClass, Va);
    type State<'a> = View<'a>;
    type Ask = Visit;
    type Next = Next;

    fn start(view: View<'_>, (object, metric, out): Self::Args) -> Result<Step<Visit, Next>, Halt> {
        let asked = Asked { object: object.0, metric: metric.0, out: out.get() };
        if subject(view.handles, asked.object).is_none() {
            return Ok(Step::Done(Answer::new(INVALHANDLE)));
        }
        if asked.out == 0 {
            return Ok(Step::Done(Answer::new(INVALPARAM)));
        }
        if !std::mem::replace(&mut view.handles.loaded, true) {
            return Ok(Step::Ask(Visit::Quiet, Next::Loaded(asked)));
        }
        loaded(view, asked)
    }

    fn resume(view: View<'_>, next: Next, _: u32) -> Result<Step<Visit, Next>, Halt> {
        match next {
            Next::Loaded(asked) => loaded(view, asked),
            Next::Notifying { asked, mut rest } => {
                if rest.is_empty() {
                    return priority(view, asked);
                }
                let whom = rest.remove(0);
                Ok(Step::Ask(notify(whom), Next::Notifying { asked, rest }))
            }
        }
    }
}

/// 聞く相手と、並んだ駆動部ならその位置。
fn subject(handles: &Handles, object: u32) -> Option<(Subject, Option<Place>)> {
    if handles.own_facts(object).is_some() { handles.own_subject(object).map(|subject| (subject, None)) } else { handles.subject(object) }
}

/// 一覧を使えるようにした後。
fn loaded(view: View<'_>, asked: Asked) -> Result<Step<Visit, Next>, Halt> {
    let Some((subject, place)) = subject(view.handles, asked.object) else { return Ok(Step::Done(Answer::new(INVALHANDLE))) };
    if asked.metric == PRIORITY
        && matches!(subject, Subject::Listed)
        && let Some(everyone) = refresh(view.handles)
    {
        return Ok(Step::Ask(Visit::Quiet, Next::Notifying { asked, rest: everyone }));
    }
    answer(view, asked, subject, place)
}

/// 知らせた後の、駆動部の優先の順位。最後のエラーは、知らせの間に変わったまま。
fn priority(mut view: View<'_>, asked: Asked) -> Result<Step<Visit, Next>, Halt> {
    let own = view.handles.own_facts(asked.object).map(|facts| facts.priority);
    let Some(priority) = own.or(Place::listed(asked.object).map(Place::priority)) else { return Ok(Step::Done(Answer::new(INVALHANDLE))) };
    put(&mut view.guest, Va::new(asked.out), &priority.to_le_bytes())?;
    Ok(Step::Done(Answer::new(NOERROR)))
}

/// 駆動部の数と大きさを数えて、[`measure`] の答えを書く。
fn answer(mut view: View<'_>, asked: Asked, subject: Subject, place: Option<Place>) -> Result<Step<Visit, Next>, Halt> {
    let facts = facts(view.handles, asked.object, place);
    let measure = measure(asked.metric, subject, facts);
    if let Some(value) = measure.value {
        put(&mut view.guest, Va::new(asked.out), &value.to_le_bytes())?;
    }
    Ok(Step::Done(if measure.clears { Answer::fail(WinError::SUCCESS, measure.answer) } else { Answer::new(measure.answer) }))
}

/// 答えに使う数。
fn facts(state: &Handles, object: u32, place: Option<Place>) -> Facts {
    let own = state.own_facts(object);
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
    Facts {
        codecs,
        converters,
        local,
        largest: own.map(|own| own.largest).absent_with(Absent::Declined, || built_in.map(AcmDriver::largest).absent(Absent::Unset, most)),
        support: own.map(|own| own.support).absent_with(Absent::Declined, || built_in.map(AcmDriver::support).absent(Absent::Unset, 0)),
        priority: own.map(|own| own.priority).absent_with(Absent::Declined, || place.map(Place::priority).absent(Absent::Unset, 0)),
    }
}

#[cfg(test)]
mod tests;
