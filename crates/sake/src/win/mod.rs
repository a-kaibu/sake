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
pub mod calls;
mod crt;
pub mod ctx;
pub mod companions;
pub mod encoding;
pub mod env;
pub mod error;
use sake_save::Save;
use self::gates::GateTarget;
pub use self::launch::Executable;
pub use self::env::Env;
pub use self::env::abi;
pub use self::fault::access_violation;
pub(in crate::win) use self::fault::violation;
pub mod gdi32;
pub use sake_raster::geom;
pub use sake_raster::division;
mod exports;
mod fault;
mod flat;
pub mod float;
mod gates;
pub use sake_raster::drawing;
pub use sake_raster::pixels;
pub mod ole32;
pub mod kernel32;
pub mod handles;
mod modules;
mod launch;
pub mod leaf;
pub mod series;
mod peb;
pub mod dllversion;
mod pending;
pub use self::pending::{Answered, Direction, LoaderResume, Pending, Whole};
mod procs;
pub use sake_vector::real;
mod records;
pub mod resources;
mod report;
mod security;
mod stack;
mod teb;
mod threads;
mod tls;
pub use self::tls::{MAX_TLS_CALLBACKS, TlsReason};
pub mod user32;
mod userland;
pub use self::userland::IN_GUEST;
pub mod ticks;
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
pub use self::error::WinError;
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
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Outgoing {
    /// 記憶域への要求。
    #[save(1)]
    Storage(#[save(1)] Transfer),
    /// コンソールへの出力。
    #[save(2)]
    Console {
        /// 出力先。
        #[save(1)]
        stream: Stream,
        /// 内容。
        #[save(2)]
        data: Vec<u8>,
    },
}

/// 関数から戻るときに使う、呼び出しの枠。
#[derive(Clone, Copy, Debug, Save)]
struct Frame {
    /// 戻り先。
    #[save(1)]
    ret: u32,
    /// 引数を捨てた後の ESP。
    #[save(2)]
    esp: u32,
}

/// 生きているスレッドの状態。
#[derive(Debug, Save)]
struct ThreadState {
    #[save(1)]
    cpu: Cpu,
    #[save(2)]
    id: u32,
    /// 開始関数 (プロファイラーがスタックの底の関数に名前を付けるのに使う)。
    #[save(3)]
    start: u32,
    #[save(4)]
    teb: Va,
    #[save(5)]
    stack: Va,
    /// TLS の内容と指し先の表を置いた領域 (先頭と長さ)。
    #[save(6)]
    tls: Option<(Va, u32)>,
    /// `TlsSetValue` が番号 64 からの値のために取った欄 (一ページ)。
    #[save(7)]
    expansion: Option<Va>,
    /// 知らせの入口から始まるスレッドの、知らせた後に移る開始関数と、知らせる理由。
    #[save(8)]
    attach: Option<(u32, TlsReason)>,
    /// 同期の読み書きの終端を知らせる資源。
    #[save(9)]
    io_done: ObjectId,
    #[save(10)]
    pending: Option<(Pending, Frame)>,
    /// 呼び出し中のゲストの手続き (内側が最後)。
    #[save(11)]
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
#[derive(Debug, Save)]
pub struct Windows {
    /// プロセスの核 (スレッド・ハンドル・記録・モジュール・イメージ)。
    #[save(1)]
    pub core: Core,
    /// プロセスごとに持つ DLL の状態。
    #[save(2)]
    own: dlls::Own,
    /// 全てのプロセスで一つの DLL の状態。
    #[save(3)]
    pub shared: dlls::Shared,
    /// 16 ビットのプログラムの状態。
    #[save(4)]
    win16: win16::Win16,
    /// x64 のプログラムの状態。
    #[save(5)]
    win64: win64::Win64,
    /// 複数のプロセス: 最初のプロセス、休んでいるプロセスの状態、回収した子の終了コード ([`procs`])。
    #[save(6)]
    procs: procs::Procs,
}

/// プロセスの核: どの DLL にも属さない、スレッド・ハンドル・記録・モジュール・イメージの状態。
#[derive(Debug, Save)]
pub struct Core {
    /// kome のプロセス。
    #[save(1)]
    pub process: ProcessId,
    /// ゲストに見せるプロセス ID (GetCurrentProcessId)。最初のスレッドの ID はこの 4 後。
    #[save(2)]
    pub pid: u32,
    /// 起こしたプロセスのプロセス ID。
    #[save(3)]
    pub(in crate::win) parent_pid: u32,
    #[save(4)]
    pub(in crate::win) gates: Vec<GateTarget>,
    /// ハンドルの表。
    #[save(5)]
    pub handles: Handles,
    /// 開いたファイルと、その読み書き。
    #[save(6)]
    pub files: Files,
    /// FILE_FLAG_OVERLAPPED で開いたファイル。
    #[save(7)]
    pub(in crate::win) asyncs: BTreeMap<crate::svc::files::FileKey, kernel32::overlapped::AsyncFile>,
    /// ディレクトリの変化の通知。
    #[save(8)]
    pub(in crate::win) watches: crate::svc::watches::Watches,
    /// 動いている周期の待機可能タイマ (全てのプロセスの)。
    #[save(9)]
    pub(in crate::win) cycles: kernel32::cycles::Cycles,
    /// イメージの書き込める節のうち、置くときに再配置か import の束ねで書き換えたページの先頭。
    #[save(10)]
    pub(in crate::win) patched_pages: BTreeSet<u32>,
    #[save(11)]
    pub(in crate::win) threads: BTreeMap<ThreadId, ThreadState>,
    /// スレッドの記録 (スレッド ID から)、次に渡す ID、作りかけで取りやめたスレッド。
    #[save(12)]
    pub(in crate::win) records: records::Records<ThreadId, ObjectId>,
    /// 進行中の同期の読み書き: 要求から、待っているスレッドへ。
    #[save(13)]
    pub(in crate::win) transfers: BTreeMap<IoId, ThreadId>,
    #[save(14)]
    pub(in crate::win) peb: Va,
    /// 実行ファイルのヘッダのスタックの大きさ。
    #[save(15)]
    pub(in crate::win) stack: crate::pe::StackSizes,
    #[save(16)]
    pub(in crate::win) exit: Option<u32>,
    #[save(17)]
    pub(in crate::win) exception: Option<Exception>,
    /// 実行ファイルを置いた基底 (GetModuleHandleA(NULL))。
    #[save(18)]
    pub image_base: u32,
    /// 実行ファイルのイメージの大きさ (バイト) と export (プロファイラーが名前を付けるのに使う)。
    #[save(19)]
    pub(in crate::win) image_size: u32,
    /// 実行ファイルの求める Windows の版 (枠の太さなどを決める。[`user32::frame::FrameEra`])。
    #[save(20)]
    pub(in crate::win) subsystem_version: crate::pe::SubsystemVersion,
    #[save(21)]
    pub(in crate::win) image_exports: crate::pe::Exports,
    /// 実行ファイルに資源のディレクトリがある。
    #[save(22)]
    pub(in crate::win) image_resources: crate::win::resources::ModuleResources,
    /// 実行ファイルの、例外のハンドラとして呼んでよい関数 (SafeSEH)。
    #[save(23)]
    pub(in crate::win) image_handlers: crate::pe::Handlers,
    /// 既定の ANSI コードページ。
    #[save(24)]
    pub code_page: crate::run::CodePage,
    /// ゲストから見える音の出力装置。
    #[save(25)]
    pub speakers: crate::run::Speakers,
    /// 実行ファイルの TLS のディレクトリ (置いた基底での仮想アドレス)。
    #[save(26)]
    pub(in crate::win) tls: Option<crate::pe::Tls>,
    /// 実行ファイルと同じ所の DLL の中身。
    #[save(27)]
    pub(in crate::win) libraries: modules::Libraries,
    /// 読み込んだ DLL (初期化の順)。
    #[save(28)]
    pub(in crate::win) modules: Vec<modules::Module>,
    /// 時計の分解能の要求 (待ちが解ける割り込みの間隔を決める)。
    #[save(29)]
    pub(in crate::win) periods: ticks::Periods,
    /// スレッド環境に時計の値を最後に置いたスレッドと、その時刻 ([`Windows::show_clock`])。
    #[save(30)]
    pub(in crate::win) clock_shown: Option<(ThreadId, kome::Instant)>,
    /// 起こされ方で決まる権利 (管理者に上げたか)。
    #[save(31)]
    pub start: Rights,
    /// した、DLL を読み込む動作。
    #[save(32)]
    pub deeds: companions::Deeds,
    /// 実行に入れた葉の DLL の一覧。
    #[save(33)]
    pub(in crate::win) leaves: leaf::Shelf,
}

/// プロセスが起こされ方で持つ権利。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub struct Rights {
    /// 管理者に上げて起こしたプロセスか (ShellExecuteExA の動詞 runas、UAC の確認は「はい」とする)。
    #[save(1)]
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


/// 実行に添えた機械のフォント `fonts` の、面を持つファイル。
///
/// # 契約
/// - 拒む: 読めないファイルがあれば `Unsupported::MachineFont` (ファイルの名前)
/// - 後: 点の文字のファイルを除く、与えた順のファイル @test(sake::saves a_missing_file_or_font_refuses_the_save)
pub(crate) fn machine_fonts(fonts: &[crate::run::MachineFont<'_>]) -> Result<Vec<sake_font::sysface::FontFile>, End> {
    gdi32::text::system::load(fonts)
}

impl Windows {
    /// 使っている機械のフォント。
    pub(crate) fn machine_fonts(&self) -> &[sake_font::sysface::FontFile] {
        &self.shared.gdi32.system
    }

    /// 全てのプロセスの、ホストで開いているファイル。
    pub(crate) fn held_files(&self) -> impl Iterator<Item = crate::svc::files::Held> {
        self.cores().flat_map(|core| core.files.all_held())
    }

    /// 描いた全てのウィンドウの面を、もう一度ホストへ見せる (保存を開いたホストは、前に見せた画面を受け取っていない)。
    ///
    /// # 契約
    /// - 後: 描いたことのあるウィンドウの面を、番号の順に全てホストへの出力に足した @test(sake::saves the_screen_and_the_sounds_come_back)
    /// - 変える: self, env
    pub(crate) fn show_again(&mut self, env: &mut Env<'_>) {
        self.shared.gdi32.windows.present_all(env);
    }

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
            core: Core::fresh(process, [PROCESS_ID, PARENT_ID], image.stack().ok_or(End::Limit(kome::Resource::BackingBytes))?, (options.code_page, options.speakers), (libraries, leaves), Rights::default()),
            own: dlls::Own::default(),
            shared: dlls::Shared { user32: user32::User::new(options.screen), ..dlls::Shared::default() },
            win16: win16::Win16::default(),
            win64: win64::Win64::default(),
            procs: procs::Procs::new(process, PROCESS_ID.wrapping_add(PROCESS_ID_STRIDE)),
        };
        win.shared.gdi32.system = gdi32::text::system::load(program.fonts)?;
        win.shared.gdi32.rasters = gdi32::text::raster::Rasters::load(program.fonts, options.code_page)?;
        win.shared.gdi32.font_list = program.font_list;
        win.shared.gdi32.windows = gdi32::windowed::WindowSurfaces::new(options.screen);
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

#[cfg(test)]
mod saved;
