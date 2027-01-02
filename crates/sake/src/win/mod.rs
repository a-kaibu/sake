//! Windows Personality: Windows の呼び出しと ABI を、kome・サービス・ホストの操作へ対応づける。
//!
//! ここが持つのは、ゲストに見せる番号 (ハンドル、スレッド ID)、スレッドごとの領域の ABI、
//! 呼び出し規約、エラーコード、例外の扱いである。資源の寿命と待機は kome が、ファイルの
//! 内容はサービスとホストが持つ。

pub use sake_winapi::adapters;
pub mod api;
pub mod args;
pub mod portable;
#[macro_use]
pub mod cases;
mod dlls;
pub mod callback;
pub mod calls;
pub mod ctx;
pub mod companions;
pub use sake_winapi::encoding;
pub mod env;
pub use sake_kernel32_core::error;
pub use sake_kernel32_core::locale::ThreadLocale;
pub use sake_kernel32_core::boundary::{USER_FIRST, USER_LAST};
use sake_kernel32_core::boundary::{SHARED_FIRST, SHARED_LAST};
use sake_save::Save;
use self::gates::GateTarget;
pub use self::launch::Executable;
pub use self::env::Env;
pub use self::env::abi;
pub use self::fault::{access_violation, violation};

pub mod gui;
pub use sake_raster::geom;
pub use sake_raster::division;
pub mod exports;
pub mod fault;
mod flat;
pub mod float;
mod gates;
pub use sake_raster::drawing;
pub use sake_raster::pixels;
pub mod ntdll;
pub mod ole32;
pub mod kernel32;
pub mod handles;
pub mod modules;
mod launch;
pub mod leaf;
pub mod series;
mod peb;
pub mod pending;
pub use self::pending::{Answered, Direction, LoaderResume, Pending, Whole};
mod procs;
pub use sake_vector::real;
pub mod records;
pub use self::records::Lifespan;
pub mod resources;
pub mod report;
pub mod security;
mod teb;
mod threads;
mod tls;
pub use self::tls::{MAX_TLS_CALLBACKS, TlsReason};
mod userland;
pub use self::userland::IN_GUEST;
pub use sake_kernel32_core::ticks;
pub mod win16;
mod win64;
mod reply;
pub mod step;
pub mod word;

use sake_ordered::{BTreeMap, BTreeSet};

use kome::{
    AddrWidth, ExitCode, IoId, IoOutcome, ObjectId, PageSize, ProcessId,
    ProcessPhase, Resource, SignalMode, SignalSpec, Start, ThreadId, WaitOutcome,
};
use sake_cpu::exec::MemFault;
use sake_cpu::{Cpu, Reg};

use crate::end::{Broken, Detail, End, Exception, Touch, Unsupported, or_limit};
use crate::guest::{PAGE, Va};
use crate::host::{Stream, Transfer, Written};
use crate::pe::{Import, Symbol};
use crate::svc::files::Files;
pub use self::error::WinError;
pub use self::reply::Reply;
use self::handles::Handles;
use self::teb::*;

use sake_kernel32_core::boundary::GATE_SLOT;
pub use sake_kernel32_core::boundary::{GATE_FIRST, GATE_LAST};
mod process;
/// 例外ハンドラの列の終わり。
const NO_HANDLER: u32 = 0xFFFF_FFFF;
/// ゲストに見せるプロセス ID。
const PROCESS_ID: u32 = 0x1000;
/// 最初のプロセスを起こしたプロセスのプロセス ID ([`PROCESS_ID`] より前に作られた)。
const PARENT_ID: u32 = 0x800;
/// 次のプロセスのプロセス ID までの間隔 (スレッド ID はプロセス ID から 4 ずつ増えるので、その数だけスレッドを作れる)。
const PROCESS_ID_STRIDE: u32 = 0x0001_0000;

/// ホストへ出す要求の中身。kome の I/O 要求の ID に対応づけて、実行統括が持つ。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Outgoing {
    /// 記憶域への要求。
    Storage(Transfer),
    /// コンソールへの出力。
    Console {
        /// 出力先。
        stream: Stream,
        /// 内容。
        data: Vec<u8>,
    },
}

/// 関数から戻るときに使う、呼び出しの枠。
#[derive(Clone, Copy, Debug, Save)]
struct Frame {
    /// 戻り先。
    ret: u32,
    /// 引数を捨てた後の ESP。
    esp: u32,
}

/// 生きているスレッドの状態。
#[derive(Debug, Save)]
struct ThreadState {
    cpu: Cpu,
    id: u32,
    /// 開始関数 (プロファイラーがスタックの底の関数に名前を付けるのに使う)。
    start: u32,
    teb: Va,
    stack: Va,
    /// TLS の内容と指し先の表を置いた領域 (先頭と長さ)。
    tls: Option<(Va, u32)>,
    /// `TlsSetValue` が番号 64 からの値のために取った欄 (一ページ)。
    expansion: Option<Va>,
    /// 知らせの入口から始まるスレッドの、知らせた後に移る開始関数と、知らせる理由。
    attach: Option<(u32, TlsReason)>,
    /// 同期の読み書きの終端を知らせる資源。
    io_done: ObjectId,
    pending: Option<(Pending, Frame)>,
    /// [`Pending::Step`] で待つスレッドの、合図と続き。
    parked: Option<step::Parked>,
    /// [`Whole::Step`] で待つスレッドの、続きと読んだ中身。
    reading: Option<step::whole::Reading>,
    /// 呼び出し中のゲストの手続き (内側が最後)。
    callbacks: Vec<callback::Saved>,
    /// SetThreadLocale で変えた地域 (変えていなければ実行の設定の地域)。
    locale: Option<ThreadLocale>,
    /// ImpersonateSelf で始めたなりすまし。
    impersonation: Option<sake_advapi32_core::token::Worn>,
}

/// 一つの Windows プロセス。
#[derive(Debug, Save)]
pub struct Windows {
    /// プロセスの核 (スレッド・ハンドル・記録・モジュール・イメージ)。
    pub core: Core,
    /// プロセスごとに持つ DLL の状態。
    own: dlls::Own,
    /// 16 ビットのプログラムの状態。
    win16: win16::Win16,
    /// x64 のプログラムの状態。
    win64: win64::Win64,
    /// 複数のプロセス: 最初のプロセス、休んでいるプロセスの状態、回収した子の終了コード ([`procs`])。
    procs: procs::Procs,
}

/// プロセスの核: どの DLL にも属さない、スレッド・ハンドル・記録・モジュール・イメージの状態。
#[derive(Debug, Save)]
pub struct Core {
    /// kome のプロセス。
    pub process: ProcessId,
    /// ゲストに見せるプロセス ID (GetCurrentProcessId)。最初のスレッドの ID はこの 4 後。
    pub pid: u32,
    /// 起こしたプロセスのプロセス ID。
    pub(in crate::win) parent_pid: u32,
    pub(in crate::win) gates: Vec<GateTarget>,
    /// ハンドルの表。
    pub handles: Handles,
    /// 開いたファイルと、その読み書き。
    pub files: Files,
    /// FILE_FLAG_OVERLAPPED で開いたファイル。
    pub(in crate::win) asyncs: BTreeMap<crate::svc::files::FileKey, kernel32::overlapped::AsyncFile>,
    /// ディレクトリの変化の通知。
    pub(in crate::win) watches: crate::svc::watches::Watches,
    /// 動いている周期の待機可能タイマ (全てのプロセスの)。
    pub(in crate::win) cycles: kernel32::cycles::Cycles,
    /// イメージの書き込める節のうち、置くときに再配置か import の束ねで書き換えたページの先頭。
    pub(in crate::win) patched_pages: BTreeSet<u32>,
    threads: BTreeMap<ThreadId, ThreadState>,
    /// スレッドの記録 (スレッド ID から)、次に渡す ID、作りかけで取りやめたスレッド。
    pub(in crate::win) records: records::Records<ThreadId, ObjectId>,
    /// 進行中の同期の読み書き: 要求から、待っているスレッドへ。
    pub(in crate::win) transfers: BTreeMap<IoId, ThreadId>,
    pub(in crate::win) peb: Va,
    /// 実行ファイルのヘッダのスタックの大きさ。
    pub stack: crate::pe::StackSizes,
    pub(in crate::win) exit: Option<u32>,
    pub(in crate::win) exception: Option<Exception>,
    /// 実行ファイルを置いた基底 (GetModuleHandleA(NULL))。
    pub image_base: u32,
    /// 実行ファイルのイメージの大きさ (バイト) と export (プロファイラーが名前を付けるのに使う)。
    pub(in crate::win) image_size: u32,
    /// 実行ファイルの求める Windows の版 (枠の太さなどを決める。[`user32::frame::FrameEra`])。
    pub subsystem_version: crate::pe::SubsystemVersion,
    pub(in crate::win) image_exports: crate::pe::Exports,
    /// 実行ファイルに資源のディレクトリがある。
    pub(in crate::win) image_resources: crate::win::resources::ModuleResources,
    /// データとして読み込んだモジュール (置いた基底ごと)。
    pub datafiles: BTreeMap<u32, crate::win::resources::Datafile>,
    /// 実行ファイルの、例外のハンドラとして呼んでよい関数 (SafeSEH)。
    pub(in crate::win) image_handlers: crate::pe::Handlers,
    /// 既定の ANSI コードページ。
    pub code_page: crate::run::CodePage,
    /// ゲストから見える音の出力装置。
    pub speakers: crate::run::Speakers,
    /// ゲストから見える OpenGL の版。
    pub opengl: crate::run::OpenGl,
    /// 実行ファイルの TLS のディレクトリ (置いた基底での仮想アドレス)。
    pub(in crate::win) tls: Option<crate::pe::Tls>,
    /// 実行ファイルと同じ所の DLL の中身。
    pub(in crate::win) libraries: modules::Libraries,
    /// 読み込んだ DLL (初期化の順)。
    pub(in crate::win) modules: sake_winload::modules::Modules<modules::Image>,
    /// 時計の分解能の要求 (待ちが解ける割り込みの間隔を決める)。
    pub periods: ticks::Periods,
    /// スレッド環境に時計の値を最後に置いたスレッドと、その時刻 ([`Windows::show_clock`])。
    pub(in crate::win) clock_shown: Option<(ThreadId, kome::Instant)>,
    /// 起こされ方で決まる権利 (管理者に上げたか)。
    pub start: Rights,
    /// した、DLL を読み込む動作。
    pub deeds: companions::Deeds,
    /// 実行に入れた葉の DLL の一覧。
    pub leaves: leaf::Shelf,
    /// 開いているメタファイルの DC のハンドル (gdi32 が CreateMetaFile で足し、閉じると除く)。描く先の DC を受け取る関数は、
    /// これを渡されると断る ([`args::FromArg::drawing_dc`])。
    pub recording_dcs: BTreeSet<u32>,
    /// VerLanguageName を一度でも呼んだ。初めの呼び出しは名前の表を読み込み、最後のエラーを 0 にする。
    pub(in crate::win) language_names_loaded: bool,
}

/// プロセスが起こされ方で持つ権利。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Rights {
    /// 管理者に上げて起こしたプロセスか (ShellExecuteExA の動詞 runas、UAC の確認は「はい」とする)。
    pub elevated: bool,
}

/// プロセス ID `pid` のプロセスの最初のスレッド (実行ファイルの入口から始まる) の ID。
const fn main_thread_id(pid: u32) -> u32 {
    pid.wrapping_add(4)
}

/// 内部の不変条件の違反 `what` での終わり。
#[must_use]
pub const fn state(what: &'static str) -> End {
    End::Broken(Broken::State(what))
}

#[cfg(test)]
mod saved;
