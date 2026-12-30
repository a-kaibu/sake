//! 呼び出し元が引数を捨てる呼び方 (cdecl) の関数の行 (`api!(Dll, "名前", cdecl step(ビュー) 型)` は 32 ビットだけ、
//! `cdecl portable step` は両方の幅)。
//!
//! 32 ビットでは表の引数の数が 0 (戻るときに何も捨てない) なので、引数は呼び出しのスタックから読む。x64 は呼び出しの
//! スロットから他の関数と同じように読む。

use sake_save::Save;
use sake_winapi::portable::stacked_bytes;
use sake_winapi::step::Operation;

use super::super::portable::{PortableArgs, read};
use super::{Carry, driven};
use crate::end::{End, Unsupported};
use crate::win::api::Call;
use crate::win::ctx::{Ctx, DllState, SetsLastError, alone};
use crate::win::leaf::Loans;
use crate::win::word::Word;
use crate::win::{Env, Reply, Windows, state};

/// 呼ばれた cdecl の関数を始める。
///
/// # Errors
///
/// 引数の数が合わないか、状態を借りられないか、処理の失敗。
pub fn begin_stacked<D: SetsLastError + DllState, O: Operation<Ask: Carry<D>, Next: Save>>(
    view: impl for<'a> Fn(&'a mut Ctx<'_, '_, D>) -> O::State<'a>,
    loans: &mut Loans<'_>,
    process: (&mut Windows, &mut Env<'_>),
    call: &Call<'_>,
) -> Result<Reply, End> {
    alone(
        |ctx: &mut Ctx<'_, '_, D>, ()| {
            let args = if call.is_slots() {
                read::<O::Args>(call)?
            } else {
                let first = ctx.stack_args()?;
                let bytes = match ctx.read_vec_or_raise(first, stacked_bytes(<O::Args as PortableArgs>::ARGS))? {
                    Ok(bytes) => bytes,
                    Err(raised) => return Ok(raised),
                };
                let slots: Vec<u64> = bytes.as_chunks::<4>().0.iter().map(|word| u64::from(u32::from_le_bytes(*word))).collect();
                let args = <O::Args as PortableArgs>::from_slots(&slots, Word::Narrow).ok_or(state("引数の数が表と違う"))?;
                args.map_err(|lost| End::Unsupported(Unsupported::Wide { api: call.api.name, lost }))?
            };
            let step = O::start(view(ctx), args);
            driven::<D, O>(ctx, &view, Carry::carry, call.api, step)
        },
        (loans, process),
        call,
        Ok(()),
        |(), _| false,
    )
}
