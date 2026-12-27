//! xaudio2_9.dll: XAudio2 のエンジンと声。
//!
//! 声とエンジンの状態の進みは `sake-xaudio2-core` が持つ。ここは、ゲストのメモリの読み書き、COM の区画、鳴らすスレッドの待ちと
//! 知らせの呼び出し、ホストへの音の受け渡しを行う。xaudio2_8.dll の XAudio2Create も、ここの状態で動く。
//! X3DAudio の計算は [`super::x3daudio1_7`] と同じ手順を SSE2 で行う。

pub(crate) mod x3d;

mod args;
mod chain;
pub mod cases;
pub(crate) mod create;
mod effects;
mod engine;
mod legacy;
pub(crate) mod legacy_vtables;
mod making;
pub(crate) mod meter;
mod output;
mod service;
mod source;
mod state;
mod voice;
pub mod vtables;

pub use state::Xaudio2;

use sake::win::leaf::{Continues, Hooks, Waits, enter};

/// 呼んだ手続きの続き。
#[derive(Debug, sake_save::Save)]
pub enum Next {
    /// 止めたエンジンの声の掃き出しの、次の知らせ。
    #[save(1)]
    Flushing {
        /// 声。
        #[save(1)]
        voice: u32,
    },
    /// 効果の列を作る呼び出し。
    #[save(2)]
    Chain {
        /// 作っている列。
        #[save(1)]
        build: Box<chain::Build>,
    },
    /// IXAPOParameters::SetParameters。
    #[save(3)]
    Parameters {
        /// 音を通す途中。
        #[save(1)]
        processing: Box<chain::Processing>,
    },
    /// IXAPOParameters::GetParameters。
    #[save(5)]
    Got,
    /// IXAPO::Process。
    #[save(4)]
    Processed {
        /// 音を通す途中。
        #[save(1)]
        processing: Box<chain::Processing>,
    },
}

sake::win::leaf::leaf!(Xaudio2_9, Xaudio2, continues Next, interfaces &vtables::INTERFACES, hooks HOOKS);

/// 本体の出来事を受ける関数。
const HOOKS: Hooks = Hooks {
    serve: Some(service::serve),
    release_host: Some(output::release_host),
    waits: Some(Waits {
        woken: |loans, process, at, _| service::woken(&mut enter(loans, process, at)?),
        forget: |loans, win, thread| {
            use sake::win::ctx::DllState;
            Xaudio2::lend(loans, win.process()).ok_or(sake::win::state("xaudio2_9 の状態"))?.0.forget_wait(thread);
            Ok(())
        },
    }),
    ..Hooks::NONE
};

impl Continues for Xaudio2 {
    fn returned(ctx: &mut sake::win::ctx::Ctx<'_, '_, Self>, next: Next, result: u32, _contents: &[Vec<u8>]) -> Result<sake::win::Reply, sake::end::End> {
        match next {
            Next::Flushing { voice } => source::flushing(ctx, voice),
            Next::Got => Ok(sake::win::Reply::Return(S_OK)),
            Next::Chain { build } => chain::returned(ctx, *build, result),
            Next::Parameters { processing } => chain::passed_parameters(ctx, *processing),
            Next::Processed { processing } => chain::processed(ctx, *processing),
        }
    }
}

/// S_OK。
const S_OK: u32 = 0;
/// XAUDIO2_E_INVALID_CALL。
const REFUSED: u32 = 0x8896_0001;

/// この DLL の関数の表。src/xaudio2_9/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &create::APIS,
    &x3d::APIS,
    &meter::APIS,
];

/// CoCreateInstance (xaudio2_7.dll のクラス) で、Initialize 前の 2.7 の IXAudio2 を作る。IXAudio2 (2.7) と IUnknown の他の IID は `None`。
pub(crate) fn create_legacy(ctx: &mut sake::win::ctx::Ctx<'_, '_, Xaudio2>, iid: [u8; 16]) -> Result<Option<u32>, sake::end::End> {
    create::legacy(ctx, iid)
}
