//! 頼みを終えた後の仕事と、待ちが解けた後の答え。

use kome::{Deadline, Instant, WaitMode};
use sake_core::end::Broken;
use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt, Step};
use sake_winapi::wait::{Signals, Wait};

use super::{E_ABORT, Finishing, Host, PEEK, Script, Tail, Waiting, completed, after, told};
use crate::cases::QuartzCase;
use crate::controls::{S_OK, View, graph};
use crate::events::{drain_to_completion, reflect, sync, take_notice};
use crate::notices::EC_COMPLETE;
use crate::playback::FilterState;

/// 頼みを終えた後の `tail` の仕事。
pub(super) fn finish(mut view: View<'_>, tail: Tail) -> Result<Step<Host, Script>, Halt> {
    match tail {
        Tail::Answer { writes, value } => {
            for (at, word) in writes {
                view.guest.write(at, &word.to_le_bytes())?;
            }
            Ok(Step::Done(Answer::new(value)))
        }
        Tail::GetEvent { millis, .. } | Tail::Completion { millis, .. } => Ok(Step::Ask(Host::Until(millis), Script { left: vec![], tail: Tail::Timed(Box::new(tail)) })),
        Tail::Listen { object, this, out } => Ok(parked(Signals::One(object), out.until, Waiting::Event { graph: this, out })),
        Tail::Peek(waiting) => Ok(Step::Ask(Host::Peeked, Script { left: vec![], tail: Tail::Finish(waiting) })),
        Tail::Finish(waiting) => completion(view, waiting),
        Tail::Timed(_) | Tail::Woken(_) => Err(Halt::Broken(Broken::State("quartz の待ちの仕事の順が違う"))),
    }
}

/// 期限 `until` が決まった。
pub(super) fn timed(mut view: View<'_>, tail: Tail, until: Option<Instant>) -> Result<Step<Host, Script>, Halt> {
    match tail {
        Tail::GetEvent { this, out, .. } => listen(view, ComObject(this), super::Out { until, ..out }),
        Tail::Completion { this, code, due, .. } => {
            view.guest.write(code, &0_u32.to_le_bytes())?;
            let deadline = match until {
                Some(limit) => limit.min(due),
                None => due,
            };
            let waiting = Waiting::Completion(Finishing { graph: this, code, peeks: view.now.checked_add(PEEK) });
            Ok(parked(Signals::None, Some(deadline), waiting))
        }
        Tail::Answer { .. } | Tail::Listen { .. } | Tail::Timed(_) | Tail::Woken(_) | Tail::Peek(_) | Tail::Finish(_) => Err(Halt::Broken(Broken::State("期限の要らない quartz の仕事"))),
    }
}

/// 出来事が来るか期限まで待つ。
fn listen(mut view: View<'_>, this: ComObject, out: super::Out) -> Result<Step<Host, Script>, Halt> {
    let lamp = graph(view.graphs, this)?.lamp.ok_or(Halt::Refused(QuartzCase::NotAnEvent.into()))?;
    let mut effects = Vec::new();
    reflect(&mut view, this, &mut effects)?;
    after(view, effects, Tail::Listen { object: lamp.object, this: this.0, out })
}

/// `signals` か `until` (無ければ期限の無い待ち) まで待つ頼み。
const fn parked(signals: Signals, until: Option<Instant>, waiting: Waiting) -> Step<Host, Script> {
    let deadline = match until {
        Some(at) => Deadline::At(at),
        None => Deadline::Never,
    };
    let wait = Wait { signals, mode: WaitMode::Any, deadline, alertable: false };
    Step::Ask(Host::Wait(wait), Script { left: Vec::new(), tail: Tail::Woken(waiting) })
}

/// 止めていたスレッドの待ちが解けた。GetEvent は出来事があればそれを、期限が来れば E_ABORT を返し、他は待ち直す。
/// WaitForCompletion は、`peeks` より後なら先に列の後始末を頼んでから答える。待つ間に別のスレッドが解放したフィルタグラフは拒む。
pub(super) fn woken(mut view: View<'_>, waiting: Waiting) -> Result<Step<Host, Script>, Halt> {
    let mut effects = Vec::new();
    match waiting {
        Waiting::Event { graph: this, out } => {
            let this = ComObject(this);
            sync(&mut view, this, &mut effects)?;
            if let Some(notice) = take_notice(&mut view, this, &mut effects)? {
                return after(view, effects, told(out, notice, S_OK));
            }
            if out.until.is_some_and(|until| view.now >= until) {
                reflect(&mut view, this, &mut effects)?;
                return after(view, effects, told(out, 0, E_ABORT));
            }
            let lamp = graph(view.graphs, this)?.lamp.ok_or(Halt::Refused(QuartzCase::NotAnEvent.into()))?;
            reflect(&mut view, this, &mut effects)?;
            after(view, effects, Tail::Listen { object: lamp.object, this: this.0, out })
        }
        Waiting::Completion(finishing) => {
            let this = ComObject(finishing.graph);
            let changed = Halt::Refused(QuartzCase::ChangedWhileWaiting.into());
            sync(&mut view, this, &mut effects)?;
            graph(view.graphs, this)?.song.ok_or(changed)?;
            let tail = if finishing.peeks.is_some_and(|from| from < view.now) { Tail::Peek(finishing) } else { Tail::Finish(finishing) };
            after(view, effects, tail)
        }
    }
}

/// 終わりの待ちの答え。
fn completion(mut view: View<'_>, waiting: Finishing) -> Result<Step<Host, Script>, Halt> {
    let this = ComObject(waiting.graph);
    let changed = Halt::Refused(QuartzCase::ChangedWhileWaiting.into());
    let (_, playback) = graph(view.graphs, this)?.song.ok_or(changed)?;
    if playback.state() != FilterState::Running {
        return Err(changed);
    }
    let mut effects = Vec::new();
    let tail = if drain_to_completion(&mut view, this, &mut effects)? {
        completed(waiting.code, EC_COMPLETE, S_OK)
    } else if playback.due().is_some() {
        Tail::Answer { writes: vec![], value: E_ABORT }
    } else {
        return Err(changed);
    };
    after(view, effects, tail)
}
