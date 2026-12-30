//! bcrypt と ncrypt が、ゲストの鍵の引数を読み、答えを書くもの (処理は [`sake_advapi32_core::cng_guest`])。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::Capacity;
use sake::win::cases::Case;
use sake::win::ctx::{Ctx, DllState};
use sake::win::portable::PaddingAt;
use sake::win::step::{Guest, Halt, ended};
use sake::win::word::Word;
use sake_advapi32_core::cng_guest::Cng;
pub(crate) use sake_advapi32_core::cng_guest::{pointers, room, seed};
use sake_cng_core::{InfoForm, Output, Padding};

/// 扱わない使い方の止まり方: 呼んだ API と、その理由。
#[derive(Clone, Copy)]
pub(crate) struct Refusal {
    /// API の名前。
    pub(crate) api: &'static str,
    /// 理由。
    pub(crate) case: Case,
}

impl Refusal {
    /// 扱わない使い方での終わり。
    pub(crate) fn end(self) -> End {
        unsupported(self.api, self.case)
    }
}

/// 呼んだプロセスのメモリを理由 `refusal` で扱う。
fn with<D: DllState, T>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, run: impl FnOnce(&mut Cng<'_>) -> Result<T, Halt>) -> Result<T, End> {
    let process = ctx.process();
    run(&mut Cng::new(Guest::new(ctx.env(), process), refusal.case)).map_err(|halt| ended(refusal.api, halt))
}

/// [`Cng::bytes_at`]。
pub(crate) fn bytes_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va, len: Capacity) -> Result<Vec<u8>, End> {
    with(ctx, refusal, |cng| cng.bytes_at(at, len))
}

/// [`Cng::word_at`]。
pub(crate) fn word_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va) -> Result<u32, End> {
    with(ctx, refusal, |cng| cng.word_at(at))
}

/// [`Cng::pointer_at`]。
pub(crate) fn pointer_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va, width: Word) -> Result<Va, End> {
    with(ctx, refusal, |cng| cng.pointer_at(at, width))
}

/// [`Cng::write`]。
pub(crate) fn write<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va, bytes: &[u8]) -> Result<(), End> {
    with(ctx, refusal, |cng| cng.write(at, bytes))
}

/// [`Cng::name_at`]。
pub(crate) fn name_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va) -> Result<Option<Vec<u16>>, End> {
    with(ctx, refusal, |cng| cng.name_at(at))
}

/// [`Cng::key_name_at`]。
pub(crate) fn key_name_at<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, at: Va) -> Result<Option<Vec<u16>>, End> {
    with(ctx, refusal, |cng| cng.key_name_at(at))
}

/// [`Cng::signed_input`]。
pub(crate) fn signed_input<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, form: InfoForm, given: (PaddingAt, Va, Capacity)) -> Result<(Padding, Vec<u8>), End> {
    with(ctx, refusal, |cng| cng.signed_input(form, given))
}

/// [`Cng::give`]。
pub(crate) fn give<D: DllState>(ctx: &mut Ctx<'_, '_, D>, refusal: Refusal, output: Output, outs: (Va, Va)) -> Result<Reply, End> {
    with(ctx, refusal, |cng| cng.give(output, outs)).map(|answer| Reply::Return(answer.value))
}
