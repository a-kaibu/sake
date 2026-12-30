//! 手順を進める: 頼むことを行い、手続きへの知らせはゲストの呼び出しとして待つ。

mod finishing;
use sake_msacm32_core::script::{Shown, Values};
use self::finishing::finish;
mod operation;
pub(super) use self::operation::{Operation};
use sake_save::Save;
use super::flow::{self, Start};
use super::manage::{self};
use sake_msacm32_core::script::{Answer, Param, Script, Step, Stop, Want, Whom};
use super::Added;
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::{self, Departure};
use crate::{Msacm32, Next};
use crate::driver::NOERROR;
use crate::needs::{self};
use sake::win::state;

/// 並びを確かめて知らせた後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate) enum Refreshed {
    /// acmDriverEnum の列挙。
    Enum {
        /// 呼び返しと、その値と、旗。
        target: u32,
        instance: u32,
        flags: u32,
    },
    /// acmMetrics の優先の順位。
    Priority {
        /// 聞いたハンドルと、書く先。
        object: u32,
        out: u32,
    },
}

/// 手順の終わり。
enum Done {
    /// 関数の値。
    Answer(u32),
    /// 足した駆動部。
    Added(Added),
    /// 開いた駆動部。
    Opened(Whom),
    /// 駆動部の説明。
    Described(Vec<u8>),
    /// 形式の種類の説明。
    Tagged(Vec<u8>),
    /// 開いた流れか、Windows の駆動部で開くこと。
    Started(Start),
    /// 大きさ。
    Sized(u32),
    /// 並びを知らせ終えた。
    Refreshed(Refreshed),
    /// 片付け終えた。片付けた後の続き。
    Left(Departure),
}

/// 進めている関数。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Job {
    /// 手順。
    operation: Operation,
    /// 覚えた答え。
    past: Vec<Answer>,
    /// 手順の間だけ使うヒープの入れ物。
    memory: Vec<u32>,
    /// 待っている知らせが中身を渡したか。
    lent: bool,
}

/// 手順 `operation` を初めから進める。
///
/// # 契約
/// - 拒む: 答えの要ること、扱わない使い方
/// - 後: 手順の終わり @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる script — 途中の答えまで進む
#[flux_rs::spec(fn(&mut Script, &Operation) -> Result<Done, Stop>)]
fn walk(script: &mut Script<'_>, operation: &Operation) -> Step<Done> {
    Ok(match operation {
        Operation::Add { whom, global, others, .. } => match manage::add(script, *whom, *global, others)? {
            Ok(added) => Done::Added(added),
            Err(answer) => Done::Answer(answer),
        },
        Operation::Remove { whom, others, .. } => {
            manage::remove(script, *whom, others.as_deref())?;
            Done::Answer(NOERROR)
        }
        Operation::Refresh { everyone, then } => {
            script.ask(Want::Quiet)?;
            manage::announce(script, everyone)?;
            Done::Refreshed(*then)
        }
        Operation::Leave { everyone, departure } => {
            manage::leave(script, everyone)?;
            Done::Left(*departure)
        }
        Operation::Open { whom, .. } => match manage::open(script, *whom)? {
            Ok(whom) => Done::Opened(whom),
            Err(answer) => Done::Answer(answer),
        },
        Operation::Close { whom, .. } => {
            script.tell(*whom, sake_msacm32_core::script::CLOSE, Values::default())?;
            Done::Answer(NOERROR)
        }
        Operation::Details { whom, .. } => {
            let asked = sake_msacm32_core::script::block(&[manage::DETAILS_SIZE], host_len(manage::DETAILS_SIZE));
            let told = script.show(*whom, sake_msacm32_core::script::DETAILS, Shown { block: asked, second: 0 })?;
            if told.value == NOERROR { Done::Described(told.block) } else { Done::Answer(told.value) }
        }
        Operation::Tag { whom, index, tag, flags, .. } => {
            let asked = sake_msacm32_core::script::block(&[manage::TAG_SIZE, *index, *tag], host_len(manage::TAG_SIZE));
            let told = script.show(*whom, sake_msacm32_core::script::TAG_DETAILS, Shown { block: asked, second: *flags })?;
            if told.value == NOERROR { Done::Tagged(told.block) } else { Done::Answer(told.value) }
        }
        Operation::Suggest(asked) => Done::Answer(manage::suggest(script, asked)?),
        Operation::Begin { asked, .. } => Done::Started(flow::begin(script, asked)?),
        Operation::Size { begun, bytes, back, .. } => match flow::size(script, begun, *bytes, *back)? {
            Ok(size) => Done::Sized(size),
            Err(answer) => Done::Answer(answer),
        },
        Operation::Prepare { handle, begun, head } => Done::Answer(flow::prepare(script, begun, *handle, head)?),
        Operation::Convert { begun, head, flags } => Done::Answer(flow::convert(script, begun, head, *flags)?),
        Operation::Unprepare { begun, head, before, .. } => Done::Answer(flow::unprepare(script, begun, head, before)?),
        Operation::End { begun, .. } => Done::Answer(flow::end(script, begun)?),
    })
}

/// 手順 `operation` を始める。
///
/// # 契約
/// - 拒む: [`advance`] の拒むもの
/// - 後: [`advance`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Operation) -> Result<Reply, End>)]
pub(super) fn start(ctx: &mut Ctx<'_, '_, Msacm32>, operation: Operation) -> Result<Reply, End> {
    advance(ctx, Job { operation, past: Vec::new(), memory: Vec::new(), lent: false })
}

/// 手順を、終わるか手続きの戻りを待つまで進める。
///
/// # 契約
/// - 拒む: 手順の扱わない使い方と、書けない番地と、取れないヒープは `Unsupported`
/// - 後: 終われば関数の値 ([`finish`])、待つならゲストの呼び出し @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Job) -> Result<Reply, End>)]
fn advance(ctx: &mut Ctx<'_, '_, Msacm32>, mut job: Job) -> Result<Reply, End> {
    loop {
        let api = job.operation.api();
        let outcome = walk(&mut Script::new(&job.past), &job.operation);
        let value = match outcome {
            Ok(done) => return finish(ctx, job, done),
            Err(Stop::Refuse(case)) => return Err(unsupported(api, case)),
            Err(Stop::Want(Want::Send { whom, message, first, second })) => {
                job.lent = matches!(first, Param::Block(_)) || matches!(second, Param::Block(_));
                let args = vec![Arg::Value(whom.instance), Arg::Value(whom.module), Arg::Value(message), arg(first), arg(second)];
                return Ok(leaf::call(ctx, whom.procedure, args, &Next::Own(Box::new(job))));
            }
            Err(Stop::Want(Want::Place(size))) => {
                let at = ctx.heap_alloc(size)?.ok_or(unsupported(api, Msacm32Case::OwnMemory))?;
                job.memory.push(at);
                at
            }
            Err(Stop::Want(Want::Store { at, bytes })) => {
                abi::write_bytes(ctx.process(), ctx.env(), Va::new(at), &bytes).or_unsupported(api, Msacm32Case::UnwritableOut)?;
                0
            }
            Err(Stop::Want(Want::Alias(module))) => {
                let block = needs::module_alias(ctx, module).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?;
                job.past.push(Answer { value: 0, block });
                continue;
            }
            Err(Stop::Want(Want::Quiet)) => {
                ctx.set_last_error(WinError::SUCCESS)?;
                0
            }
        };
        job.past.push(Answer { value, block: Vec::new() });
    }
}

/// 手続きへ渡す引数。
///
/// # 契約
/// - 後: 値か、スタックに置く中身 @test(sake::guests acmuser::the_default_host_matches_windows)
fn arg(param: Param) -> Arg {
    match param {
        Param::Value(value) => Arg::Value(value),
        Param::Block(bytes) => Arg::Block(bytes),
    }
}

/// 待っていた手続きが `result` で戻った続き。`contents` は渡した中身を読み戻したもの。
///
/// # 契約
/// - 拒む: 渡した中身が無ければ `End`。[`advance`] の拒むもの
/// - 後: 手続きの値と中身を答えとして覚え、[`advance`] で進める @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Job, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Msacm32>, mut job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let block = if job.lent { contents.first().cloned().ok_or(state("駆動部へ渡した中身"))? } else { Vec::new() };
    job.past.push(Answer { value: result, block });
    advance(ctx, job)
}
