//! 仕事を終えて答える。

use sake_msacm32_core::drivers::{Start, SUPPORT_AT};
use sake_msacm32_core::script::{with_word, word};
use super::super::{OwnFlow, OpenOwn};
use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::env::abi::{self, Guest as _};
use sake::win::step::{Guest, concluded, ended};
use sake_msacm32_core::beginning::built_in;
use sake_msacm32_core::describing::hand;
use sake::win::api::unsupported;
use sake_msacm32_core::cases::Msacm32Case;
use sake::win::ctx::Ctx;
use crate::Msacm32;
use sake_msacm32_core::answers::{INVALPARAM, NOERROR, NOTPOSSIBLE};
use crate::view;
use sake_msacm32_core::describe::driver::converted as described;
use sake_msacm32_core::describe::tag::converted as tagged;
use sake::win::state;
use super::*;

/// 手順の終わり `done` を状態と出力先へ写し、関数の値を返す。
///
/// # 契約
/// - 拒む: 書けない出力先、直せない文字列、尽きたハンドルは `Unsupported`
/// - 後: 手順だけのヒープを放し、足した・開いた・閉じたものを表へ写す @test(sake::guests acmuser::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 表へ写した後で止まることがある
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, Job, Done) -> Result<Reply, End>)]
pub(super) fn finish(ctx: &mut Ctx<'_, '_, Msacm32>, job: Job, done: Done) -> Result<Reply, End> {
    let Job { operation, memory, departure, .. } = job;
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
                let id = sake_msacm32_core::state::handles::id(serial).ok_or(unsupported(api, Msacm32Case::DriversRunOut))?;
                ctx.dll_mut().handles.enlist(serial, added);
                abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(id)).or_unsupported(api, Msacm32Case::UnwritableOut)?;
            }
            NOERROR
        }
        Done::Opened(whom) => {
            if let Operation::Open { serial, out, .. } = operation {
                let handle = ctx.dll_mut().handles.issue_open().ok_or(unsupported(api, Msacm32Case::DriversRunOut))?;
                ctx.dll_mut().handles.opened_own.insert(handle, OpenOwn { serial, whom });
                abi::write_bytes(ctx.process(), ctx.env(), out.at(), &out.encoded(handle)).or_unsupported(api, Msacm32Case::UnwritableOut)?;
            }
            NOERROR
        }
        Done::Described(block) => {
            let Operation::Details { whom, local, out, size, kind } = operation else { return Err(state("説明を聞かない手順")) };
            let support = word(&block, SUPPORT_AT) | local;
            let block = with_word(with_word(block, SUPPORT_AT, support), 0, size);
            let told = described(ctx.view().core.code_page, block, kind, whom.width).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?;
            let process = ctx.process();
            let (_, _, env) = ctx.parts();
            hand(&mut Guest::new(env, process), Va::new(out), told, size, kind).map_err(|halt| ended(api, halt))?
        }
        Done::Tagged(block) => {
            let Operation::Tag { out, kind, .. } = operation else { return Err(state("種類を聞かない手順")) };
            let told = tagged(ctx.view().core.code_page, block, kind).ok_or(unsupported(api, Msacm32Case::UnmeasuredText))?;
            abi::write_bytes(ctx.process(), ctx.env(), Va::new(out.wrapping_add(4)), &told).or_unsupported(api, Msacm32Case::UnwritableOut)?;
            NOERROR
        }
        Done::Left => {
            ctx.dll_mut().handles.added.clear();
            return departure.ok_or(state("片付けの続き"))?.resume(ctx);
        }
        Done::Started(Start::Answer(answer)) => answer,
        Done::Started(Start::BuiltIn) => {
            let Operation::Begin { args, .. } = operation else { return Ok(Reply::Return(NOTPOSSIBLE)) };
            let outcome = built_in(view::driven(ctx), args);
            return concluded(ctx, api, outcome);
        }
        Done::Started(Start::Made(begun)) => {
            if let Operation::Begin { asked, args, .. } = &operation {
                ctx.dll_mut().handles.flows.insert(asked.handle, OwnFlow::new(begun));
                abi::write_bytes(ctx.process(), ctx.env(), args.out.at(), &args.out.encoded(asked.handle)).or_unsupported(api, Msacm32Case::UnwritableOut)?;
            }
            NOERROR
        }
        Done::Sized(size) => {
            if let Operation::Size { out, .. } = operation {
                put(ctx, api, out, size)?;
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
/// - 失敗: 変えうる ctx — 表から除いた後で止まる
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &Operation, u32) -> Result<(), End>)]
pub(super) fn settle(ctx: &mut Ctx<'_, '_, Msacm32>, operation: &Operation, answer: u32) -> Result<(), End> {
    let dropped = matches!(operation, Operation::Unprepare { head, before, .. } if answer == INVALPARAM && head.buffers != *before);
    if answer != NOERROR && !dropped {
        return Ok(());
    }
    match operation {
        Operation::Remove { serial, .. } => {
            ctx.dll_mut().handles.dismiss(*serial);
        }
        Operation::Close { handle, .. } => {
            ctx.dll_mut().handles.opened_own.remove(handle);
        }
        Operation::Prepare { handle, head, .. } => {
            if let Some(flow) = ctx.dll_mut().handles.flows.get_mut(handle) {
                flow.prepared.insert(head.at, head.buffers);
            }
        }
        Operation::Unprepare { handle, head, .. } => {
            if let Some(flow) = ctx.dll_mut().handles.flows.get_mut(handle) {
                flow.prepared.remove(&head.at);
            }
        }
        Operation::End { handle, begun } => {
            ctx.dll_mut().handles.flows.remove(handle);
            ctx.heap_return(begun.at, "変換の流れのブロック")?;
        }
        Operation::Add { .. } | Operation::Leave { .. } | Operation::Open { .. } | Operation::Details { .. } | Operation::Tag { .. } | Operation::Suggest(_) | Operation::Begin { .. } | Operation::Size { .. } | Operation::Convert { .. } => {}
    }
    Ok(())
}

/// `addr` に語を書く。
///
/// # 契約
/// - 拒む: 書けなければ `api` の `End`
/// - 後: 小さい端の順の語 @test(sake::guests acmuser::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Msacm32>, &str, u32, u32) -> Result<(), End>)]
fn put(ctx: &mut Ctx<'_, '_, Msacm32>, api: &'static str, addr: u32, word: u32) -> Result<(), End> {
    abi::write_bytes(ctx.process(), ctx.env(), Va::new(addr), &word.to_le_bytes()).or_unsupported(api, Msacm32Case::UnwritableOut)
}
