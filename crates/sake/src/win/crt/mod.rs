//! sake の C のランタイム (guest/crt/) だけが呼ぶ関数 (モジュール `sake`)。
//!
//! C のランタイムは普通の DLL としてゲストの中で動くので、扱わない使い方に出会っても自分では
//! [`End::Unsupported`] で止められない。そのときは `CrtUnsupported(関数, 使い方)` を呼び、ここが
//! [`CASES`] の同じ組の文字で止める (ゲストへ推測した値を返さない)。C の側が渡す組は、どれも
//! [`CASES`] にあることを lint crt-ledger が確かめる。

use crate::win::cases::CrtCase;
use crate::win::abi::{self, Guest};
use super::api::{Api, api, unsupported};
use crate::win::ctx::Ctx;

use super::{Reply, state};
use crate::end::End;
use crate::guest::Va;

pub mod cases;
mod userland;
#[cfg(kani)]
mod proofs;

/// C のランタイムだけが呼ぶ関数。
pub static APIS: [Api; 1] = [
    api!(Sake, "CrtUnsupported", crt_unsupported),
];

/// C のランタイムの扱わない使い方の一つ。
struct Case {
    api: &'static str,
    case: CrtCase,
}

/// C のランタイムの扱わない使い方。
static CASES: [Case; 79] = [
    Case {
        api: "IWebBrowser2::Navigate",
        case: CrtCase::PageOtherThanBlank,
    },
    Case {
        api: "IWebBrowser2::Navigate",
        case: CrtCase::NavigateBeforeActiveOrAgain,
    },
    Case {
        api: "LeaveCriticalSection",
        case: CrtCase::LeaveByNonOwner,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::DocumentNotOnHglobal,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::SiteRefusesInPlace,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::SiteWithoutWindow,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::SiteReplaced,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::RectOfInactive,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::DeadComponentDocument,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::InterfaceOfSite,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::UncalledMethod,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::AskedInterface,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::UnmeasuredClose,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::UnmeasuredVerb,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::AmbientOwnedValue,
    },
    Case {
        api: "Shell.Explorer",
        case: CrtCase::ViewNotCreated,
    },
    Case {
        api: "__getmainargs",
        case: CrtCase::WildcardExpansion,
    },
    Case {
        api: "__CxxFrameHandler",
        case: CrtCase::ExceptionSpecification,
    },
    Case {
        api: "RegisterWaitForSingleObject",
        case: CrtCase::UnwaitableRegistration,
    },
    Case {
        api: "CreateThreadpoolWork",
        case: CrtCase::PoolActivationContext,
    },
    Case {
        api: "SetThreadpoolWaitEx",
        case: CrtCase::PoolWaitReserved,
    },
    Case {
        api: "SetThreadpoolWait",
        case: CrtCase::PoolWaitExhausted,
    },
    Case {
        api: "SetThreadpoolThreadMaximum",
        case: CrtCase::PoolWithoutThreads,
    },
    Case {
        api: "CloseThreadpoolCleanupGroup",
        case: CrtCase::PoolGroupNotEmpty,
    },
    Case {
        api: "GetOverlappedResult",
        case: CrtCase::UnmeasuredOverlappedStatus,
    },
    Case {
        api: "_amsg_exit",
        case: CrtCase::RuntimeErrorBoxNotConsole,
    },
    Case {
        api: "_amsg_exit",
        case: CrtCase::UnmeasuredRuntimeError,
    },
    Case {
        api: "_fdopen",
        case: CrtCase::OpenModeCoding,
    },
    Case {
        api: "_isctype",
        case: CrtCase::KindOutsideTable,
    },
    Case {
        api: "_lock",
        case: CrtCase::LockOutOfRange,
    },
    Case {
        api: "_memicmp_l",
        case: CrtCase::LocaleObject,
    },
    Case {
        api: "_read",
        case: CrtCase::NonRegularFile,
    },
    Case {
        api: "_setmbcp",
        case: CrtCase::MbCpOemOrLocale,
    },
    Case {
        api: "_unlock",
        case: CrtCase::LockOutOfRange,
    },
    Case {
        api: "fclose",
        case: CrtCase::ConsoleStdHandleSwap,
    },
    Case {
        api: "fopen",
        case: CrtCase::ConsoleStdHandleSwap,
    },
    Case {
        api: "fopen",
        case: CrtCase::OpenModeCoding,
    },
    Case {
        api: "freopen",
        case: CrtCase::ConsoleStdHandleSwap,
    },
    Case {
        api: "freopen",
        case: CrtCase::OpenModeCoding,
    },
    Case {
        api: "localtime",
        case: CrtCase::TimeNearEpochOr2038End,
    },
    Case {
        api: "localtime",
        case: CrtCase::DaylightSavingZone,
    },
    Case {
        api: "localtime",
        case: CrtCase::TzVariable,
    },
    Case {
        api: "longjmp",
        case: CrtCase::LongjmpAcrossSeh,
    },
    Case {
        api: "longjmp",
        case: CrtCase::JmpBufWithUnwind,
    },
    Case {
        api: "setlocale",
        case: CrtCase::NonCLocale,
    },
    Case {
        api: "tan",
        case: CrtCase::ArgAbove2Pow63,
    },
    Case {
        api: "time",
        case: CrtCase::TimeBefore1970,
    },
    Case {
        api: "time",
        case: CrtCase::TimeAfter2038,
    },
    Case {
        api: "IBaseFilter",
        case: CrtCase::FilterPartUse,
    },
    Case {
        api: "IBasicAudio",
        case: CrtCase::UnmeasuredMovieAudio,
    },
    Case {
        api: "IEnumMediaTypes",
        case: CrtCase::UnmeasuredMethodOrUse,
    },
    Case {
        api: "IFilterGraph::AddFilter",
        case: CrtCase::AddWhileRunning,
    },
    Case {
        api: "IFilterGraph::AddFilter",
        case: CrtCase::AddToMusicGraph,
    },
    Case {
        api: "IFilterGraph::QueryInterface",
        case: CrtCase::UnmeasuredGraphInterface,
    },
    Case {
        api: "IFilterGraph::QueryInterface",
        case: CrtCase::NullInterfaceOut,
    },
    Case {
        api: "IGraphBuilder",
        case: CrtCase::UnmeasuredMethod,
    },
    Case {
        api: "IGraphBuilder::Render",
        case: CrtCase::TooLongSingle,
    },
    Case {
        api: "IGraphBuilder::Render",
        case: CrtCase::SourceTooLongOrPartial,
    },
    Case {
        api: "IGraphBuilder::Render",
        case: CrtCase::SourceNotMpeg1System,
    },
    Case {
        api: "IGraphBuilder::Render",
        case: CrtCase::OtherPixelFormat,
    },
    Case {
        api: "IGraphBuilder::Render",
        case: CrtCase::NoAllocatorAgreed,
    },
    Case {
        api: "IGraphBuilder::Render",
        case: CrtCase::SecondRender,
    },
    Case {
        api: "IGraphBuilder::Render",
        case: CrtCase::NoPictureRenderer,
    },
    Case {
        api: "IGraphBuilder::Render",
        case: CrtCase::NoSoundDevice,
    },
    Case {
        api: "IGraphBuilder::RenderFile",
        case: CrtCase::RenderFileWithFilters,
    },
    Case {
        api: "IMediaControl",
        case: CrtCase::ReplayAfterStop,
    },
    Case {
        api: "IMediaControl",
        case: CrtCase::UnmeasuredMethod,
    },
    Case {
        api: "IMediaEventEx",
        case: CrtCase::UnmeasuredMethodOrUse,
    },
    Case {
        api: "IMediaEventSink::Notify",
        case: CrtCase::OtherNotice,
    },
    Case {
        api: "IMediaFilter",
        case: CrtCase::UnmeasuredMethodOrUse,
    },
    Case {
        api: "IMediaSample",
        case: CrtCase::SetSampleProperties,
    },
    Case {
        api: "IMediaSample",
        case: CrtCase::OpenEndedMediaTime,
    },
    Case {
        api: "IMediaSeeking",
        case: CrtCase::OtherRate,
    },
    Case {
        api: "IMediaSeeking",
        case: CrtCase::SeekPastStart,
    },
    Case {
        api: "IMediaSeeking",
        case: CrtCase::UnmeasuredMethod,
    },
    Case {
        api: "IPin",
        case: CrtCase::SplitterPinUse,
    },
    Case {
        api: "IPin",
        case: CrtCase::UnmeasuredPinInterface,
    },
    Case {
        api: "IPin",
        case: CrtCase::DecoderPinUse,
    },
    Case {
        api: "IReferenceClock",
        case: CrtCase::UnmeasuredClockInterface,
    },
];

/// 組の文字の長さの上限。
const LIMIT: usize = 256;

/// C のランタイムが渡した関数と使い方の組を読み、[`CASES`] の同じ組の文字で止める。
///
/// # 契約
/// - 前: `api` と `case` は、ゲストのメモリの中の、終わりのある文字列の番地 @caller
/// - 拒む: 組が [`CASES`] にあれば、その組の `Unsupported`。読めないか知らない組なら `state` の失敗。成功は返さない
/// - 後: 成功しない
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 文字列を読むために `Env::mem` で書き換えられる形で借りる。読むだけで、ゲストの状態は変えない
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Crt>, (u32, u32)) -> Result<Reply, End>)]
fn crt_unsupported(ctx: &mut Ctx<'_, '_, Crt>, (api, case): (u32, u32)) -> Result<Reply, End> {
    let mut read = |addr: u32| -> Result<Vec<u8>, End> {
        abi::read_c_string(ctx.process(), ctx.env(), Va::new(addr), LIMIT).or_fault()?
            .ok()
            .flatten()
            .ok_or(state("C のランタイムの扱わない使い方を読めない"))
    };
    let (api, case) = (read(api)?, read(case)?);
    Err(unsupported_pair(&api, &case))
}

/// 読み取ったバイト列に、記録された組があるかを調べる。
///
/// # 契約
/// - 後: 記録された完全一致の組だけを `Unsupported` にし、無い組は状態の誤り
///
/// 篩型で絞らない: 切れ端はどの長さでも (読み書きするだけ)
#[flux_rs::spec(fn(&[u8], &[u8]) -> End)]
fn unsupported_pair(api: &[u8], case: &[u8]) -> End {
    let found = CASES.iter().find(|known| known.api.as_bytes() == api && known.case.text().as_bytes() == case);
    match found {
        Some(known) => unsupported(known.api, known.case),
        None => state("C のランタイムの知らない扱わない使い方"),
    }
}

/// sake の C のランタイムの口の状態 (プロセスの [`crate::win::Windows`] の一部)。この口は自分の状態を持たず、
/// 触れるのはプロセスの核だけであることを、空の型で表す。
#[derive(Debug, Default)]
pub struct Crt;

impl crate::win::ctx::DllState for Crt {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.crt, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.crt
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Sake`] の [`crate::win::api::Dll::tables`])。win/crt/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 2] = [
    &APIS,
    &userland::APIS,
];

impl crate::win::ctx::SetsLastError for Crt {}
