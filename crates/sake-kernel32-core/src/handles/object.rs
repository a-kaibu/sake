//! ハンドルが指すもの。

use kome::ObjectId;
use sake_core::host::Stream;
use sake_save::Save;

use super::key;
use super::keys::{ChangeWatch, ChildProcess, ChildThread, FileKey, PortKey, SectionRights};
use super::rights::Rights;
use super::token;
use crate::sync::{EndKey, MutexKey, SectionKey};

/// スレッドのハンドルが指すスレッドと、ハンドルの権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ThreadRef {
    /// スレッド ID。
    #[save(1)]
    pub id: u32,
    /// 開いたときに得た権利 (THREAD_*)。
    #[save(2)]
    pub access: u32,
}

impl ThreadRef {
    /// 全ての権利 (THREAD_ALL_ACCESS)。作った者のハンドルが持つ。
    pub const ALL_ACCESS: u32 = 0x001F_FFFF;
}

/// イベント・セマフォ・待機可能タイマのハンドルが待つ合図と、ハンドルの権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Signal {
    /// 合図。
    #[save(1)]
    pub object: ObjectId,
    /// 作るか開いたときに得た権利。
    #[save(2)]
    pub rights: Rights,
}

/// mutex のハンドルが指す mutex と、ハンドルの権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct MutexRef {
    /// mutex。
    #[save(1)]
    pub key: MutexKey,
    /// 作るか開いたときに得た権利。
    #[save(2)]
    pub rights: Rights,
}

/// ソケットの通し番号 (ハンドルの番号は使い回すので、別の番号で引く)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct SocketKey(pub u32);

/// ハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Object {
    /// NUL の装置 (中身を渡されない標準入力)。
    #[save(1)]
    Null,
    /// コンソールの出力。
    #[save(2)]
    ConsoleOutput(#[save(1)] Stream),
    /// 名前の無いパイプの端 (CreatePipe と、中身を渡された標準入力)。
    #[save(3)]
    Pipe(#[save(1)] EndKey),
    /// ファイル。
    #[save(4)]
    File(#[save(1)] FileKey),
    /// イベント。
    #[save(5)]
    Event(#[save(1)] Signal),
    /// スレッド (スレッド ID で引く) と、ハンドルの権利。
    #[save(6)]
    Thread(#[save(1)] ThreadRef),
    /// mutex。
    #[save(7)]
    Mutex(#[save(1)] MutexRef),
    /// セマフォ (数が残りの数の kome の合図)。
    #[save(8)]
    Semaphore(#[save(1)] Signal),
    /// レジストリのキー。
    #[save(9)]
    Key(#[save(1)] key::KeyId, #[save(2)] key::KeyRights),
    /// 自分のプロセス (`OpenProcess` で開いた。中身は求めた権利)。
    #[save(10)]
    Process(#[save(1)] u32),
    /// 待機可能タイマ。
    /// 待つ合図で 待機可能タイマの表 を引く。
    #[save(11)]
    Timer(#[save(1)] Signal),
    /// ディレクトリの変化の通知 (FindFirstChangeNotificationA)。
    #[save(12)]
    Change(#[save(1)] ChangeWatch),
    /// 作った子のプロセス (`CreateProcessA` の PROCESS_INFORMATION)。
    #[save(13)]
    ChildProcess(#[save(1)] ChildProcess),
    /// 作った子のプロセスの最初のスレッド (`CreateProcessA` の PROCESS_INFORMATION)。
    #[save(14)]
    ChildThread(#[save(1)] ChildThread),
    /// 自分のプロセスのトークンか、それを複製したなりすましのトークン (権利と種類)。
    #[save(15)]
    Token(#[save(1)] token::Rights, #[save(2, absent = token::Kind::Primary)] token::Kind),
    /// 写像 (CreateFileMappingA) と、ハンドルが許す見え方。
    #[save(16)]
    Section(#[save(1)] SectionKey, #[save(2)] SectionRights),
    /// 完了ポート (CreateIoCompletionPort)。
    #[save(17)]
    Port(#[save(1)] PortKey),
    /// スレッドのデスクトップ (`GetThreadDesktop`)。
    #[save(18)]
    Desktop,
    /// プロセスのウィンドウステーション (`GetProcessWindowStation`)。
    #[save(19)]
    Station,
    /// ソケット (`socket`)。
    #[save(20)]
    Socket(#[save(1)] SocketKey),
    /// プロセスの一覧の写し (CreateToolhelp32Snapshot)。
    #[save(21)]
    Snapshot(#[save(1)] crate::process::toolhelp::SnapshotKey),
    /// 開いたディレクトリ。
    #[save(22)]
    Directory(#[save(1)] FileKey),
}

/// ハンドルの表の一つの枠の大きさの上限 (バイト)。プロセスごとに枠を並べて持つので、一つの種類の欄が増えると全ての枠が大きくなり、
/// 確保が増える (変化の通知の 32 バイトの欄が最も大きい)。欄を足すときはこの大きさに収める。
const SLOT_BYTES: usize = 40;
const _: () = assert!(core::mem::size_of::<Option<Object>>() <= SLOT_BYTES, "ハンドルの表の枠が大きすぎる (種類の欄を小さくする)");
