//! 行の中のオブジェクトと切り詰めの印を測ってから、頼まれた寸法か描画を答える。
//!
//! 決まりは Windows 実機 (guest/dwinline.golden) で測った:
//! - 性質を変えた後の初めの寸法か描画で、行の中のオブジェクトの GetMetrics と GetBreakConditions を範囲ごとに呼び、オブジェクトごとに
//!   GetMetrics をもう一度呼ぶ。切り詰めの印の GetMetrics は一度、行を切り詰めるなら二度。測った値は性質を変えるまで使う。
//! - 測った値を持つ間は、範囲ごとに一つオブジェクトの参照を持つ。印は行を切り詰めるときだけ持つ。新しい参照を持った後で前の参照を放す。

mod answers;
mod operations;
mod steps;
#[cfg(test)]
mod tests;
mod types;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::ComObject;
use sake_winapi::step::{Answer, Halt, Step};

use crate::cases::DwriteCase;
use crate::compose::{composed, conflicts, is_analysed};
use crate::layout::measured::{GET_METRICS, Item, Measured, Words};
use crate::layout::state::Layout;

pub use operations::{Draw, GetClusterMetrics, GetLayoutMetrics, GetLayoutMetrics1, GetLineMetrics, GetLineMetrics1};
pub use types::{Asked, Measurer, Measuring, Phase, Table, Then, Want};
pub use types::Got;
use steps::{Call, held_of, inline_objects, signed, steps, unmeasured};

/// IUnknown::AddRef の仮想関数の番号。
const ADD_REF: u32 = 1;
/// IUnknown::Release の仮想関数の番号。
const RELEASE: u32 = 2;
/// IDWriteInlineObject::GetBreakConditions の仮想関数の番号。
const GET_BREAK_CONDITIONS: u32 = 6;

fn refused(case: DwriteCase) -> Halt {
    Halt::Refused(case.into())
}

fn layout_of(table: &dyn Table, this: u32) -> Result<&Layout, Halt> {
    table.layout(ComObject(this)).ok_or_else(|| refused(DwriteCase::NotObject))
}

/// 頼み `asked` を、測るものがあれば測ってから答える。
fn begin(mut measurer: Measurer<'_>, asked: Asked) -> Result<Step<Want, Then>, Halt> {
    let layout = layout_of(measurer.table, asked.this())?;
    if !unmeasured(layout) {
        return finish(measurer, asked);
    }
    let held = held_of(layout);
    let rest = steps(layout);
    let items = inline_objects(layout).iter().map(|object| Item { object: *object, ..Item::default() }).collect();
    let measuring = Measuring { asked, rest, waiting: Call::AddRef(0), measured: Measured { items, sign: None }, held, phase: Phase::Reading };
    next(&mut measurer, measuring)
}

/// 次の呼び出し。呼び出しが尽きたら次の段へ進む。
fn next(measurer: &mut Measurer<'_>, mut measuring: Measuring) -> Result<Step<Want, Then>, Halt> {
    let Some(call) = measuring.rest.pop() else { return advanced(measurer, measuring) };
    measuring.waiting = call;
    let (object, slot, blocks): (u32, u32, &'static [usize]) = match call {
        Call::AddRef(object) => (object, ADD_REF, &[]),
        Call::Metrics(object) | Call::SignMetrics(object) => (object, GET_METRICS, &[16]),
        Call::Breaks(object) => (object, GET_BREAK_CONDITIONS, &[4, 4]),
        Call::Release(object) => (object, RELEASE, &[]),
    };
    Ok(Step::Ask(Want::Call { object, slot, blocks }, Then::Called(Box::new(measuring))))
}

/// 段の終わり: 切り詰める印を読み直し、測った値をレイアウトに据えて、前の参照を放し、頼みに答える。
fn advanced(measurer: &mut Measurer<'_>, measuring: Measuring) -> Result<Step<Want, Then>, Halt> {
    if measuring.phase == Phase::Releasing {
        return finish(measurer.again(), measuring.asked);
    }
    let layout = layout_of(measurer.table, measuring.asked.this())?;
    if measuring.phase == Phase::Reading && signed(layout) {
        if is_analysed(layout) && !conflicts(layout) {
            return Ok(Step::Ask(Want::Shaping, Then::Signing(Box::new(measuring))));
        }
        return trimmed(measurer, measuring);
    }
    settled(measurer, measuring)
}

/// 切り詰める行があるなら印を読み直し、無ければ測った値を据える。
fn trimmed(measurer: &mut Measurer<'_>, mut measuring: Measuring) -> Result<Step<Want, Then>, Halt> {
    let mut layout = layout_of(measurer.table, measuring.asked.this())?.clone();
    layout.measured = Some(measuring.measured.clone());
    if composed(&measurer.setting(), &layout)?.is_ok_and(|composed| composed.lines.iter().any(|line| line.sign.is_some())) {
        let sign = layout.format.sign;
        measuring.phase = Phase::Trimming;
        measuring.held.push(sign);
        measuring.rest = vec![Call::SignMetrics(sign), Call::AddRef(sign)];
        return next(measurer, measuring);
    }
    settled(measurer, measuring)
}

/// 測った値をレイアウトに据えて、前の参照を放す。
fn settled(measurer: &mut Measurer<'_>, mut measuring: Measuring) -> Result<Step<Want, Then>, Halt> {
    let layout = measurer.table.layout_mut(ComObject(measuring.asked.this())).ok_or_else(|| refused(DwriteCase::NotObject))?;
    let old = core::mem::replace(&mut layout.held, measuring.held.clone());
    layout.measured = Some(measuring.measured.clone());
    measuring.phase = Phase::Releasing;
    measuring.rest = old.into_iter().rev().map(Call::Release).collect();
    next(measurer, measuring)
}

/// オブジェクトの答え `result` と引数の中身 `contents` を受けて、次の呼び出しへ進む。
fn answered(mut measurer: Measurer<'_>, mut measuring: Measuring, result: u32, contents: &[Vec<u8>]) -> Result<Step<Want, Then>, Halt> {
    let failed = result.cast_signed() < 0;
    let words: Vec<u32> = if failed { Vec::new() } else { contents.concat().as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect() };
    let sizes: Words = words.first_chunk().copied().absent_default(Absent::PastEnd);
    match measuring.waiting {
        Call::Metrics(object) => {
            for item in measuring.measured.items.iter_mut().filter(|item| item.object == object) {
                item.metrics = sizes;
            }
        }
        Call::Breaks(object) => {
            for item in measuring.measured.items.iter_mut().filter(|item| item.object == object) {
                item.conditions = words.first_chunk().copied().absent_default(Absent::PastEnd);
            }
        }
        Call::SignMetrics(_) => measuring.measured.sign = Some(sizes),
        Call::AddRef(_) | Call::Release(_) => {}
    }
    if !failed && matches!(measuring.waiting, Call::Metrics(_) | Call::SignMetrics(_)) && words.len() < 4 {
        return Err(refused(DwriteCase::Unmeasured));
    }
    next(&mut measurer, measuring)
}

/// 測り終えた (測るもののない) レイアウトの頼みに答える。描画は殻に頼み、寸法はプロセスで初めての準備をしてから書く。
fn finish(mut measurer: Measurer<'_>, asked: Asked) -> Result<Step<Want, Then>, Halt> {
    if let Asked::Draw { this, context, renderer, origin } = asked {
        return Ok(Step::Ask(Want::Draw { this, context, renderer, origin }, Then::Done));
    }
    let layout = layout_of(measurer.table, asked.this())?;
    if is_analysed(layout) && !conflicts(layout) {
        return Ok(Step::Ask(Want::Shaping, Then::Answering(asked)));
    }
    answers::written(&mut measurer, asked)
}

/// 頼みの答えを受けて進む。
fn resumed(mut measurer: Measurer<'_>, then: Then, got: Got) -> Result<Step<Want, Then>, Halt> {
    match (then, got) {
        (Then::Called(measuring), Got::Returned { result, contents }) => answered(measurer, *measuring, result, &contents),
        (Then::Signing(measuring), Got::Done) => trimmed(&mut measurer, *measuring),
        (Then::Answering(asked), Got::Done) => answers::written(&mut measurer, asked),
        (Then::Done, Got::Done) => Ok(Step::Done(Answer::new(0))),
        (Then::Called(_), Got::Done) | (Then::Signing(_) | Then::Answering(_) | Then::Done, Got::Returned { .. }) => Err(refused(DwriteCase::Unmeasured)),
    }
}
