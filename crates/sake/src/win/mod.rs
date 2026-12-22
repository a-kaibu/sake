//! Windows Personality: Windows の呼び出しと ABI を、kome・サービス・ホストの操作へ対応づける。
//!
//! ここが持つのは、ゲストに見せる番号 (ハンドル、スレッド ID)、スレッドごとの領域の ABI、
//! 呼び出し規約、エラーコード、例外の扱いである。資源の寿命と待機は kome が、ファイルの
//! 内容はサービスとホストが持つ。

pub mod api;
#[macro_use]
pub mod cases;
pub mod callback;
mod calls;
mod crt;
pub(crate) mod ctx;
pub mod ddraw;
pub mod d3dx9;
pub mod dinput;
pub mod dinput8;
pub mod quartz;
pub mod dsound;
mod env;
pub mod error;
pub use self::env::Env;
use self::env::{Repair, abi};
pub mod gdi32;
pub mod geom;
mod division;
mod exports;
pub mod pixels;
mod mpr;
mod msvfw32;
mod ws2_32;
mod imm32;
mod wtsapi32;
mod uxtheme;
mod shlwapi;
pub mod shell32;
pub mod version;
pub mod combase;
pub mod shcore;
mod comctl32;
pub mod oleaut32;
pub mod ole32;
pub mod advapi32;
pub mod kernel32;
pub mod handles;
mod modules;
mod launch;
mod procs;
mod records;
mod security;
mod threads;
pub mod user32;
mod userland;
pub mod winmm;

use std::collections::{BTreeMap, BTreeSet};

use kome::{
    AddrWidth, ExitCode, IoId, IoOutcome, ObjectId, PageSize, ProcessId,
    ProcessPhase, Resource, SignalMode, SignalSpec, Start, ThreadId, WaitOutcome,
};
use sake_cpu::exec::MemFault;
use sake_cpu::{Cpu, Reg};

use crate::end::{Broken, Detail, End, Exception, Touch, Unsupported, Violation, or_limit};
use crate::guest::{GRANULE, PAGE, Va, align_up};
use crate::host::{StorageError, Stream, Transfer};
use crate::pe::{Image, Import, Symbol};
use crate::svc::files::{FileKey, Files};
use self::error::{
    STATUS_ACCESS_VIOLATION, STATUS_GUARD_PAGE_VIOLATION, WAIT_OBJECT_0, WAIT_TIMEOUT, WinError,
};
use self::handles::Handles;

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
    /// - 後: TLS の関数と DllMain に渡す理由の値 (DLL_PROCESS_DETACH 0 から DLL_THREAD_DETACH 3)
    ///
    /// 篩型で絞らない: 番号はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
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
    /// 実装している関数 (その DLL の表 [`api::Dll::tables`] の行)。
    Api(&'static api::Api),
    /// 実装している COM の方法 ([`ole32::com::INTERFACES`] の番号と仮想関数の表の位置)。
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
    /// ファイルの長さを変える (SetEndOfFile)。転送量を書く先は無い。
    Resize {
        /// 新しい長さ。
        len: u64,
    },
}

/// ローダの錠が空いてから続ける所。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoaderResume {
    /// 呼ばれた入口から同じ処理をやり直す (錠に入る前に何も変えていない)。
    Entry,
    /// FLS の後始末を終えたスレッドを、この終了コードで終える続き。
    EndThread(u32),
}

/// スレッドが止まっている理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pending {
    /// `WaitForSingleObject` の待機。
    Wait,
    /// mutex の待機。合図を取れば持ち主になる。
    Mutex {
        /// 待っている mutex。
        key: kernel32::mutex::MutexKey,
    },
    /// `WaitForMultipleObjects` の待機 (続きは [`kernel32::Kernel32::many_waits`])。
    Many,
    /// クリティカルセクションの待機。起こされたら入り直す。
    Section {
        /// 待っているクリティカルセクション。
        cs: u32,
    },
    /// ローダの錠の待機。
    Loader {
        /// 錠が空いてから続ける所。
        resume: LoaderResume,
    },
    /// 音の出力装置の通知のスレッドの待機。装置の知らせか次のバッファの返る時刻で解ける。
    Wave,
    /// マルチメディアの時計のスレッドの待機。時計が作られるか次の期限で解ける。
    Timer,
    /// 別のスレッドのウィンドウへ送った SendMessageA の答えの待機 ([`user32::sent`])。受け手が手続きから戻るか終わると解ける。
    Reply,
    /// 別のスレッドのウィンドウへ列の段が送ったメッセージの答えの待機 ([`user32::sent::send_step`])。解けると、答えを確かめて列の
    /// 次の段へ進む。
    StepReply,
    /// MsgWaitForMultipleObjects と WaitMessage の待機 (続きは [`user32::User::msgwaits`])。対象か列の合図か期限で解け、確かめ直す。
    MsgWait,
    /// GetMessageA の待機。列に何か入るか、次のタイマの期限で解け、取り出し直す。
    Message {
        /// MSG を書く場所。
        msg: Va,
        /// 取り出すメッセージの選び方。
        filter: user32::Filter,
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
    /// ファイル全体の読み込み ([`Whole`] の関数)。終端したら中身で答える。
    Whole {
        /// kome の要求。
        io: IoId,
        /// 読んでいるファイル (答えたら閉じる)。
        file: FileKey,
        /// 読み終えたら答える関数の種類。
        reader: Whole,
        /// 終端したときに決まった答え。
        answer: Option<Answered>,
    },
}

/// ファイル全体を読み終えてから答える関数の種類 (問い合わせはそれぞれの DLL の表に要求の番号で覚える)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whole {
    /// 初期化ファイル (GetPrivateProfileStringA・GetPrivateProfileIntA、kernel32 の profile_reads)。
    Profile,
    /// ファイルのフォントの登録 (AddFontResourceExA・AddFontResourceExW、gdi32 の font_reads)。
    FontFile,
    /// ファイルのカーソル (LoadCursorFromFileA)。
    CursorFile,
    /// 実行中に読み込むゲストの DLL (LoadLibraryA など、kernel32 の loader)。待ちが解けた後で続きを決める。
    Library,
    /// 動画のファイル (mciSendCommandA の MCI_OPEN、winmm の movies)。
    Movie,
    /// 実行ファイル自身でないファイルの版の情報 (GetFileVersionInfoSizeA など、version の reads)。
    VersionInfo,
    /// 子のプロセスの実行ファイル (CreateProcessA、kernel32 の launches)。
    Image,
}

/// 決まった答え: 戻り値と最後のエラー。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Answered {
    /// 戻り値。
    pub value: u32,
    /// 最後のエラー。
    pub error: WinError,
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

impl ThreadState {
    /// GetThreadContext に見せるレジスタ。
    ///
    /// Windows のスレッドはシステムの入口 (EAX が開始関数、EBX が引数、EFLAGS が始めの値) から始まる。sake は知らせる関数の無い
    /// スレッドを開始関数から直に始めるので、始めの状態のままのスレッドは、同じ役の知らせの入口にいるものとして見せる。
    ///
    /// # 契約
    /// - 後: 開始関数の始めで EAX も開始関数を指し、ESP がスタックの底のままなら、EIP が知らせの入口で EFLAGS が始めの値、他は今のレジスタ @test(sake::guests suspend::the_default_host_matches_windows)
    fn seen(&self) -> Cpu {
        let mut cpu = self.cpu;
        if cpu.eip == self.start && cpu.reg(sake_cpu::Reg::Eax) == self.start && cpu.reg(sake_cpu::Reg::Esp) % GRANULE == GRANULE - threads::FIRST_FRAME {
            cpu.eip = Windows::attach_gate();
        }
        if cpu.eip == Windows::attach_gate() {
            cpu.flags = sake_cpu::Flags::INITIAL;
        }
        cpu
    }
}

/// 関数の処理の結果。
#[derive(Debug)]
pub enum Reply {
    /// 値を返して呼び出し元へ戻る。
    Return(u32),
    /// x86 の EDX:EAX で 64 ビットの整数を返す。
    Return64(u64),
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
}

/// 一つの Windows プロセス。
#[derive(Debug)]
pub struct Windows {
    /// プロセスの核 (スレッド・ハンドル・記録・モジュール・イメージ)。
    core: Core,
    /// ウィンドウとメッセージ。
    user32: user32::User,
    /// GDI のオブジェクト。
    gdi32: gdi32::Gdi,
    /// 開いた音の出力装置。
    winmm: winmm::Winmm,
    /// DirectDraw のオブジェクト。
    ddraw: ddraw::Ddraw,
    /// D3DX 9 のバッファ。
    d3dx9: d3dx9::D3dx9,
    /// DirectInput のオブジェクト。
    dinput8: dinput8::Dinput8,
    /// DirectShow のフィルタグラフ。
    quartz: quartz::Quartz,
    dsound: dsound::Dsound,
    /// kernel32 の状態。
    kernel32: kernel32::Kernel32,
    /// ole32 の状態。
    ole32: ole32::Ole32,
    /// oleaut32 の状態。
    oleaut32: oleaut32::Oleaut32,
    /// advapi32 の状態。
    advapi32: advapi32::Advapi32,
    /// combase の状態 (無い)。
    combase: combase::Combase,
    /// shcore の状態 (無い)。
    shcore: shcore::Shcore,
    /// mpr の状態 (無い)。
    mpr: mpr::Mpr,
    /// msvfw32 の状態 (開いている HDRAWDIB)。
    msvfw32: msvfw32::Msvfw32,
    /// ws2_32 の状態 (始めた数)。
    ws2_32: ws2_32::Ws2_32,
    /// imm32 の状態 (スレッドの既定の入力文脈とウィンドウの付け替え)。
    imm32: imm32::Imm32,
    /// wtsapi32 の状態 (セッションの通知の登録)。
    wtsapi32: wtsapi32::Wtsapi32,
    /// uxtheme の状態 (プロセスで IsAppThemed を呼んだか)。
    uxtheme: uxtheme::Uxtheme,
    /// shlwapi の状態 (持たない)。
    shlwapi: shlwapi::Shlwapi,
    /// shell32 の状態 (無い)。
    shell32: shell32::Shell32,
    /// version の状態 (無い)。
    version: version::Version,
    /// comctl32 の状態。
    comctl32: comctl32::Comctl32,
    /// sake の C のランタイムの口の状態 (無い)。
    crt: crt::Crt,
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
    /// ディレクトリの変化の通知。
    pub(in crate::win) watches: crate::svc::watches::Watches,
    /// イメージの書き込める節のうち、置くときに再配置か import の束ねで書き換えたページの先頭。
    pub(in crate::win) patched_pages: BTreeSet<u32>,
    pub(in crate::win) threads: BTreeMap<ThreadId, ThreadState>,
    /// スレッドの記録 (スレッド ID から)、次に渡す ID、作りかけで取りやめたスレッド。
    pub(in crate::win) records: records::Records<ThreadId, ObjectId>,
    /// 進行中の同期の読み書き: 要求から、待っているスレッドへ。
    pub(in crate::win) transfers: BTreeMap<IoId, ThreadId>,
    pub(in crate::win) peb: Va,
    pub(in crate::win) default_stack: u32,
    pub(in crate::win) exit: Option<u32>,
    pub(in crate::win) exception: Option<Exception>,
    /// 実行ファイルを置いた基底 (GetModuleHandleA(NULL))。
    pub(in crate::win) image_base: u32,
    /// 実行ファイルのイメージの大きさ (バイト) と export (プロファイラーが名前を付けるのに使う)。
    pub(in crate::win) image_size: u32,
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
}

/// プロセスが起こされ方で持つ権利。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(in crate::win) struct Rights {
    /// 管理者に上げて起こしたプロセスか (ShellExecuteExA の動詞 runas、UAC の確認は「はい」とする)。
    pub(in crate::win) elevated: bool,
}

/// プロセス ID `pid` のプロセスの最初のスレッド (実行ファイルの入口から始まる) の ID。
///
/// # 契約
/// - 後: `pid` の 4 後
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(u32) -> u32)]
const fn main_thread_id(pid: u32) -> u32 {
    pid.wrapping_add(4)
}

/// # 契約
/// - 後: 内部の不変条件の違反 `what` での終わり
const fn state(what: &'static str) -> End {
    End::Broken(Broken::State(what))
}

/// 待機の結果を、`WaitForSingleObject` の返す値にする。
///
/// # 契約
/// - 拒む: 中断を受け付けない待機が中断されたか、位置が 32 ビットを超えれば内部の不変条件の違反
/// - 後: WAIT_OBJECT_0 に位置を足した値、全て揃えば WAIT_OBJECT_0、時間切れなら WAIT_TIMEOUT
///
/// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
#[flux_rs::spec(fn(WaitOutcome) -> Result<u32, End>)]
fn wait_value(outcome: WaitOutcome) -> Result<u32, End> {
    match outcome {
        WaitOutcome::Signaled { index } => WAIT_OBJECT_0.checked_add(index).ok_or(state("待機の対象の位置")),
        WaitOutcome::AllSignaled => Ok(WAIT_OBJECT_0),
        WaitOutcome::TimedOut => Ok(WAIT_TIMEOUT),
        WaitOutcome::Interrupted => Err(state("中断を受け付けない待機が中断された")),
    }
}

/// 境界の入口の表の `index` 番目のアドレス。
///
/// # 契約
/// - 拒む: 境界の範囲を超えれば `None`
/// - 後: GATE_FIRST から GATE_SLOT ごとに並べた `index` 番目のアドレス @test(sake::guests sse::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(usize) -> Option<u32>)]
fn gate_at(index: usize) -> Option<u32> {
    let offset = u32::try_from(index).ok()?.checked_mul(GATE_SLOT)?;
    GATE_FIRST.checked_add(offset).filter(|addr| *addr <= GATE_LAST)
}

impl Windows {
    /// 実行器がゲストの命令のアクセスで止まったときの例外を配る。見張りのページなら、そのページの見張りを
    /// 外してから配る (例外を受けたハンドラが同じ命令から続けると元の権限で通る。guest/guard.golden の
    /// read.page0・read.page0_again)。kome が書き込み時の複製で止めた (`kome_fault`) なら、例外を配らずにページを
    /// このプロセスだけの実体へ写し、まだ置いていない関数の入口のページなら置いて、同じ命令から続ける
    /// (guest/filemap.golden の view.copy.after、guest/apistub.golden)。
    ///
    /// # 契約
    /// - 拒む: 見張りを外せないか、ページを写せないか置けないか、配れなければ `End`
    /// - 後: [`Repair::of`] の直せるアクセスなら直して同じ命令から続ける @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests apistub::the_default_host_matches_windows)。見張りなら外して STATUS_GUARD_PAGE_VIOLATION、他は STATUS_ACCESS_VIOLATION を `eip` で配った @test(sake::guests guard::the_default_host_matches_windows) @test(sake::guests seh::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 見張りを外すかページを直した後で配る途中で止まる @test(sake::guests guard::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, ThreadId, u32, MemFault, Option<kome::MemFault>) -> Result<(), End>)]
    pub fn raise_fault(&mut self, env: &mut Env<'_>, thread: ThreadId, eip: u32, fault: MemFault, kome_fault: Option<kome::MemFault>) -> Result<(), End> {
        self.quiet_ended(env)?;
        if let Some(repair) = kome_fault.and_then(Repair::of) {
            env.repair(self.core.process, repair)?;
            env.kernel.continue_thread(thread)?;
            return Ok(());
        }
        match fault.cause {
            sake_cpu::exec::Cause::Guard => env.unguard(self.core.process, kome::GuestAddr::new(u64::from(fault.addr)))?,
            sake_cpu::exec::Cause::NotPresent | sake_cpu::exec::Cause::Protection => {}
        }
        self.raise(env, thread, access_violation(eip, fault))
    }
}

/// ゲストのポインタへの読み書きが失敗したときの例外。見張りのページなら STATUS_GUARD_PAGE_VIOLATION
/// (見張りはメモリの借りを返したときに外れている)、他は STATUS_ACCESS_VIOLATION。引数はどちらも触れ方と
/// アドレス (guest/guard.golden の read.page0)。
///
/// # 契約
/// - 後: `eip` で `fault` のアドレスに触れた例外。見張りなら STATUS_GUARD_PAGE_VIOLATION、他は STATUS_ACCESS_VIOLATION @test(sake::guests guard::the_default_host_matches_windows) @test(sake::guests seh::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, MemFault) -> Exception)]
const fn access_violation(eip: u32, fault: MemFault) -> Exception {
    let code = match fault.cause {
        sake_cpu::exec::Cause::Guard => STATUS_GUARD_PAGE_VIOLATION,
        sake_cpu::exec::Cause::NotPresent | sake_cpu::exec::Cause::Protection => STATUS_ACCESS_VIOLATION,
    };
    Exception { code, eip, detail: Detail::Access(Violation { addr: fault.addr, access: touch(fault.access) }) }
}

/// `addr` への `access` のアクセス違反 (`eip` で起きた)。
///
/// # 契約
/// - 後: STATUS_ACCESS_VIOLATION で、触れたアドレスと触れ方を持つ例外
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, u32, Touch) -> Exception)]
const fn violation(eip: u32, addr: u32, access: Touch) -> Exception {
    Exception { code: STATUS_ACCESS_VIOLATION, eip, detail: Detail::Access(Violation { addr, access }) }
}

/// 実行器の触れ方を、例外の記録の触れ方にする。
///
/// # 契約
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
    /// - 拒む: 入口の無いイメージ、読めない DLL、扱わない import、資源が尽きるか kome の失敗なら `End` @test(sake::guests image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    /// - 後: 32 ビットのプロセスを作り、利用者の使えない範囲を予約で塞ぎ、イメージと DLL を置いて import を結び、プロセスの環境を整えて、最初のスレッドを (TLS と DllMain の知らせを先に) 実行待ちにした Windows @test(the_command_runs_headless_like_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — プロセスを作った後で止まる (後片付けは実行統括がプロセスごと行う) @test(a_host_failure_and_a_hang_return_every_host_file)
    /// - 順序: 範囲を塞いでからイメージを置き、DLL と import を結んでから最初のスレッドを作る @test(sake::guests image::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    pub fn start(env: &mut Env<'_>, image: Image, program: crate::run::Program<'_>, speakers: crate::run::Speakers, code_page: crate::run::CodePage) -> Result<Windows, End> {
        let libraries = modules::libraries(program.libraries);
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let (process, _) = env.kernel.create_process(AddrWidth::Bits32, page)?;
        kernel32::vm::block_unusable(env, process)?;

        let mut win = Windows {
            core: Core::fresh(process, [PROCESS_ID, PARENT_ID], image.stack_reserve, code_page, libraries, Rights::default()),
            user32: user32::User::default(),
            gdi32: gdi32::Gdi::default(),
            winmm: winmm::Winmm::new(speakers),
            ddraw: ddraw::Ddraw::default(),
            d3dx9: d3dx9::D3dx9::default(),
            dinput8: dinput8::Dinput8::default(),
            quartz: quartz::Quartz::default(),
            dsound: dsound::Dsound::default(),
            kernel32: kernel32::Kernel32::new(),
            ole32: ole32::Ole32::default(),
            oleaut32: oleaut32::Oleaut32::default(),
            advapi32: advapi32::Advapi32::default(),
            combase: combase::Combase,
            shcore: shcore::Shcore,
            mpr: mpr::Mpr,
            msvfw32: msvfw32::Msvfw32::default(),
            ws2_32: ws2_32::Ws2_32::default(),
            imm32: imm32::Imm32::default(),
            wtsapi32: wtsapi32::Wtsapi32::default(),
            uxtheme: uxtheme::Uxtheme::default(),
            shlwapi: shlwapi::Shlwapi::default(),
            shell32: shell32::Shell32,
            version: version::Version::default(),
            comctl32: comctl32::Comctl32::default(),
            crt: crt::Crt,
            procs: procs::Procs::new(process, PROCESS_ID.wrapping_add(PROCESS_ID_STRIDE), speakers),
        };
        win.gdi32.system = gdi32::text::system::load(program.fonts)?;
        kernel32::folders::system_directories(env)?;
        let command: Vec<u16> = program.command_line().encode_utf16().collect();
        win.load_process(env, image, format!("C:\\{}", program.name.get()), &command)?;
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
    #[flux_rs::spec(fn(&Self) -> Option<u32>)]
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
    #[flux_rs::spec(fn(&Self) -> usize)]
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

    /// import を、読み込んだ DLL の export か境界の入口へ結びつけ、そのアドレスを返す。
    ///
    /// # 契約
    /// - 拒む: 隣の DLL に無い export、境界の入口が尽きれば `End`
    /// - 後: 隣の DLL の import はその export のアドレス。他は互換層の表を覚え、境界の入口のアドレス
    /// - 変える: self
    /// - 失敗: 変えうる self — 表を覚えた後で入口が尽きる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (結ぶだけ)
    #[flux_rs::spec(fn(&mut Self, &Import) -> Result<u32, End>)]
    fn bind(&mut self, import: &Import) -> Result<u32, End> {
        if let Some(addr) = self.guest_entry(&import.module, &import.symbol)? {
            return Ok(addr);
        }
        if self.beside_exe(&import.module) {
            return self.export(&import.module, &import.symbol);
        }
        self.imported_table(&import.module);
        self.host_gate(import).ok_or(End::Unsupported(Unsupported::TooManyImports))
    }

    /// import を互換層の関数の境界の入口へ結びつけ、そのアドレスを返す。入口が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きれば `None`
    /// - 後: 互換層の表にあればその関数、無ければ扱わない関数の入口 (同じ相手は同じ入口) のアドレス
    /// - 変える: self.core
    /// - 失敗: 変えうる self.core — 新しい入口を足した後で範囲を超えると分かる
    ///
    /// 篩型で絞らない: 整数を受け取らず、返す番地はどの値でも (結ぶだけ)
    #[flux_rs::spec(fn(&mut Self, &Import) -> Option<u32>)]
    fn host_gate(&mut self, import: &Import) -> Option<u32> {
        let target = match api::Dll::named(&import.module).and_then(|dll| api::find_symbol(dll, &import.symbol)) {
            Some(spec) => GateTarget::Api(spec),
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

    /// 既にある境界の入口 `target` のアドレス (作らない)。
    ///
    /// # 契約
    /// - 拒む: 入口が無いか境界の範囲を超えれば `None`
    /// - 後: `target` の入口のアドレス @test(sake::guests sse::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &GateTarget) -> Option<u32>)]
    fn gate_of(&self, target: &GateTarget) -> Option<u32> {
        gate_at(self.core.gates.iter().position(|gate| gate == target)?)
    }

    /// 境界の入口 `target` のアドレス (無ければ新しい入口を作る)。入口が尽きたら `None`。
    ///
    /// # 契約
    /// - 拒む: 入口が境界の範囲を超えれば `None`
    /// - 後: `target` の入口 (無ければ足す) のアドレス
    /// - 変える: self.core
    /// - 失敗: 変えうる self.core — 新しい入口を足した後で範囲を超えると分かる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, GateTarget) -> Option<u32>)]
    fn gate_address(&mut self, target: GateTarget) -> Option<u32> {
        if let Some(addr) = self.gate_of(&target) {
            return Some(addr);
        }
        self.core.gates.push(target);
        gate_at(self.core.gates.len().checked_sub(1)?)
    }

    /// 通知のスレッドの入口のアドレス (境界の入口 2)。
    ///
    /// # 契約
    /// - 後: 通知のスレッドの入口 (境界の入口 2) のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn() -> u32)]
    const fn wave_service_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(2))
    }

    /// 例外ハンドラからの復帰の入口のアドレス (境界の入口 4)。
    ///
    /// # 契約
    /// - 後: 境界の入口 4 のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn() -> u32)]
    const fn exception_return_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(4))
    }

    /// 入れ子の登録のハンドラの入口のアドレス (例外は境界の入口 5、巻き戻しは 6)。
    ///
    /// # 契約
    /// - 後: 例外の入れ子なら入口 5、巻き戻しの入れ子なら入口 6 のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(kernel32::seh::Nested) -> u32)]
    const fn nested_gate(nested: kernel32::seh::Nested) -> u32 {
        let index = match nested {
            kernel32::seh::Nested::Exception => 5,
            kernel32::seh::Nested::Unwind => 6,
        };
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(index))
    }

    /// スレッドの連なりの底の登録のハンドラの入口のアドレス (境界の入口 7)。
    ///
    /// # 契約
    /// - 後: 境界の入口 7 のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn() -> u32)]
    const fn bottom_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(7))
    }

    /// `addr` が入れ子の登録のハンドラの入口なら、その種類。
    ///
    /// # 契約
    /// - 拒む: なし
    /// - 後: 入口 5 なら例外、入口 6 なら巻き戻しの入れ子。他は `None`
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(u32) -> Option<kernel32::seh::Nested>)]
    fn nested_of(addr: u32) -> Option<kernel32::seh::Nested> {
        [kernel32::seh::Nested::Exception, kernel32::seh::Nested::Unwind].into_iter().find(|nested| Self::nested_gate(*nested) == addr)
    }

    /// 知らせの入口のアドレス (境界の入口 3)。
    ///
    /// # 契約
    /// - 後: 知らせの入口 (境界の入口 3) のアドレス
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn() -> u32)]
    const fn attach_gate() -> u32 {
        GATE_FIRST.wrapping_add(GATE_SLOT.wrapping_mul(3))
    }

}
