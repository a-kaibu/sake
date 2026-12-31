//! 手順を進める: 頼むことを行い、手続きへの知らせはゲストの呼び出しとして待つ。

mod finishing;
use self::finishing::finish;
use sake_save::Save;
use sake_msacm32_core::script::{Answer, Param, Script, Stop, Want};
pub(super) use sake_msacm32_core::drivers::{Done, Operation, walk};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::{self, Departure};
use crate::{Msacm32, Next};
use crate::needs::{self};
use sake::win::state;
use sake_msacm32_core::script::Whom;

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
    /// プロセスの終わりの片付けなら、その後の続き。
    departure: Option<Departure>,
}

/// 手順 `operation` を始める。
///
/// # 契約
/// - 拒む: [`advance`] の拒むもの
/// - 後: [`advance`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Operation) -> Result<Reply, End>)]
pub(crate) fn start(ctx: &mut Ctx<'_, '_, Msacm32>, operation: Operation) -> Result<Reply, End> {
    advance(ctx, Job { operation, past: Vec::new(), memory: Vec::new(), lent: false, departure: None })
}

/// 終わるプロセスの片付けの手順を始める。終われば `departure` を続ける。
///
/// # 契約
/// - 拒む: [`advance`] の拒むもの
/// - 後: [`advance`] の答え @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Vec<Whom>, Departure) -> Result<Reply, End>)]
pub(super) fn depart(ctx: &mut Ctx<'_, '_, Msacm32>, everyone: Vec<Whom>, departure: Departure) -> Result<Reply, End> {
    advance(ctx, Job { operation: Operation::Leave { everyone }, past: Vec::new(), memory: Vec::new(), lent: false, departure: Some(departure) })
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
        Param::Signed(value) => Arg::Signed(value),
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
