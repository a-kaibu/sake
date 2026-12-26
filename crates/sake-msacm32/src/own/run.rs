//! 手順を進める: 頼むことを行い、手続きへの知らせはゲストの呼び出しとして待つ。

use sake_save::Save;
use super::flow::{self, Beginning, Begun, Head, Start};
use super::manage::{self, SUPPORT_AT, Suggestion};
use super::script::{Answer, Param, Script, Step, Stop, Want, Whom, with_word, word};
use super::{Added, Buffers, OwnFlow, OpenOwn};
use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::Reply;
use sake::win::env::abi::{self, Guest};
use sake::win::api::unsupported;
use sake::win::callback::Arg;
use crate::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::leaf::{self, Departure};
use crate::{Msacm32, Next};
use crate::driver::{INVALPARAM, NOERROR, NOTPOSSIBLE, put};
use crate::needs::{self, Text};
use crate::{details, driver, metrics, stream, tags};
use sake::win::state;

/// 並びを確かめて知らせた後の続き。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(in crate) enum Refreshed {
    /// acmDriverEnum の列挙。
    #[save(1)]
    Enum {
        /// 呼び返しと、その値と、旗。
        #[save(1)]
        target: u32,
        #[save(2)]
        instance: u32,
        #[save(3)]
        flags: u32,
    },
    /// acmMetrics の優先の順位。
    #[save(2)]
    Priority {
        /// 聞いたハンドルと、書く先。
        #[save(1)]
        object: u32,
        #[save(2)]
        out: u32,
    },
}

/// 進める手順。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Operation {
    /// acmDriverAddA/W。
    #[save(1)]
    Add {
        /// 足した順の番号と、受け手。
        #[save(1)]
        serial: u32,
        #[save(2)]
        whom: Whom,
        /// 全てのプロセスの駆動部として足すか。
        #[save(3)]
        global: bool,
        /// 他の駆動部。
        #[save(4)]
        others: Vec<Whom>,
        /// HACMDRIVERID を書く先。
        #[save(5)]
        out: u32,
        /// 関数の文字の種類。
        #[save(6)]
        kind: Text,
    },
    /// acmDriverRemove。
    #[save(2)]
    Remove {
        /// 番号と受け手。
        #[save(1)]
        serial: u32,
        #[save(2)]
        whom: Whom,
        /// 後で知らせる他の駆動部。
        #[save(3)]
        others: Option<Vec<Whom>>,
    },
    /// 並びを確かめて入れ替えた知らせ。
    #[save(3)]
    Refresh {
        /// 全ての駆動部。並びの順。
        #[save(1)]
        everyone: Vec<Whom>,
        /// 続き。
        #[save(2)]
        then: Refreshed,
    },
    /// プロセスの終わりの片付け。
    #[save(4)]
    Leave {
        /// 全ての駆動部。並びの順。
        #[save(1)]
        everyone: Vec<Whom>,
        /// 片付けた後の続き。
        #[save(2)]
        departure: Departure,
    },
    /// acmDriverOpen。
    #[save(5)]
    Open {
        /// 番号と受け手。
        #[save(1)]
        serial: u32,
        #[save(2)]
        whom: Whom,
        /// HACMDRIVER を書く先。
        #[save(3)]
        out: u32,
    },
    /// acmDriverClose。
    #[save(6)]
    Close {
        /// HACMDRIVER と受け手。
        #[save(1)]
        handle: u32,
        #[save(2)]
        whom: Whom,
    },
    /// acmDriverDetailsA/W。
    #[save(7)]
    Details {
        /// 受け手。
        #[save(1)]
        whom: Whom,
        /// 説明の fdwSupport に足す印。
        #[save(2)]
        local: u32,
        /// 写す先と、写すバイト数と、文字の種類。
        #[save(3)]
        out: u32,
        #[save(4)]
        size: u32,
        #[save(5)]
        kind: Text,
    },
    /// acmFormatTagDetailsA/W。
    #[save(8)]
    Tag {
        /// 受け手。
        #[save(1)]
        whom: Whom,
        /// dwFormatTagIndex と dwFormatTag と fdwDetails。
        #[save(2)]
        index: u32,
        #[save(3)]
        tag: u32,
        #[save(4)]
        flags: u32,
        /// 写す先と文字の種類。
        #[save(5)]
        out: u32,
        #[save(6)]
        kind: Text,
    },
    /// acmFormatSuggest。
    #[save(9)]
    Suggest(#[save(1)] Suggestion),
    /// acmStreamOpen。
    #[save(10)]
    Begin {
        /// 開く引数。
        #[save(1)]
        asked: Beginning,
        /// acmStreamOpen の引数。
        #[save(2)]
        args: stream::OpenArgs,
    },
    /// acmStreamSize。
    #[save(11)]
    Size {
        /// 流れ。
        #[save(1)]
        begun: Begun,
        /// バイト数と、先から元を聞くか。
        #[save(2)]
        bytes: u32,
        #[save(3)]
        back: bool,
        /// 書く先。
        #[save(4)]
        out: u32,
    },
    /// acmStreamPrepareHeader。
    #[save(12)]
    Prepare {
        /// HACMSTREAM と流れと頭。
        #[save(1)]
        handle: u32,
        #[save(2)]
        begun: Begun,
        #[save(3)]
        head: Head,
    },
    /// acmStreamConvert。
    #[save(13)]
    Convert {
        /// 流れと頭と旗。
        #[save(1)]
        begun: Begun,
        #[save(2)]
        head: Head,
        #[save(3)]
        flags: u32,
    },
    /// acmStreamUnprepareHeader。
    #[save(14)]
    Unprepare {
        /// HACMSTREAM と流れと頭。
        #[save(1)]
        handle: u32,
        #[save(2)]
        begun: Begun,
        #[save(3)]
        head: Head,
        /// 用意したときの元と先。
        #[save(4)]
        before: Buffers,
    },
    /// acmStreamClose。
    #[save(15)]
    End {
        /// HACMSTREAM と流れ。
        #[save(1)]
        handle: u32,
        #[save(2)]
        begun: Begun,
    },
}

impl Operation {
    /// 呼ばれた関数の名前。
    const fn api(&self) -> &'static str {
        match self {
            Operation::Add { kind: Text::Ansi, .. } => "acmDriverAddA",
            Operation::Add { kind: Text::Wide, .. } => "acmDriverAddW",
            Operation::Remove { .. } => "acmDriverRemove",
            Operation::Refresh { then: Refreshed::Enum { .. }, .. } => "acmDriverEnum",
            Operation::Refresh { then: Refreshed::Priority { .. }, .. } => "acmMetrics",
            Operation::Leave { .. } => "ExitProcess",
            Operation::Open { .. } => "acmDriverOpen",
            Operation::Close { .. } => "acmDriverClose",
            Operation::Details { kind: Text::Ansi, .. } => "acmDriverDetailsA",
            Operation::Details { kind: Text::Wide, .. } => "acmDriverDetailsW",
            Operation::Tag { kind: Text::Ansi, .. } => "acmFormatTagDetailsA",
            Operation::Tag { kind: Text::Wide, .. } => "acmFormatTagDetailsW",
            Operation::Suggest(_) => "acmFormatSuggest",
            Operation::Begin { .. } => "acmStreamOpen",
            Operation::Size { .. } => "acmStreamSize",
            Operation::Prepare { .. } => "acmStreamPrepareHeader",
            Operation::Convert { .. } => "acmStreamConvert",
            Operation::Unprepare { .. } => "acmStreamUnprepareHeader",
            Operation::End { .. } => "acmStreamClose",
        }
    }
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
    #[save(1)]
    operation: Operation,
    /// 覚えた答え。
    #[save(2)]
    past: Vec<Answer>,
    /// 手順の間だけ使うヒープの入れ物。
    #[save(3)]
    memory: Vec<u32>,
    /// 待っている知らせが中身を渡したか。
    #[save(4)]
    lent: bool,
}

/// 手順 `operation` を初めから進める。
///
/// # 契約
/// - 拒む: 答えの要ること、扱わない使い方
/// - 後: 手順の終わり @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: script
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
            script.tell(*whom, super::script::CLOSE, 0, 0)?;
            Done::Answer(NOERROR)
        }
        Operation::Details { whom, .. } => {
            let asked = super::script::block(&[manage::DETAILS_SIZE], host_len(manage::DETAILS_SIZE));
            let told = script.show(*whom, super::script::DETAILS, asked, 0)?;
            if told.value == NOERROR { Done::Described(told.block) } else { Done::Answer(told.value) }
        }
        Operation::Tag { whom, index, tag, flags, .. } => {
            let asked = super::script::block(&[manage::TAG_SIZE, *index, *tag], host_len(manage::TAG_SIZE));
            let told = script.show(*whom, super::script::TAG_DETAILS, asked, *flags)?;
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
/// - 変える: ctx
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
/// - 変える: ctx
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで進んで止まる
///
/// 篩型で絞らない: 値はどの値でも (覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Job, u32, &[Vec<u8>]) -> Result<Reply, End>)]
pub(crate) fn returned(ctx: &mut Ctx<'_, '_, Msacm32>, mut job: Job, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
    let block = if job.lent { contents.first().cloned().ok_or(state("駆動部へ渡した中身"))? } else { Vec::new() };
    job.past.push(Answer { value: result, block });
    advance(ctx, job)
}

/// 手順の終わり `done` を状態と出力先へ写し、関数の値を返す。
///
/// # 契約
/// - 拒む: 書けない出力先、直せない文字列、尽きたハンドルは `Unsupported`
/// - 後: 手順だけのヒープを放し、足した・開いた・閉じたものを表へ写す @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表へ写した後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Job, Done) -> Result<Reply, End>)]
fn finish(ctx: &mut Ctx<'_, '_, Msacm32>, job: Job, done: Done) -> Result<Reply, End> {
    let Job { operation, memory, .. } = job;
    let api = operation.api();
    let kept = if let Done::Started(Start::Made(begun)) = &done { begun.at } else { 0 };
    for at in memory.into_iter().filter(|at| *at != kept) {
        ctx.heap_return(at, "変換の手順のブロック")?;
    }
    let answer = match done {
        Done::Answer(answer) => {
            settle(ctx, &operation, answer)?;
            answer
        }
        Done::Added(added) => {
            if let Operation::Add { serial, out, .. } = operation {
                let id = super::id(serial).ok_or(unsupported(api, Msacm32Case::DriversRunOut))?;
                ctx.dll_mut().enlist(serial, added);
                put(ctx, api, out, 0, id)?;
            }
            NOERROR
        }
        Done::Opened(whom) => {
            if let Operation::Open { serial, out, .. } = operation {
                let handle = ctx.dll_mut().issue_open().ok_or(unsupported(api, Msacm32Case::DriversRunOut))?;
                ctx.dll_mut().opened_own.insert(handle, OpenOwn { serial, whom });
                put(ctx, api, out, 0, handle)?;
            }
            NOERROR
        }
        Done::Described(block) => {
            let Operation::Details { local, out, size, kind, .. } = operation else { return Err(state("説明を聞かない手順")) };
            let support = word(&block, SUPPORT_AT) | local;
            let block = with_word(with_word(block, SUPPORT_AT, support), 0, size);
            let told = details::converted(ctx, block, kind).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?;
            return details::hand(ctx, api, out, told, size, kind);
        }
        Done::Tagged(block) => {
            let Operation::Tag { out, kind, .. } = operation else { return Err(state("種類を聞かない手順")) };
            let told = tags::converted(ctx, block, kind).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?;
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(out.wrapping_add(4)), &told).or_unsupported(api, Msacm32Case::UnwritableOut)?;
            NOERROR
        }
        Done::Refreshed(Refreshed::Enum { target, instance, flags }) => return driver::listed(ctx, target, instance, flags),
        Done::Refreshed(Refreshed::Priority { object, out }) => return metrics::priority(ctx, object, out),
        Done::Left(departure) => {
            ctx.dll_mut().added.clear();
            return departure.resume(ctx);
        }
        Done::Started(Start::Answer(answer)) => answer,
        Done::Started(Start::BuiltIn) => {
            let Operation::Begin { args, .. } = operation else { return Ok(Reply::Return(NOTPOSSIBLE)) };
            return stream::open_built_in(ctx, args);
        }
        Done::Started(Start::Made(begun)) => {
            if let Operation::Begin { asked, args } = &operation {
                ctx.dll_mut().flows.insert(asked.handle, OwnFlow::new(begun));
                put(ctx, api, args.out, 0, asked.handle)?;
            }
            NOERROR
        }
        Done::Sized(size) => {
            if let Operation::Size { out, .. } = operation {
                put(ctx, api, out, 0, size)?;
            }
            NOERROR
        }
    };
    Ok(Reply::Return(answer))
}

/// 関数の値 `answer` で終わった手順の、表の変わり方。
///
/// # 契約
/// - 後: 断られていなければ、外した・閉じた駆動部と閉じた流れを表から除き、用意した頭を覚える。下ろした頭は、元と先が変わっていても忘れる @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 拒む: 流れの置き場が使っているブロックでなければ内部の不変条件の違反
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 表から除いた後で止まる
///
/// 篩型で絞らない: 値はどの値でも (比べるだけ)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &Operation, u32) -> Result<(), End>)]
fn settle(ctx: &mut Ctx<'_, '_, Msacm32>, operation: &Operation, answer: u32) -> Result<(), End> {
    let dropped = matches!(operation, Operation::Unprepare { head, before, .. } if answer == INVALPARAM && head.buffers != *before);
    if answer != NOERROR && !dropped {
        return Ok(());
    }
    match operation {
        Operation::Remove { serial, .. } => {
            ctx.dll_mut().dismiss(*serial);
        }
        Operation::Close { handle, .. } => {
            ctx.dll_mut().opened_own.remove(handle);
        }
        Operation::Prepare { handle, head, .. } => {
            if let Some(flow) = ctx.dll_mut().flows.get_mut(handle) {
                flow.prepared.insert(head.at, head.buffers);
            }
        }
        Operation::Unprepare { handle, head, .. } => {
            if let Some(flow) = ctx.dll_mut().flows.get_mut(handle) {
                flow.prepared.remove(&head.at);
            }
        }
        Operation::End { handle, begun } => {
            ctx.dll_mut().flows.remove(handle);
            ctx.heap_return(begun.at, "変換の流れのブロック")?;
        }
        Operation::Add { .. } | Operation::Refresh { .. } | Operation::Leave { .. } | Operation::Open { .. } | Operation::Details { .. } | Operation::Tag { .. } | Operation::Suggest(_) | Operation::Begin { .. } | Operation::Size { .. } | Operation::Convert { .. } => {}
    }
    Ok(())
}
