//! Windows Personality: Windows の呼び出しと ABI を、kome・サービス・ホストの操作へ対応づける。
//!
//! ここが持つのは、ゲストに見せる番号 (ハンドル、スレッド ID)、スレッドごとの領域の ABI、
//! 呼び出し規約、エラーコード、例外の扱いである。資源の寿命と待機は kome が、ファイルの
//! 内容はサービスとホストが持つ。

pub mod api;
pub mod args;
#[macro_use]
pub mod cases;
mod dlls;
pub mod callback;
mod calls;
mod crt;
pub(crate) mod ctx;
pub mod ddraw;
pub mod d3dcompiler;
pub mod d2d1;
pub mod d3dx9;
use sake_shader::dxbc;
pub mod dinput;
pub mod dinput8;
mod opengl32;
pub mod quartz;
pub mod dsound;
pub mod d3d11;
pub mod dxgi;
pub(crate) mod hid;
pub(crate) mod winhttp;
mod companions;
pub(crate) mod psapi;
pub mod dwrite;
pub mod encoding;
mod env;
pub mod error;
use self::gates::GateTarget;
pub use self::launch::Executable;
pub use self::env::Env;
use self::env::abi;
use self::fault::{access_violation, violation};
pub mod gdi32;
pub use sake_raster::geom;
use sake_raster::division;
mod exports;
mod fault;
mod flat;
pub(in crate::win) mod float;
mod gates;
pub use sake_raster::drawing;
pub use sake_raster::pixels;
use sake_raster::fixed3d;
pub mod gdiplus;
pub(crate) mod mpr;
pub(crate) mod comdlg32;
pub(crate) mod msimg32;
pub(crate) mod msvfw32;
mod ws2_32;
mod imm32;
mod d3d;
pub(crate) mod d3d8;
pub(crate) mod d3d9;
pub(crate) mod d3d12;
mod msacm32;
pub(crate) mod usp10;
mod wtsapi32;
pub(crate) mod x3daudio1_7;
pub(crate) mod xaudio2_8;
pub(crate) mod xaudio2_9;
pub(crate) mod avrt;
pub(crate) mod xinput1_3;
pub(crate) mod xinput1_4;
pub(crate) mod xinput9_1_0;
pub(crate) mod uxtheme;
mod shlwapi;
pub(crate) mod sfc;
pub mod shell32;
pub mod version;
pub mod combase;
pub mod shcore;
pub mod crypt32;
pub mod dnsapi;
pub mod imagehlp;
pub mod msdmo;
pub mod rpcrt4;
mod comctl32;
pub mod oleaut32;
pub mod ole32;
pub mod advapi32;
pub(crate) mod appcore;
pub mod kernel32;
pub mod handles;
mod modules;
mod launch;
pub mod leaf;
pub mod series;
mod peb;
mod pending;
pub use self::pending::{Answered, Direction, LoaderResume, Pending, Whole};
mod procs;
use sake_vector::real;
mod records;
mod report;
mod security;
use sake_raster::single;
mod stack;
mod teb;
mod threads;
mod tls;
pub use self::tls::{MAX_TLS_CALLBACKS, TlsReason};
pub mod user32;
mod userland;
pub mod windowscodecs;
pub mod winmm;
pub(crate) mod win16;
mod win64;
mod word;

use std::collections::{BTreeMap, BTreeSet};

use kome::{
    AddrWidth, ExitCode, IoId, IoOutcome, ObjectId, PageSize, ProcessId,
    ProcessPhase, Resource, SignalMode, SignalSpec, Start, ThreadId, WaitOutcome,
};
use sake_cpu::exec::MemFault;
use sake_cpu::{Cpu, Reg};

use crate::end::{Broken, Detail, End, Exception, Touch, Unsupported, or_limit};
use crate::guest::{GRANULE, PAGE, Va, align_up};
use crate::host::{Stream, Transfer};
use crate::pe::{Import, Symbol};
use crate::svc::files::Files;
use self::error::WinError;
use self::handles::Handles;
use self::teb::*;

/// 利用者の領域の最初のアドレス (それより下は、無効なポインタを捕まえるために空けておく)。
pub const USER_FIRST: u32 = 0x0001_0000;
/// 利用者が確保できる領域の最後のアドレス。
pub const USER_LAST: u32 = 0x7FEF_FFFF;
/// 実行器から互換層へ出る境界の最初のアドレス。
pub const GATE_FIRST: u32 = 0x7FF0_0000;
/// 境界の最後のアドレス。
pub const GATE_LAST: u32 = 0x7FF0_FFFF;
/// 境界の一つの入口の幅。
const GATE_SLOT: u32 = 16;
/// プロセスとスレッドの環境の領域を置く範囲。
const SYSTEM_FIRST: u32 = 0x7FFA_0000;
const SYSTEM_LAST: u32 = 0x7FFD_FFFF;
/// カーネルと共有する領域。
const SHARED_FIRST: u32 = 0x7FFE_0000;
const SHARED_LAST: u32 = 0x7FFE_0FFF;
/// 例外ハンドラの列の終わり。
const NO_HANDLER: u32 = 0xFFFF_FFFF;
/// ゲストに見せるプロセス ID。
const PROCESS_ID: u32 = 0x1000;
/// 最初のプロセスを起こしたプロセスのプロセス ID ([`PROCESS_ID`] より前に作られた)。
const PARENT_ID: u32 = 0x800;
/// 次のプロセスのプロセス ID までの間隔 (スレッド ID はプロセス ID から 4 ずつ増えるので、その数だけスレッドを作れる)。
const PROCESS_ID_STRIDE: u32 = 0x0001_0000;

/// ホストへ出す要求の中身。kome の I/O 要求の ID に対応づけて、実行統括が持つ。
#[derive(Clone, Debug, PartialEq, Eq)]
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
#[derive(Clone, Copy, Debug)]
struct Frame {
    /// 戻り先。
    ret: u32,
    /// 引数を捨てた後の ESP。
    esp: u32,
}

/// 生きているスレッドの状態。
#[derive(Debug)]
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
    /// 呼び出し中のゲストの手続き (内側が最後)。
    callbacks: Vec<callback::Saved>,
}

/// 関数の処理の結果。
#[derive(Debug)]
pub enum Reply {
    /// 値を返して呼び出し元へ戻る。
    Return(u32),
    /// x86 の EDX:EAX で 64 ビットの整数を返す。
    Return64(u64),
    /// 単精度の値 (ビットの並び) を x87 の ST(0) で返す。
    ReturnSingle(u32),
    /// スレッドは待機に入った。結果は後で決まる。
    Block(Pending),
    /// スレッドまたはプロセスが終了した。
    Ended,
    /// ゲストの中で例外を起こす。
    Raise(Exception),
    /// ゲストの関数を呼び、戻ったら続きを処理する。
    Call(callback::Callback),
    /// 例外を配るか巻き戻す (RaiseException・RtlUnwind)。
    Seh(kernel32::seh::Request),
    /// この記録のファイバーへ切り替える (SwitchToFiber)。
    Fiber(u32),
}

/// 一つの Windows プロセス。
#[derive(Debug)]
pub struct Windows {
    /// プロセスの核 (スレッド・ハンドル・記録・モジュール・イメージ)。
    core: Core,
    /// プロセスごとに持つ DLL の状態。
    own: dlls::Own,
    /// 全てのプロセスで一つの DLL の状態。
    shared: dlls::Shared,
    /// 16 ビットのプログラムの状態。
    win16: win16::Win16,
    /// x64 のプログラムの状態。
    win64: win64::Win64,
    /// 複数のプロセス: 最初のプロセス、休んでいるプロセスの状態、回収した子の終了コード ([`procs`])。
    procs: procs::Procs,
}

/// プロセスの核: どの DLL にも属さない、スレッド・ハンドル・記録・モジュール・イメージの状態。
#[derive(Debug)]
pub struct Core {
    pub(in crate::win) process: ProcessId,
    /// ゲストに見せるプロセス ID (GetCurrentProcessId)。最初のスレッドの ID はこの 4 後。
    pub(in crate::win) pid: u32,
    /// 起こしたプロセスのプロセス ID。
    pub(in crate::win) parent_pid: u32,
    pub(in crate::win) gates: Vec<GateTarget>,
    pub(in crate::win) handles: Handles,
    pub(in crate::win) files: Files,
    /// FILE_FLAG_OVERLAPPED で開いたファイル。
    pub(in crate::win) asyncs: BTreeMap<crate::svc::files::FileKey, kernel32::overlapped::AsyncFile>,
    /// ディレクトリの変化の通知。
    pub(in crate::win) watches: crate::svc::watches::Watches,
    /// 動いている周期の待機可能タイマ (全てのプロセスの)。
    pub(in crate::win) cycles: kernel32::cycles::Cycles,
    /// イメージの書き込める節のうち、置くときに再配置か import の束ねで書き換えたページの先頭。
    pub(in crate::win) patched_pages: BTreeSet<u32>,
    pub(in crate::win) threads: BTreeMap<ThreadId, ThreadState>,
    /// スレッドの記録 (スレッド ID から)、次に渡す ID、作りかけで取りやめたスレッド。
    pub(in crate::win) records: records::Records<ThreadId, ObjectId>,
    /// 進行中の同期の読み書き: 要求から、待っているスレッドへ。
    pub(in crate::win) transfers: BTreeMap<IoId, ThreadId>,
    pub(in crate::win) peb: Va,
    /// 実行ファイルのヘッダのスタックの大きさ。
    pub(in crate::win) stack: crate::pe::StackSizes,
    pub(in crate::win) exit: Option<u32>,
    pub(in crate::win) exception: Option<Exception>,
    /// 実行ファイルを置いた基底 (GetModuleHandleA(NULL))。
    pub(in crate::win) image_base: u32,
    /// 実行ファイルのイメージの大きさ (バイト) と export (プロファイラーが名前を付けるのに使う)。
    pub(in crate::win) image_size: u32,
    /// 実行ファイルの求める Windows の版 (枠の太さなどを決める。[`user32::frame::FrameEra`])。
    pub(in crate::win) subsystem_version: crate::pe::SubsystemVersion,
    pub(in crate::win) image_exports: crate::pe::Exports,
    /// 実行ファイルに資源のディレクトリがある。
    pub(in crate::win) image_resources: user32::resource::ModuleResources,
    /// 実行ファイルの、例外のハンドラとして呼んでよい関数 (SafeSEH)。
    pub(in crate::win) image_handlers: crate::pe::Handlers,
    /// 既定の ANSI コードページ。
    pub(in crate::win) code_page: crate::run::CodePage,
    /// 実行ファイルの TLS のディレクトリ (置いた基底での仮想アドレス)。
    pub(in crate::win) tls: Option<crate::pe::Tls>,
    /// 実行ファイルと同じ所の DLL の中身。
    pub(in crate::win) libraries: modules::Libraries,
    /// 読み込んだ DLL (初期化の順)。
    pub(in crate::win) modules: Vec<modules::Module>,
    /// 時計の分解能の要求 (待ちが解ける割り込みの間隔を決める)。
    pub(in crate::win) periods: winmm::timer::Periods,
    /// スレッド環境に時計の値を最後に置いたスレッドと、その時刻 ([`Windows::show_clock`])。
    pub(in crate::win) clock_shown: Option<(ThreadId, kome::Instant)>,
    /// 整合性の低いプロセスから受け取ってよいメッセージの表 (ChangeWindowMessageFilter)。
    pub(in crate::win) message_filter: user32::filter::MessageFilter,
    /// 起こされ方で決まる権利 (管理者に上げたか)。
    pub(in crate::win) start: Rights,
    /// このプロセスが字の並びを測ったか。
    pub(in crate::win) texts: gdi32::text::extent::Measured,
    /// した、DLL を読み込む動作。
    pub(in crate::win) deeds: companions::Deeds,
    /// 実行に入れた葉の DLL の一覧。
    pub(in crate::win) leaves: leaf::Shelf,
}

/// プロセスが起こされ方で持つ権利。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::win) struct Rights {
    /// 管理者に上げて起こしたプロセスか (ShellExecuteExA の動詞 runas、UAC の確認は「はい」とする)。
    pub(in crate::win) elevated: bool,
}

/// プロセス ID `pid` のプロセスの最初のスレッド (実行ファイルの入口から始まる) の ID。
const fn main_thread_id(pid: u32) -> u32 {
    pid.wrapping_add(4)
}

/// 内部の不変条件の違反 `what` での終わり。
const fn state(what: &'static str) -> End {
    End::Broken(Broken::State(what))
}


impl Windows {
    /// プロセスを作り、イメージを配置し、最初のスレッドを実行待ちにする。
    ///
    /// # 契約
    /// - 拒む: 入口の無いイメージ、読めない DLL、扱わない import、資源が尽きるか kome の失敗なら `End` @test(sake::guests image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    /// - 後: 32 ビットのプロセスを作り、利用者の使えない範囲を予約で塞ぎ、イメージと DLL を置いて import を結び、プロセスの環境を整えて、最初のスレッドを (TLS と DllMain の知らせを先に) 実行待ちにした Windows @test(the_command_runs_headless_like_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — プロセスを作った後で止まる (後片付けは実行統括がプロセスごと行う) @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 順序: 範囲を塞いでからイメージを置き、DLL と import を結んでから最初のスレッドを作る @test(sake::guests image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    pub fn start(env: &mut Env<'_>, image: Executable, program: crate::run::Program<'_>, (options, leaves): (crate::run::Options, leaf::Shelf)) -> Result<Windows, End> {
        let libraries = modules::libraries(program.libraries);
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let (process, _) = env.kernel.create_process(AddrWidth::Bits32, page)?;
        kernel32::vm::block_unusable(env, process)?;

        let mut win = Windows {
            core: Core::fresh(process, [PROCESS_ID, PARENT_ID], image.stack().ok_or(End::Limit(kome::Resource::BackingBytes))?, options.code_page, (libraries, leaves), Rights::default()),
            own: dlls::Own { winmm: winmm::Winmm::new(options.speakers), ..dlls::Own::default() },
            shared: dlls::Shared { user32: user32::User::new(options.screen), ..dlls::Shared::default() },
            win16: win16::Win16::default(),
            win64: win64::Win64::default(),
            procs: procs::Procs::new(process, PROCESS_ID.wrapping_add(PROCESS_ID_STRIDE), options.speakers),
        };
        win.shared.gdi32.system = gdi32::text::system::load(program.fonts)?;
        win.shared.gdi32.rasters = gdi32::text::raster::Rasters::load(program.fonts, options.code_page)?;
        win.shared.gdi32.font_list = program.font_list;
        kernel32::folders::system_directories(env)?;
        let command: Vec<u16> = program.command_line().encode_utf16().collect();
        let input = win.standard_input(program.stdin);
        win.load(env, image, format!("C:\\{}", program.name.get()), &command, input)?;
        Ok(win)
    }

    /// このプロセス。
    ///
    /// # 契約
    /// - 後: このプロセス @test(sake::guests process::the_default_host_matches_windows)
    #[must_use]
    pub const fn process(&self) -> ProcessId {
        self.core.process
    }

    /// プロセスの終了コード。終了していなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 終了していなければ `None`
    /// - 後: プロセスの終了コード @test(sake::guests process::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    pub fn exit_code(&self) -> Option<u32> {
        self.root_core().and_then(|core| core.exit)
    }

    /// プロセスを終わらせた、処理されなかった例外。
    ///
    /// # 契約
    /// - 拒む: 例外で終わっていなければ `None`
    /// - 後: プロセスを終わらせた、処理されなかった例外 @test(sake::guests sehunhandled::the_default_host_matches_windows)
    #[must_use]
    pub fn exception(&self) -> Option<Exception> {
        self.root_core().and_then(|core| core.exception)
    }

    /// 開いているハンドルの数。
    ///
    /// # 契約
    /// - 後: 開いているハンドルの数 @test(a_host_failure_and_a_hang_return_every_host_file)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub fn open_handles(&self) -> usize {
        self.core.handles.len()
    }

    /// `io` の終端を待っているスレッドがあるか。
    ///
    /// # 契約
    /// - 後: `io` の終端を待っているスレッドがあるか @test(cancelling_anywhere_returns_every_host_file)
    #[must_use]
    pub fn waiting_on(&self, io: IoId) -> bool {
        self.core.transfers.contains_key(&io)
    }

    /// スレッドの CPU の状態。
    ///
    /// # 契約
    /// - 拒む: 無いスレッドなら `None`
    /// - 後: スレッドの CPU の状態 @test(sake::guests frame::the_default_host_matches_windows)
    #[must_use]
    pub fn cpu(&self, thread: ThreadId) -> Option<Cpu> {
        self.core.threads.get(&thread).map(|state| state.cpu)
    }

    /// 実行した後の CPU の状態を保存する。
    ///
    /// # 契約
    /// - 拒む: 無いスレッドなら内部の不変条件の違反 @test(sake::guests frame::the_default_host_matches_windows)
    /// - 後: スレッドの CPU の状態を `cpu` にする @test(sake::guests frame::the_default_host_matches_windows)
    /// - 変える: self.core
    /// - 失敗: 何も変えない @test(sake::guests frame::the_default_host_matches_windows)
    pub fn set_cpu(&mut self, thread: ThreadId, cpu: Cpu) -> Result<(), End> {
        self.core.threads.get_mut(&thread).ok_or(state("実行したスレッドの状態が無い"))?.cpu = cpu;
        Ok(())
    }
}
