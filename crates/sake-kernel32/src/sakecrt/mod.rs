//! sake の C のランタイム (guest/crt/) だけが呼ぶ関数 (モジュール `sake`)。
//!
//! C のランタイムは普通の DLL としてゲストの中で動くので、扱わない使い方に出会っても自分では
//! [`End::Unsupported`] で止められない。そのときは `CrtUnsupported(関数, 使い方)` を呼び、ここが
//! [`CASES`] の同じ組の文字で止める (ゲストへ推測した値を返さない)。C の側が渡す組は、どれも
//! [`CASES`] になければならない。

use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, api, unsupported};
use sake::win::ctx::Ctx;
use sake::win::kernel32::Kernel32;
use sake::win::kernel32::seh::raising;
use sake::win::{Reply, state};

use sake::win::kernel32::{park::benches, sync::critical};
use sake_kernel32_core::{critical::calls::{SectionWait, section_wake}, wait::park::{ParkWait, park_enter, park_matching, park_wake}};
use sake_kernel32_core::exception::raising::{RaiseStatus, ReportFailure};
use sake_kernel32_core::thread::leaving::Leaves;
use crate::leaving::Leavings;
use crate::slots::tls_expand;
use crate::wait::wait_refusal;
use cases::CrtCase;

pub mod cases;
#[cfg(kani)]
mod proofs;

sake::win::leaf::leaf!(Sake);

/// この DLL の関数の表。
static TABLES: &[&[Api]] = &[&APIS];

/// C のランタイムと sake の kernelbase.dll (guest/crt/kernelbase.c) だけが呼ぶ関数と、x64 のプログラムの FlsGetValue・FlsSetValue (値が 64 ビット)。user32 に
/// 頼む口は user32 の crate の `host`。
pub static APIS: [Api; 11] = [
    api!(Sake, "CrtUnsupported", portable crt_unsupported),
    api!(Sake, "SectionWait", step(critical) SectionWait),
    api!(Sake, "SectionWake", pure(critical) section_wake),
    api!(Sake, "ParkEnter", pure(benches) park_enter),
    api!(Sake, "ParkMatching", pure(benches) park_matching),
    api!(Sake, "ParkWait", step(benches) ParkWait),
    api!(Sake, "ParkWake", pure(benches) park_wake),
    api!(Sake, "RaiseStatus", step(raising, via Leavings) Leaves<RaiseStatus>),
    api!(Sake, "ReportFailure", step(raising, via Leavings) Leaves<ReportFailure>),
    api!(Sake, "TlsExpand", portable tls_expand),
    api!(Sake, "WaitRefusal", wait_refusal),
];

/// C のランタイムの扱わない使い方の一つ。
struct Case {
    api: &'static str,
    case: CrtCase,
}

/// C のランタイムの扱わない使い方。
static CASES: [Case; 93] = [
    Case {
        api: "IWebBrowser2::Navigate",
        case: CrtCase::PageOtherThanBlank,
    },
    Case {
        api: "IWebBrowser2::Navigate",
        case: CrtCase::NavigateBeforeActiveOrAgain,
    },
    Case {
        api: "InterlockedPushListSList",
        case: CrtCase::SListDepthOverflow,
    },
    Case {
        api: "InterlockedPushListSList",
        case: CrtCase::WideSList,
    },
    Case {
        api: "InterlockedPushListSListEx",
        case: CrtCase::WideSList,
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
        api: "StartThreadpoolIo",
        case: CrtCase::PoolIoUnannounced,
    },
    Case {
        api: "BindIoCompletionCallback",
        case: CrtCase::BoundNullFunction,
    },
    Case {
        api: "BindIoCompletionCallback",
        case: CrtCase::BoundExhausted,
    },
    Case {
        api: "CreateThreadpoolIo",
        case: CrtCase::PoolIoNoMemory,
    },
    Case {
        api: "CreateThreadpoolIo",
        case: CrtCase::PoolIoEmptyFailure,
    },
    Case {
        api: "CreateThreadpoolIo",
        case: CrtCase::PoolIoNoPort,
    },
    Case {
        api: "CancelThreadpoolIo",
        case: CrtCase::PoolIoCancelUnannounced,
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
        api: "_fsopen",
        case: CrtCase::ConsoleStdHandleSwap,
    },
    Case {
        api: "_fsopen",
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
        api: "_wfsopen",
        case: CrtCase::ConsoleStdHandleSwap,
    },
    Case {
        api: "_wfsopen",
        case: CrtCase::OpenModeCoding,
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
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (Va, Va)) -> Result<Reply, End>)]
fn crt_unsupported(ctx: &mut Ctx<'_, '_, Kernel32>, (api, case): (Va, Va)) -> Result<Reply, End> {
    let mut read = |addr: Va| -> Result<Vec<u8>, End> {
        abi::read_c_string(ctx.process(), ctx.env(), addr, LIMIT).or_fault()?
            .ok()
            .flatten()
            .ok_or(state("C のランタイムの扱わない使い方を読めない"))
    };
    let (api, case) = (read(api)?, read(case)?);
    Err(unsupported_pair(&api, &case))
}

/// 読み取ったバイト列に、記録された組があるかを調べる。
fn unsupported_pair(api: &[u8], case: &[u8]) -> End {
    let found = CASES.iter().find(|known| known.api.as_bytes() == api && known.case.text().as_bytes() == case);
    match found {
        Some(known) => unsupported(known.api, known.case),
        None => state("C のランタイムの知らない扱わない使い方"),
    }
}
