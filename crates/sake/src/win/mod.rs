//! Windows Personality: Windows の呼び出しと ABI を、kome・サービス・ホストの操作へ対応づける。
//!
//! ここが持つのは、ゲストに見せる番号 (ハンドル、スレッド ID)、スレッドごとの領域の ABI、
//! 呼び出し規約、エラーコード、例外の扱いである。資源の寿命と待機は kome が、ファイルの
//! 内容はサービスとホストが持つ。

pub mod api;
pub mod callback;
pub mod codepage;
mod calls;
mod clock;
pub mod com;
mod console;
mod crt;
mod dynamic;
pub mod ddraw;
mod environ;
mod folders;
mod exception;
mod library;
pub mod error;
pub mod gdi;
pub mod handles;
mod modules;
mod mutex;
mod nls;
pub mod path;
mod process;
mod profile;
mod resource;
mod seek;
mod slots;
mod heap;
mod semaphore;
mod seh;
mod priority;
pub mod sync;
mod threading;
mod threads;
pub mod user;
mod version;
pub mod vm;
pub mod winmm;

use std::collections::{BTreeMap, BTreeSet};

use kome::{
    AddrWidth, BackingOffset, ExitCode, IoId, IoOutcome, Kernel, MapSource, ObjectId, PageSize, ProcessId,
    ProcessPhase, Prot, Resource, SignalMode, SignalSpec, Start, ThreadId, WaitOutcome,
};
use sake_cpu::exec::MemFault;
use sake_cpu::{Cpu, Reg};
use sake_wasm::region::Region;

use crate::end::{Broken, End, Exception, Touch, Unsupported, Violation, or_limit};
use crate::guest::{GRANULE, PAGE, Va, align_up};
use crate::host::{StorageError, Stream, Transfer};
use crate::load;
use crate::mem::{Backings, Memory};
use crate::pe::{Image, Import, Symbol};
use crate::svc::files::{FileKey, Files};
use error::{
    STATUS_ACCESS_VIOLATION, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError,
};
use handles::{Handle, Handles, Object};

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
/// 実行ファイルがスタックの大きさを指定しないときの大きさ。
const DEFAULT_STACK: u32 = 0x10_0000;
/// 例外ハンドラの列の終わり。
const NO_HANDLER: u32 = 0xFFFF_FFFF;
/// スレッド環境の中の位置。
const TEB_EXCEPTION_LIST: u32 = 0x00;
const TEB_STACK_BASE: u32 = 0x04;
const TEB_STACK_LIMIT: u32 = 0x08;
const TEB_SELF: u32 = 0x18;
const TEB_PROCESS_ID: u32 = 0x20;
const TEB_THREAD_ID: u32 = 0x24;
const TEB_PEB: u32 = 0x30;
const TEB_LAST_ERROR: u32 = 0x34;
/// スレッド環境の、TLS の内容への指し先の表 (ThreadLocalStoragePointer) の場所。
const TEB_TLS_POINTER: u32 = 0x2C;
/// TLS の関数の表の長さの上限 (0 で終わらなければ止める)。
pub const MAX_TLS_CALLBACKS: u32 = 256;
/// TLS の関数に渡す理由 (DLL_PROCESS_DETACH・DLL_PROCESS_ATTACH・DLL_THREAD_ATTACH・DLL_THREAD_DETACH)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TlsReason {
    /// DLL_PROCESS_DETACH (0)。
    ProcessDetach,
    /// DLL_PROCESS_ATTACH (1)。
    ProcessAttach,
    /// DLL_THREAD_ATTACH (2)。
    ThreadAttach,
    /// DLL_THREAD_DETACH (3)。
    ThreadDetach,
}

impl TlsReason {
    /// 関数に渡す値。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: TLS の関数と DllMain に渡す理由の値 (DLL_PROCESS_DETACH 0 から DLL_THREAD_DETACH 3)
    const fn value(self) -> u32 {
        match self {
            TlsReason::ProcessDetach => 0,
            TlsReason::ProcessAttach => 1,
            TlsReason::ThreadAttach => 2,
            TlsReason::ThreadDetach => 3,
        }
    }
}
/// プロセス環境の中の位置。
const PEB_IMAGE_BASE: u32 = 0x08;
/// ゲストに見せるプロセス ID。
const PROCESS_ID: u32 = 0x1000;
/// 最初のスレッド (実行ファイルの入口から始まる) の ID。
const MAIN_THREAD_ID: u32 = PROCESS_ID + 4;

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

/// 互換層が一度の処理で使う、ランタイムの他の部分。
pub struct Env<'a> {
    /// 共通カーネル。
    pub kernel: &'a mut Kernel,
    /// メモリの実体の表。
    pub backings: &'a mut Backings,
    /// メモリの内容を置く領域 (実行器が作り、実行統括が持つ)。
    pub region: &'a mut dyn Region,
    /// 記憶域と時計。
    pub host: &'a mut dyn crate::host::Services,
    /// まだホストへ出していない要求の中身。
    pub outgoing: &'a mut BTreeMap<IoId, Outgoing>,
    /// まだホストへ渡していない出力 (音と画面)。
    pub outputs: &'a mut Vec<crate::host::Output>,
}

impl Env<'_> {
    /// `process` のメモリへアクセスする。経路そのものの障害は実行を止める。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: メモリの経路そのものが壊れれば `Broken` @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 後: `access` をそのプロセスのメモリで行った結果 @test(sake::headless the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — `access` が書いた後で経路の障害が分かる @test(a_host_failure_and_a_hang_return_every_host_file)
    pub fn mem<R>(&mut self, process: ProcessId, access: impl FnOnce(&mut Memory<'_>) -> R) -> Result<R, End> {
        let mut memory = Memory::new(self.kernel, process, self.backings, self.region);
        let result = access(&mut memory);
        match memory.broken() {
            Some(broken) => Err(End::Broken(Broken::Memory(broken))),
            None => Ok(result),
        }
    }

    /// 空いている範囲へ、0 で埋めた内容を持つマッピングを置く。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 長さ 0 なら内部の不変条件の違反。kome の失敗なら `End` @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 後: 空いている範囲へ 0 で埋めた実体を置く。実体かマッピングを作れなければその資源 @test(sake::headless the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel, self.region
    /// - 失敗: 変えうる self.backings, self.kernel, self.region — 実体を作った後で置く途中で止まる @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 順序: 実体を作って覚え、置いてから実体の参照を放す (以後はマッピングだけが生かす) @test(cancelling_anywhere_returns_every_host_file)
    pub fn commit(&mut self, process: ProcessId, base: Va, len: u32, prot: Prot) -> Result<Result<(), Resource>, End> {
        let range = base.range(u64::from(len)).ok_or(End::Broken(Broken::State("長さ 0 の確保")))?;
        let backing = match or_limit(self.kernel.create_backing(process, u64::from(len)))? {
            Ok(backing) => backing,
            Err(resource) => return Ok(Err(resource)),
        };
        if self.backings.insert(self.region, backing, u64::from(len)).is_err() {
            self.kernel.release_backing(process, backing)?;
            return Ok(Err(Resource::HostMemory));
        }
        let source = MapSource::Backing { backing, offset: BackingOffset::new(0) };
        let mapped = or_limit(self.backings.map(self.kernel, process, range, source, prot))?;
        // 以後はマッピングだけが実体を生かす。外したときに kome が解放を知らせる。
        self.kernel.release_backing(process, backing)?;
        Ok(mapped.map(|_| ()))
    }

    /// 空いている範囲を、内容の無い予約にする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 長さ 0 なら内部の不変条件の違反。kome の失敗なら `End` @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 後: 空いている範囲を内容の無い予約にする。できなければその資源 @test(sake::headless the_default_host_matches_windows)
    /// - 変える: self.backings, self.kernel
    /// - 失敗: 変えうる self.backings, self.kernel — 予約の途中で止まる @test(a_host_failure_and_a_hang_return_every_host_file)
    pub fn reserve(&mut self, process: ProcessId, base: Va, len: u64) -> Result<Result<(), Resource>, End> {
        let range = base.range(len).ok_or(End::Broken(Broken::State("長さ 0 の予約")))?;
        Ok(or_limit(self.backings.map(self.kernel, process, range, MapSource::Reserved, Prot::NONE))?.map(|_| ()))
    }
}

/// 境界の一つの入口が表すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
enum GateTarget {
    /// スレッドの開始関数からの復帰。
    ThreadReturn,
    /// 手続きの呼び出し ([`callback`]) からの復帰。
    CallbackReturn,
    /// 音の出力装置の通知のスレッドの入口 ([`winmm::api::service`])。
    WaveService,
    /// マルチメディアの時計のスレッドの入口 ([`winmm::timer::service`])。
    TimerService,
    /// DLL の初期化の関数と TLS の関数を呼んでから開始関数へ移る、スレッドの入口。
    Attach,
    /// 実装している関数 ([`api::TABLES`] の表の番号と位置)。
    Api(usize, usize),
    /// 実装している COM の方法 ([`com::INTERFACES`] の番号と仮想関数の表の位置)。
    Method(usize, usize),
    /// 実装していない関数。
    Missing { module: String, symbol: String },
    /// 例外ハンドラか未処理の例外の関数からの復帰 ([`seh`])。
    ExceptionReturn,
    /// 例外のハンドラを呼ぶ間に積む入れ子の登録のハンドラ。
    NestedException,
    /// 巻き戻しのハンドラを呼ぶ間に積む入れ子の登録のハンドラ。
    NestedUnwind,
    /// スレッドの連なりの底の登録のハンドラ。
    BottomHandler,
}

/// 関数から戻るときに使う、呼び出しの枠。
#[derive(Clone, Copy, Debug)]
struct Frame {
    /// 戻り先。
    ret: u32,
    /// 引数を捨てた後の ESP。
    esp: u32,
}

/// 進行中の転送の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Direction {
    /// ゲストへ読み込む。
    Read {
        /// 読み込む先。
        buffer: Va,
    },
    /// ゲストの内容を書き出す。
    Write,
}

/// スレッドが止まっている理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    /// `WaitForSingleObject` の待機。
    Wait,
    /// mutex の待機。合図を取れば持ち主になる。
    Mutex {
        /// 待っている mutex。
        key: mutex::MutexKey,
    },
    /// クリティカルセクションの待機。起こされたら入り直す。
    Section {
        /// 待っているクリティカルセクション。
        cs: u32,
    },
    /// 音の出力装置の通知のスレッドの待機。装置の知らせか次のバッファの返る時刻で解ける。
    Wave,
    /// マルチメディアの時計のスレッドの待機。時計が作られるか次の期限で解ける。
    Timer,
    /// GetMessageA の待機。列に何か入るか、次のタイマの期限で解け、取り出し直す。
    Message {
        /// MSG を書く場所。
        msg: Va,
        /// 取り出すメッセージの選び方。
        filter: user::Filter,
    },
    /// 同期の読み書き。
    Transfer {
        /// kome の要求。
        io: IoId,
        /// 向き。
        direction: Direction,
        /// 対象がファイルなら、そのファイル。
        file: Option<FileKey>,
        /// 転送したバイト数を書く場所。
        count: Va,
        /// 終端したときに決まった、ゲストへ返すエラー。
        error: Option<WinError>,
        /// 終端したときに決まった、ゲストの中で起こす例外。
        fault: Option<Exception>,
        /// 終端したか。
        settled: bool,
    },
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
    stack_len: u32,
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

/// スレッドの記録。スレッドが終わっても、ハンドルが残る間は終了コードを答える。
#[derive(Debug)]
struct ThreadRecord {
    thread: Option<ThreadId>,
    /// 終了時に数が 1 になる資源。
    exit: ObjectId,
    code: Option<u32>,
    handles: u32,
}

/// 関数の処理の結果。
#[derive(Debug)]
pub enum Reply {
    /// 値を返して呼び出し元へ戻る。
    Return(u32),
    /// スレッドは待機に入った。結果は後で決まる。
    Block(Pending),
    /// スレッドまたはプロセスが終了した。
    Ended,
    /// ゲストの中で例外を起こす。
    Raise(Exception),
    /// ゲストの関数を呼び、戻ったら続きを処理する。
    Call(callback::Callback),
    /// 例外を配るか巻き戻す (RaiseException・RtlUnwind)。
    Seh(seh::Request),
}

/// 一つの Windows プロセス。
#[derive(Debug)]
pub struct Windows {
    process: ProcessId,
    gates: Vec<GateTarget>,
    handles: Handles,
    files: Files,
    /// `VirtualAlloc` で確保した領域: 先頭から大きさへ。
    regions: BTreeMap<u32, u32>,
    threads: BTreeMap<ThreadId, ThreadState>,
    records: BTreeMap<u32, ThreadRecord>,
    /// 進行中の同期の読み書き: 要求から、待っているスレッドへ。
    transfers: BTreeMap<IoId, ThreadId>,
    /// 作る途中で取りやめたスレッド。終了の知らせを受けたら忘れる。
    discarded: BTreeSet<ThreadId>,
    next_thread_id: u32,
    peb: Va,
    default_stack: u32,
    std_handles: [Handle; 3],
    exit: Option<u32>,
    exception: Option<Exception>,
    /// 実行ファイルを置いた基底 (GetModuleHandleA(NULL))。
    image_base: u32,
    /// 実行ファイルのイメージの大きさ (バイト) と export (プロファイラーが名前を付けるのに使う)。
    image_size: u32,
    image_exports: crate::pe::Exports,
    /// 実行ファイルに資源のディレクトリがある。
    image_resources: bool,
    /// 実行ファイルの、例外のハンドラとして呼んでよい関数 (SafeSEH)。
    image_handlers: crate::pe::Handlers,
    /// 既定の ANSI コードページ。
    code_page: crate::run::CodePage,
    /// 実行ファイルの TLS のディレクトリ (置いた基底での仮想アドレス)。
    tls: Option<crate::pe::Tls>,
    /// 実行ファイルと同じ所の DLL の中身。
    libraries: modules::Libraries,
    /// 読み込んだ DLL (初期化の順)。
    modules: Vec<modules::Module>,
    /// クリティカルセクション: ゲストの構造のアドレスから、所有の状態へ。
    sections: BTreeMap<u32, sync::Section>,
    /// mutex。
    mutexes: mutex::Mutexes,
    /// 互換層が関数の表で作る DLL の、読み込みの状態。
    table_modules: dynamic::TableModules,
    /// `TlsAlloc` の番号。
    slots: slots::Slots,
    /// 実行ファイルのパスとコマンド行。
    process_text: process::Process,
    /// 環境変数。
    environment: environ::Environment,
    /// コンソールの制御の知らせ。
    console: console::Console,
    /// `SetUnhandledExceptionFilter` で置いた関数 (0 は無し)。
    top_filter: u32,
    /// ウィンドウとメッセージ。
    user: user::User,
    /// GDI のオブジェクト。
    gdi: gdi::Gdi,
    /// プロセスのヒープ。
    heap: heap::Heap,
    /// 開いた音の出力装置。
    winmm: winmm::Winmm,
    /// COM のオブジェクトの領域。
    com: com::Com,
    /// DirectDraw のオブジェクト。
    ddraw: ddraw::Ddraw,
}

/// # 契約
/// - 前: なし
/// - 後: 内部の不変条件の違反 `what` での終わり
fn state(what: &'static str) -> End {
    End::Broken(Broken::State(what))
}

/// 待機の結果を、`WaitForSingleObject` の返す値にする。
///
/// # 契約
/// - 前: なし
/// - 拒む: 中断を受け付けない待機が中断されたか、位置が 32 ビットを超えれば内部の不変条件の違反
/// - 後: WAIT_OBJECT_0 に位置を足した値、全て揃えば WAIT_OBJECT_0、時間切れなら WAIT_TIMEOUT
fn wait_value(outcome: WaitOutcome) -> Result<u32, End> {
    match outcome {
        WaitOutcome::Signaled { index } => WAIT_OBJECT_0.checked_add(index).ok_or(state("待機の対象の位置")),
        WaitOutcome::AllSignaled => Ok(WAIT_OBJECT_0),
        WaitOutcome::TimedOut => Ok(WAIT_TIMEOUT),
        WaitOutcome::Interrupted => Err(state("中断を受け付けない待機が中断された")),
    }
}

/// ゲストのポインタへの読み書きが失敗したときの例外。
///
/// # 契約
/// - 前: なし
/// - 後: `eip` で `fault` のアドレスに触れた STATUS_ACCESS_VIOLATION の例外
fn access_violation(eip: u32, fault: MemFault) -> Exception {
    violation(eip, fault.addr, touch(fault.access))
}

/// `addr` への `access` のアクセス違反 (`eip` で起きた)。
///
/// # 契約
/// - 前: なし
/// - 後: STATUS_ACCESS_VIOLATION で、触れたアドレスと触れ方を持つ例外
fn violation(eip: u32, addr: u32, access: Touch) -> Exception {
    Exception { code: STATUS_ACCESS_VIOLATION, eip, violation: Some(Violation { addr, access }) }
}

/// 実行器の触れ方を、例外の記録の触れ方にする。
///
/// # 契約
/// - 前: なし
/// - 後: 読みは読み、書きは書き、命令の読みは実行
pub(crate) const fn touch(access: sake_cpu::exec::Access) -> Touch {
    match access {
        sake_cpu::exec::Access::Read => Touch::Read,
        sake_cpu::exec::Access::Write => Touch::Write,
        sake_cpu::exec::Access::Execute => Touch::Execute,
    }
}

impl Windows {
    /// プロセスを作り、イメージを配置し、最初のスレッドを実行待ちにする。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 入口の無いイメージ、読めない DLL、扱わない import、資源が尽きるか kome の失敗なら `End` @test(sake::image image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    /// - 後: 32 ビットのプロセスを作り、利用者の使えない範囲を予約で塞ぎ、イメージと DLL を置いて import を結び、プロセスの環境を整えて、最初のスレッドを (TLS と DllMain の知らせを先に) 実行待ちにした Windows @test(the_command_runs_headless_like_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — プロセスを作った後で止まる (後片付けは実行統括がプロセスごと行う) @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 順序: 範囲を塞いでからイメージを置き、DLL と import を結んでから最初のスレッドを作る @test(sake::image image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    pub fn start(env: &mut Env<'_>, mut image: Image, program: crate::run::Program<'_>, speakers: crate::run::Speakers, code_page: crate::run::CodePage) -> Result<Windows, End> {
        let libraries = modules::libraries(program.libraries);
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let (process, _) = env.kernel.create_process(AddrWidth::Bits32, page)?;
        // 利用者が使えない範囲を、内容の無い予約で塞ぐ。
        let blocked = [
            (0, u64::from(USER_FIRST)),
            (GATE_FIRST, u64::from(GATE_LAST - GATE_FIRST) + 1),
            (SHARED_FIRST, u64::from(SHARED_FIRST.wrapping_neg())),
        ];
        for (first, len) in blocked {
            env.reserve(process, Va::new(first), len)?.map_err(End::Limit)?;
        }

        let mut win = Windows {
            process,
            gates: vec![GateTarget::ThreadReturn, GateTarget::CallbackReturn, GateTarget::WaveService, GateTarget::Attach, GateTarget::ExceptionReturn, GateTarget::NestedException, GateTarget::NestedUnwind, GateTarget::BottomHandler],
            handles: Handles::default(),
            files: Files::default(),
            regions: BTreeMap::new(),
            threads: BTreeMap::new(),
            records: BTreeMap::new(),
            transfers: BTreeMap::new(),
            discarded: BTreeSet::new(),
            next_thread_id: MAIN_THREAD_ID,
            peb: Va::new(0),
            default_stack: if image.stack_reserve == 0 { DEFAULT_STACK } else { image.stack_reserve },
            std_handles: [Handle(0); 3],
            exit: None,
            exception: None,
            image_base: 0,
            image_size: 0,
            image_exports: crate::pe::Exports::default(),
            image_resources: false,
            image_handlers: crate::pe::Handlers::Any,
            code_page,
            tls: None,
            sections: BTreeMap::new(),
            mutexes: mutex::Mutexes::default(),
            table_modules: dynamic::TableModules::new(),
            slots: slots::Slots::default(),
            process_text: process::Process::default(),
            environment: environ::Environment::default(),
            console: console::Console::default(),
            top_filter: 0,
            libraries,
            modules: Vec::new(),
            user: user::User::default(),
            gdi: gdi::Gdi::default(),
            heap: heap::Heap::default(),
            winmm: winmm::Winmm::new(speakers),
            com: com::Com::default(),
            ddraw: ddraw::Ddraw::default(),
        };
        let entry = image.entry.ok_or(End::Unsupported(Unsupported::NoEntry))?;
        let (preferred, tls) = (image.preferred_base, image.tls);
        win.image_resources = image.resources;
        win.image_handlers = core::mem::take(&mut image.handlers);
        win.image_size = image.size();
        win.image_exports = core::mem::take(&mut image.exports);
        let mut needed: Vec<String> = Vec::new();
        for import in &image.imports {
            if win.beside_exe(&import.module) && !needed.contains(&import.module) {
                needed.push(import.module.clone());
            }
        }
        for module in &needed {
            win.load_library(env, module, &mut Vec::new())?;
        }
        let base = load::place(env, process, image, |import| win.bind(import))?;
        win.image_base = base.get();
        if let Some(tls) = tls {
            // ディレクトリの値は望む基底での仮想アドレス (表の中身は再配置が直してある)。
            let delta = base.get().wrapping_sub(preferred);
            let moved = |va: u32| if va == 0 { 0 } else { va.wrapping_add(delta) };
            let tls = crate::pe::Tls { start: moved(tls.start), end: moved(tls.end), index: moved(tls.index), callbacks: moved(tls.callbacks), zero_fill: tls.zero_fill };
            // 実行ファイルの TLS の番号は 0。
            env.mem(process, |mem| mem.write_u32(Va::new(tls.index), 0))?.map_err(|_| state("TLS の番号の場所へ書けない"))?;
            win.tls = Some(tls);
        }

        let peb = win.system_page(env)?.map_err(End::Limit)?;
        env.mem(process, |mem| mem.write_u32(peb.wrapping_add(PEB_IMAGE_BASE), base.get()))?
            .map_err(|_| state("プロセス環境へ書けない"))?;
        win.peb = peb;

        win.place_process_text(env, program)?.map_err(End::Limit)?;

        let streams = [Object::ConsoleInput, Object::ConsoleOutput(Stream::Out), Object::ConsoleOutput(Stream::Err)];
        for (slot, object) in win.std_handles.iter_mut().zip(streams) {
            *slot = win.handles.insert(object).ok_or(state("ハンドルの数値"))?;
        }

        let start = base.wrapping_add(entry);
        // 受け手を借りたまま引数で同じ値の欄を読むと Flux が止まるので、先に写す。
        let stack = win.default_stack;
        win.spawn(env, start, peb.get(), stack, TlsReason::ProcessAttach)?.map_err(End::Limit)?;
        Ok(win)
    }

    /// このプロセス。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: このプロセス @test(sake::process process::the_default_host_matches_windows)
    #[must_use]
    pub const fn process(&self) -> ProcessId {
        self.process
    }

    /// プロセスの終了コード。終了していなければ `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 終了していなければ `None`
    /// - 後: プロセスの終了コード @test(sake::process process::the_default_host_matches_windows)
    #[must_use]
    pub const fn exit_code(&self) -> Option<u32> {
        self.exit
    }

    /// プロセスを終わらせた、処理されなかった例外。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 例外で終わっていなければ `None`
    /// - 後: プロセスを終わらせた、処理されなかった例外 @test(sake::seh seh::the_unhandled_seh_scenarios_match_windows)
    #[must_use]
    pub const fn exception(&self) -> Option<Exception> {
        self.exception
    }

    /// 開いているハンドルの数。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 開いているハンドルの数 @test(a_host_failure_and_a_hang_return_every_host_file)
    #[must_use]
    pub fn open_handles(&self) -> usize {
        self.handles.len()
    }

    /// `io` の終端を待っているスレッドがあるか。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: `io` の終端を待っているスレッドがあるか @test(cancelling_anywhere_returns_every_host_file)
    #[must_use]
    pub fn waiting_on(&self, io: IoId) -> bool {
        self.transfers.contains_key(&io)
    }

    /// スレッドの CPU の状態。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 無いスレッドなら `None`
    /// - 後: スレッドの CPU の状態 @test(sake::frame frame::the_default_host_matches_windows)
    #[must_use]
    pub fn cpu(&self, thread: ThreadId) -> Option<Cpu> {
        self.threads.get(&thread).map(|state| state.cpu)
    }

    /// 実行した後の CPU の状態を保存する。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 無いスレッドなら内部の不変条件の違反 @test(sake::frame frame::the_default_host_matches_windows)
    /// - 後: スレッドの CPU の状態を `cpu` にする @test(sake::frame frame::the_default_host_matches_windows)
    /// - 変える: self.threads
    /// - 失敗: 何も変えない @test(sake::frame frame::the_default_host_matches_windows)
    pub fn set_cpu(&mut self, thread: ThreadId, cpu: Cpu) -> Result<(), End> {
        self.threads.get_mut(&thread).ok_or(state("実行したスレッドの状態が無い"))?.cpu = cpu;
        Ok(())
    }

    /// import を、読み込んだ DLL の export か境界の入口へ結びつけ、そのアドレスを返す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 隣の DLL に無い export、境界の入口が尽きれば `End`
    /// - 後: 隣の DLL の import はその export のアドレス。他は互換層の表を覚え、境界の入口のアドレス
    /// - 変える: self
    /// - 失敗: 変えうる self — 表を覚えた後で入口が尽きる
    fn bind(&mut self, import: &Import) -> Result<u32, End> {
        if self.beside_exe(&import.module) {
            return self.export(&import.module, &import.symbol);
        }
        self.imported_table(&import.module);
        self.host_gate(import).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// import を互換層の関数の境界の入口へ結びつけ、そのアドレスを返す。入口が尽きたら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 入口が尽きれば `None`
    /// - 後: 互換層の表にあればその関数、無ければ扱わない関数の入口 (同じ相手は同じ入口) のアドレス
    /// - 変える: self.gates
    /// - 失敗: 変えうる self.gates — 新しい入口を足した後で範囲を超えると分かる
    fn host_gate(&mut self, import: &Import) -> Option<u32> {
        let module = import.module.to_ascii_lowercase();
        let module = module.strip_suffix(".dll").unwrap_or(&module);
        let known = match &import.symbol {
            Symbol::Name(name) => api::find(module, name),
            Symbol::Ordinal(_) => None,
        };
        let target = match known {
            Some((table, index)) => GateTarget::Api(table, index),
            None => GateTarget::Missing {
                module: import.module.clone(),
                symbol: match &import.symbol {
                    Symbol::Name(name) => name.clone(),
                    Symbol::Ordinal(ordinal) => format!("#{ordinal}"),
                },
            },
        };
        self.gate_address(target)
    }

    /// 境界の入口 `target` のアドレス (無ければ新しい入口を作る)。入口が尽きたら `None`。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: 入口が境界の範囲を超えれば `None`
    /// - 後: `target` の入口 (無ければ足す) のアドレス
    /// - 変える: self.gates
    /// - 失敗: 変えうる self.gates — 新しい入口を足した後で範囲を超えると分かる
    fn gate_address(&mut self, target: GateTarget) -> Option<u32> {
        let index = match self.gates.iter().position(|gate| *gate == target) {
            Some(index) => index,
            None => {
                self.gates.push(target);
                self.gates.len().checked_sub(1)?
            }
        };
        let offset = u32::try_from(index).ok()?.checked_mul(GATE_SLOT)?;
        GATE_FIRST.checked_add(offset).filter(|addr| *addr <= GATE_LAST)
    }

    /// プロセスとスレッドの環境のための一ページを確保する。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: `system_block` の拒むもの
    /// - 後: システムの範囲の読み書きできる一ページ。場所が無ければその資源
    /// - 変える: env
    /// - 失敗: 変えうる env — 確保の途中で止まる
    fn system_page(&mut self, env: &mut Env<'_>) -> Result<Result<Va, Resource>, End> {
        self.system_block(env, PAGE)
    }

    /// システムの範囲に `len` バイト (ページの倍数) の読み書きできる領域を取る。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: アドレスが 32 ビットを超えれば内部の不変条件の違反。kome の失敗なら `End`
    /// - 後: システムの範囲の最も低い空きに `len` バイトの読み書きできる領域を置く。場所が無ければ `Mappings`
    /// - 変える: env
    /// - 失敗: 変えうる env — 確保の途中で止まる
    fn system_block(&mut self, env: &mut Env<'_>, len: u32) -> Result<Result<Va, Resource>, End> {
        let within = Va::new(SYSTEM_FIRST).range(u64::from(SYSTEM_LAST - SYSTEM_FIRST) + 1).ok_or(state("環境の範囲"))?;
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let Some(addr) = env.kernel.find_free(self.process, u64::from(len), page, within)? else {
            return Ok(Err(Resource::Mappings));
        };
        let addr = Va::from_kome(addr).ok_or(state("32 ビットに収まらないアドレス"))?;
        Ok(env.commit(self.process, addr, len, Prot::READ_WRITE)?.map(|()| addr))
    }

    /// 通知のスレッドの入口のアドレス (境界の入口 2)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 通知のスレッドの入口 (境界の入口 2) のアドレス
    fn wave_service_gate(&self) -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(2))
    }

    /// 例外ハンドラからの復帰の入口のアドレス (境界の入口 4)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 境界の入口 4 のアドレス
    fn exception_return_gate(&self) -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(4))
    }

    /// 入れ子の登録のハンドラの入口のアドレス (例外は境界の入口 5、巻き戻しは 6)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 例外の入れ子なら入口 5、巻き戻しの入れ子なら入口 6 のアドレス
    fn nested_gate(&self, nested: seh::Nested) -> u32 {
        let index = match nested {
            seh::Nested::Exception => 5,
            seh::Nested::Unwind => 6,
        };
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(index))
    }

    /// スレッドの連なりの底の登録のハンドラの入口のアドレス (境界の入口 7)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 境界の入口 7 のアドレス
    fn bottom_gate(&self) -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(7))
    }

    /// `addr` が入れ子の登録のハンドラの入口なら、その種類。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: なし
    /// - 後: 入口 5 なら例外、入口 6 なら巻き戻しの入れ子。他は `None`
    fn nested_of(&self, addr: u32) -> Option<seh::Nested> {
        [seh::Nested::Exception, seh::Nested::Unwind].into_iter().find(|nested| self.nested_gate(*nested) == addr)
    }

    /// 知らせの入口のアドレス (境界の入口 3)。
    ///
    /// # 契約
    /// - 前: なし
    /// - 後: 知らせの入口 (境界の入口 3) のアドレス
    fn attach_gate(&self) -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(3))
    }

    /// 利用者の領域のうち、`len` バイトが入る最も低い空きを探す。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: アドレスが 32 ビットを超えれば内部の不変条件の違反。kome の失敗なら `End`
    /// - 後: 利用者の範囲で `len` バイトが入る、確保の粒度に揃った最も低い空き。無ければ `None`
    /// - 失敗: 何も変えない
    fn find_user(&self, env: &Env<'_>, len: u32) -> Result<Option<Va>, End> {
        let within = Va::new(USER_FIRST).range(u64::from(USER_LAST - USER_FIRST) + 1).ok_or(state("利用者の範囲"))?;
        let granule = PageSize::new(u64::from(GRANULE)).ok_or(state("確保の粒度"))?;
        let found = env.kernel.find_free(self.process, u64::from(len), granule, within)?;
        found.map(|addr| Va::from_kome(addr).ok_or(state("32 ビットに収まらないアドレス"))).transpose()
    }

    /// マッピングを外す。プロセスが終了処理に入っていれば、kome が既に外している。
    ///
    /// # 契約
    /// - 前: なし
    /// - 拒む: kome の失敗なら `End`
    /// - 後: プロセスが生きていればマッピングを外す (終了処理に入っていれば kome が外している)
    /// - 変える: env
    /// - 失敗: 変えうる env — 外す途中で止まる
    fn unmap(&self, env: &mut Env<'_>, base: Va, len: u32) -> Result<(), End> {
        if env.kernel.process_phase(self.process) == Ok(ProcessPhase::Alive)
            && let Some(range) = base.range(u64::from(len))
        {
            env.backings.unmap(env.kernel, self.process, range)?;
        }
        Ok(())
    }

}
