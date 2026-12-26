//! 行の中のオブジェクトと切り詰めの印を測ってから、頼まれた寸法か描画を答える。
//!
//! 決まりは Windows 実機 (guest/dwinline.golden) で測った:
//! - 性質を変えた後の初めの寸法か描画で、行の中のオブジェクトの GetMetrics と GetBreakConditions を範囲ごとに呼び、オブジェクトごとに
//!   GetMetrics をもう一度呼ぶ。切り詰めの印の GetMetrics は一度、行を切り詰めるなら二度。測った値は性質を変えるまで使う。
//! - 測った値を持つ間は、範囲ごとに一つオブジェクトの参照を持つ。印は行を切り詰めるときだけ持つ。新しい参照を持った後で前の参照を放す。

use sake::win::args::ComObject;
use sake::end::End;
use sake::guest::host_len;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::{leaf, state};
use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

use super::cases::DwriteCase;
use super::compose::{composed, conflicts, measured_answer};
use super::layout::measured::{GET_METRICS, Item, Measured, Words};
use super::layout::state::Layout;
use super::object::Kind;
use super::textlayout::layout_at;
use super::{Dwrite, Next};

/// 関数の名前。
const API: &str = "IDWriteTextLayout";

/// IUnknown::AddRef の仮想関数の番号。
const ADD_REF: u32 = 1;
/// IUnknown::Release の仮想関数の番号。
const RELEASE: u32 = 2;
/// IDWriteInlineObject::GetBreakConditions の仮想関数の番号。
const GET_BREAK_CONDITIONS: u32 = 6;

/// 測った後に答える頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Asked {
    /// IDWriteTextLayout::GetMetrics。
    #[save(1)]
    Metrics {
        #[save(1)]
        this: u32,
        #[save(2)]
        out: u32,
    },
    /// IDWriteTextLayout2::GetMetrics。
    #[save(2)]
    Metrics1 {
        #[save(1)]
        this: u32,
        #[save(2)]
        out: u32,
    },
    /// GetLineMetrics。`more` は IDWriteTextLayout3 の版。
    #[save(3)]
    Lines {
        #[save(1)]
        this: u32,
        #[save(2)]
        out: u32,
        #[save(3)]
        room: u32,
        #[save(4)]
        total: u32,
        #[save(5)]
        more: bool,
    },
    /// GetClusterMetrics。
    #[save(4)]
    Clusters {
        #[save(1)]
        this: u32,
        #[save(2)]
        out: u32,
        #[save(3)]
        room: u32,
        #[save(4)]
        total: u32,
    },
    /// Draw。
    #[save(5)]
    Draw {
        #[save(1)]
        this: u32,
        #[save(2)]
        context: u32,
        #[save(3)]
        renderer: u32,
        #[save(4)]
        origin: [u32; 2],
    },
}

impl Asked {
    /// 頼まれたレイアウト。
    const fn this(self) -> u32 {
        match self {
            Self::Metrics { this, .. } | Self::Metrics1 { this, .. } | Self::Lines { this, .. } | Self::Clusters { this, .. } | Self::Draw { this, .. } => this,
        }
    }
}

/// オブジェクトの呼び出し一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Step {
    /// AddRef。
    #[save(1)]
    AddRef(#[save(1)] u32),
    /// 行の中のオブジェクトの GetMetrics。
    #[save(2)]
    Metrics(#[save(1)] u32),
    /// GetBreakConditions。
    #[save(3)]
    Breaks(#[save(1)] u32),
    /// 切り詰めの印の GetMetrics。
    #[save(4)]
    SignMetrics(#[save(1)] u32),
    /// Release。
    #[save(5)]
    Release(#[save(1)] u32),
}

/// 測りの段。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Phase {
    /// 寸法と条件を読む。
    #[save(1)]
    Reading,
    /// 切り詰めた行の印を読み直す。
    #[save(2)]
    Trimming,
    /// 前の参照を放す。
    #[save(3)]
    Releasing,
}

/// 測っている途中のレイアウト。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Measuring {
    /// 測った後に答える頼み。
    #[save(1)]
    asked: Asked,
    /// 残りの呼び出し (終わりから)。
    #[save(2)]
    rest: Vec<Step>,
    /// 答えを待っている呼び出し。
    #[save(3)]
    waiting: Step,
    /// 測った値。
    #[save(4)]
    measured: Measured,
    /// 測った値と共に持つ参照。
    #[save(5)]
    held: Vec<u32>,
    /// 段。
    #[save(6)]
    phase: Phase,
}

/// 文字列の中の、隣り合うオブジェクトの範囲の続きごとの、行の中のオブジェクトとその描画の効果 (範囲の順)。
///
/// 篩型で絞らない: 書式の範囲はどの並びでも (順に見るだけ)
fn inline_runs(layout: &Layout) -> Vec<Vec<(u32, u32)>> {
    let mut runs: Vec<Vec<(u32, u32)>> = vec![Vec::new()];
    for span in layout.styles.all().iter().filter(|span| host_len(span.first) < layout.text.len()) {
        match span.value.inline {
            0 => runs.push(Vec::new()),
            object => {
                if let Some(run) = runs.last_mut() {
                    run.push((object, span.value.effect));
                }
            }
        }
    }
    runs.retain(|run| !run.is_empty());
    runs
}

/// 範囲ごとの行の中のオブジェクト。
fn inline_objects(layout: &Layout) -> Vec<u32> {
    inline_runs(layout).iter().flatten().map(|(object, _)| *object).collect()
}

/// 測った値と共に持つ参照: 範囲ごとのオブジェクトと、その範囲の描画の効果。
fn held_of(layout: &Layout) -> Vec<u32> {
    inline_runs(layout).iter().flatten().flat_map(|(object, effect)| [*object, *effect]).filter(|object| *object != 0).collect()
}

/// 寸法か描画の前に、測る呼び出しか、前の参照を放す呼び出しがあるか。
///
/// 篩型で絞らない: レイアウトはどの値でも (比べるだけ)
fn unmeasured(layout: &Layout) -> bool {
    layout.measured.is_none() && !conflicts(layout) && (!inline_objects(layout).is_empty() || signed(layout) || !layout.held.is_empty())
}

/// 切り詰めの印を使うか。
const fn signed(layout: &Layout) -> bool {
    layout.format.sign != 0 && layout.format.trimming.granularity != 0
}

/// 測る呼び出し。並びは終わりから呼ぶ順。
fn steps(layout: &Layout) -> Vec<Step> {
    let objects = inline_objects(layout);
    let mut steps: Vec<Step> = held_of(layout).into_iter().map(Step::AddRef).collect();
    for run in inline_runs(layout) {
        steps.extend(run.iter().map(|(object, _)| Step::Metrics(*object)));
        steps.extend(run.iter().map(|(object, _)| Step::Breaks(*object)));
    }
    let mut again: Vec<u32> = Vec::new();
    for object in &objects {
        if !again.contains(object) {
            again.push(*object);
        }
    }
    steps.extend(again.into_iter().map(Step::Metrics));
    if signed(layout) {
        steps.push(Step::SignMetrics(layout.format.sign));
    }
    steps.reverse();
    steps
}

/// 頼み `asked` を、測るものがあれば測ってから答える。
///
/// # 契約
/// - 拒む: レイアウトでないポインタと、[`measured_answer`] の `End`
/// - 後: 測る呼び出しを始めるか、[`measured_answer`] の答え @test(sake::guests dwinline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 呼び出しの途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Asked) -> Result<Reply, End>)]
pub(super) fn answer(ctx: &mut Ctx<'_, '_, Dwrite>, asked: Asked) -> Result<Reply, End> {
    let layout = layout_at(ctx, API, asked.this())?;
    if !unmeasured(layout) {
        return measured_answer(ctx, asked);
    }
    let held = held_of(layout);
    let rest = steps(layout);
    let items = inline_objects(layout).iter().map(|object| Item { object: *object, ..Item::default() }).collect();
    let measuring = Measuring { asked, rest, waiting: Step::AddRef(0), measured: Measured { items, sign: None }, held, phase: Phase::Reading };
    next(ctx, measuring)
}

/// 次の呼び出し。呼び出しが尽きたら次の段へ進む。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Measuring) -> Result<Reply, End>)]
fn next(ctx: &mut Ctx<'_, '_, Dwrite>, mut measuring: Measuring) -> Result<Reply, End> {
    let Some(step) = measuring.rest.pop() else { return advanced(ctx, measuring) };
    measuring.waiting = step;
    let (object, slot, blocks): (u32, u32, &[usize]) = match step {
        Step::AddRef(object) => (object, ADD_REF, &[]),
        Step::Metrics(object) | Step::SignMetrics(object) => (object, GET_METRICS, &[16]),
        Step::Breaks(object) => (object, GET_BREAK_CONDITIONS, &[4, 4]),
        Step::Release(object) => (object, RELEASE, &[]),
    };
    let target = match ctx.method_at(ComObject(object), slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let args = core::iter::once(Arg::Value(object)).chain(blocks.iter().map(|size| Arg::Block(vec![0; *size]))).collect();
    Ok(leaf::call(ctx, target, args, &Next::Measuring(Box::new(measuring))))
}

/// 段の終わり: 切り詰める印を読み直し、測った値をレイアウトに据えて、前の参照を放し、頼みに答える。
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Measuring) -> Result<Reply, End>)]
fn advanced(ctx: &mut Ctx<'_, '_, Dwrite>, mut measuring: Measuring) -> Result<Reply, End> {
    let this = measuring.asked.this();
    if measuring.phase == Phase::Releasing {
        return measured_answer(ctx, measuring.asked);
    }
    let mut layout = layout_at(ctx, API, this)?.clone();
    if measuring.phase == Phase::Reading && signed(&layout) {
        layout.measured = Some(measuring.measured.clone());
        if composed(ctx, API, &layout)?.is_ok_and(|composed| composed.lines.iter().any(|line| line.sign.is_some())) {
            let sign = layout.format.sign;
            measuring.phase = Phase::Trimming;
            measuring.held.push(sign);
            measuring.rest = vec![Step::SignMetrics(sign), Step::AddRef(sign)];
            return next(ctx, measuring);
        }
    }
    let Some(Kind::Layout(layout)) = ctx.dll_mut().objects.kind_mut(this) else { return Err(unsupported(API, DwriteCase::NotObject)) };
    let old = core::mem::replace(&mut layout.held, measuring.held.clone());
    layout.measured = Some(measuring.measured.clone());
    measuring.phase = Phase::Releasing;
    measuring.rest = old.into_iter().rev().map(Step::Release).collect();
    next(ctx, measuring)
}

/// オブジェクトの答え `result` と引数の中身 `contents` を受けて、次の呼び出しへ進む。
///
/// # 契約
/// - 拒む: 中身の足りない答えなら `End`
/// - 後: 失敗した寸法は全て 0、失敗した条件は中立 @test(sake::guests dwinline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`next`] の失敗
///
/// 篩型で絞らない: ゲストの答えはどの値でも (受け取るだけ)
#[flux_rs::spec(fn(&mut Ctx<Dwrite>, Measuring, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(super) fn answered(ctx: &mut Ctx<'_, '_, Dwrite>, mut measuring: Measuring, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let failed = result.cast_signed() < 0;
    let words: Vec<u32> = if failed { Vec::new() } else { contents.concat().as_chunks().0.iter().map(|word| u32::from_le_bytes(*word)).collect() };
    let sizes: Words = words.first_chunk().copied().absent_default(Absent::PastEnd);
    match measuring.waiting {
        Step::Metrics(object) => {
            for item in measuring.measured.items.iter_mut().filter(|item| item.object == object) {
                item.metrics = sizes;
            }
        }
        Step::Breaks(object) => {
            for item in measuring.measured.items.iter_mut().filter(|item| item.object == object) {
                item.conditions = words.first_chunk().copied().absent_default(Absent::PastEnd);
            }
        }
        Step::SignMetrics(_) => measuring.measured.sign = Some(sizes),
        Step::AddRef(_) | Step::Release(_) => {}
    }
    if !failed && matches!(measuring.waiting, Step::Metrics(_) | Step::SignMetrics(_)) && words.len() < 4 {
        return Err(state("行の中のオブジェクトの寸法"));
    }
    next(ctx, measuring)
}
