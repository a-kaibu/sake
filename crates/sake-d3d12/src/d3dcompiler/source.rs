//! ゲストの関数の呼び出し・ヒープ・ID3DBlob・最後のエラーの頼みを果たすところ。仕事は [`sake_d3d12_core::compiler::source`] にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{self, Api, api};
use sake::win::callback::{Arg, Callback};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake::win::{Reply, state};
use sake_d3d12_core::compiler::source::compile::{Compile, Compile2, CompileFromFile};
use sake_d3d12_core::compiler::source::disassemble::Disassemble;
use sake_d3d12_core::compiler::source::files::{ReadFileToBlob, WriteBlobToFile};
use sake_d3d12_core::compiler::source::preprocessing::Preprocess;
use sake_d3d12_core::compiler::source::{Got, Work};
use sake_save::Save;
use sake_winapi::invoke::{Argument, Returned};

use super::views::guest;
use super::{D3dcompiler, blob};

/// ソースとファイルを扱う関数。
pub static APIS: [Api; 7] = [
    api!(D3dcompiler, "D3DCompile", narrow step(guest) Compile),
    api!(D3dcompiler, "D3DCompile2", narrow step(guest) Compile2),
    api!(D3dcompiler, "D3DCompileFromFile", narrow step(guest) CompileFromFile),
    api!(D3dcompiler, "D3DDisassemble", narrow step(guest) Disassemble),
    api!(D3dcompiler, "D3DPreprocess", narrow step(guest) Preprocess),
    api!(D3dcompiler, "D3DReadFileToBlob", narrow step(guest) ReadFileToBlob),
    api!(D3dcompiler, "D3DWriteBlobToFile", narrow step(guest) WriteBlobToFile),
];

/// 番地 `target` の関数を `args` で呼び、戻ったら続きを進める。
fn invoke<N: Save + Clone + Debug + 'static>(target: u32, args: Vec<Argument>, keep: Keep<N>) -> Carried<Got, N> {
    let args = args.into_iter().map(|argument| match argument {
        Argument::Value(value) => Arg::Value(value),
        Argument::LongPtr(value) => Arg::Exact(value),
        Argument::Block(bytes) => Arg::Block(bytes),
        Argument::Double(value) => Arg::Double(value),
    });
    Carried::Later(Reply::Call(Callback { target, args: args.collect(), then: keep.then() }))
}

impl Carry<D3dcompiler> for Work {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, keep: Keep<N>) -> Result<Carried<Got, N>, End> {
        let got = match self {
            Self::Kernel(name, args) => return Ok(invoke(ctx.function_address(api::Dll::Kernel32, name)?, args, keep)),
            Self::At(target, args) => return Ok(invoke(target, args, keep)),
            Self::Alloc(size) => Got::Word(ctx.heap_alloc(size)?),
            Self::Free(at) => {
                ctx.heap_return(at, "ID3DBlob の中身のブロック")?;
                Got::Done
            }
            Self::LastError => Got::Word(Some(ctx.last_error()?)),
            Self::ClearError => {
                ctx.set_last_error(WinError::SUCCESS)?;
                Got::Done
            }
            Self::Blob(bytes) => match blob::made(ctx, &bytes)? {
                Ok(address) => Got::Word(Some(address)),
                Err(reply) => return Ok(Carried::Later(reply)),
            },
        };
        Ok(Carried::Now(got, keep))
    }

    fn received(arrived: Arrived<'_>) -> Result<Got, End> {
        match arrived {
            Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
            Arrived::Returned(value, blocks) => Ok(Got::Returned(Returned { value, blocks: blocks.to_vec() })),
            Arrived::Woken(_) => Err(state("関数の戻りを待つ続きに、待ちの解けた知らせが届いた")),
        }
    }
}
