//! ハンドルが指すもの。

use kome::ObjectId;
use sake_core::host::Stream;
use kome::ProcessId;
use sake_save::Save;

use super::key;
use super::keys::{ChangeWatch, ChildProcess, ChildThread, FileKey, PortKey, SectionRights};
use super::rights::Rights;
use super::token;
use crate::sync::Shared;
use crate::sync::{EndKey, MutexKey, SectionKey, ShareKey};

/// スレッドのハンドルが指すスレッドと、ハンドルの権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct ThreadRef {
    /// スレッド ID。
    pub id: u32,
    /// 開いたときに得た権利 (THREAD_*)。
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
    pub object: ObjectId,
    /// 作るか開いたときに得た権利。
    pub rights: Rights,
}

/// mutex のハンドルが指す mutex と、ハンドルの権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct MutexRef {
    /// mutex。
    pub key: MutexKey,
    /// 作るか開いたときに得た権利。
    pub rights: Rights,
}

/// NT ハンドルで共有する資源のハンドルが指すものと、ハンドルの権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct SharedRef {
    /// 共有の資源。
    pub key: ShareKey,
    /// ハンドルの権利 (DXGI_SHARED_RESOURCE_READ・WRITE と総称の権利)。
    pub access: u32,
}

/// ソケットの通し番号 (ハンドルの番号は使い回すので、別の番号で引く)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Save)]
pub struct SocketKey(pub u32);

/// 通信の表のソケットの持ち主。ゲストのソケットと、DLL が内で使う接続は、番号が同じでも別である。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum NetOwner {
    /// ゲストが開いたソケット。
    Guest(ProcessId, SocketKey),
    /// wininet の接続。
    Internet(ProcessId, u32),
}

impl NetOwner {
    /// 持っているプロセス。
    #[must_use]
    pub const fn process(self) -> ProcessId {
        match self {
            Self::Guest(process, _) | Self::Internet(process, _) => process,
        }
    }
}

/// ハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Object {
    /// NUL の装置 (中身を渡されない標準入力)。
    Null,
    /// コンソールの出力。
    ConsoleOutput(Stream),
    /// 名前の無いパイプの端 (CreatePipe と、中身を渡された標準入力)。
    Pipe(EndKey),
    /// ファイル。
    File(FileKey),
    /// イベント。
    Event(Signal),
    /// スレッド (スレッド ID で引く) と、ハンドルの権利。
    Thread(ThreadRef),
    /// mutex。
    Mutex(MutexRef),
    /// セマフォ (数が残りの数の kome の合図)。
    Semaphore(Signal),
    /// レジストリのキー。
    Key(key::KeyId, key::KeyRights),
    /// 自分のプロセス (`OpenProcess` で開いた。中身は求めた権利)。
    Process(u32),
    /// 待機可能タイマ。
    /// 待つ合図で 待機可能タイマの表 を引く。
    Timer(Signal),
    /// ディレクトリの変化の通知 (FindFirstChangeNotificationA)。
    Change(ChangeWatch),
    /// 作った子のプロセス (`CreateProcessA` の PROCESS_INFORMATION)。
    ChildProcess(ChildProcess),
    /// 作った子のプロセスの最初のスレッド (`CreateProcessA` の PROCESS_INFORMATION)。
    ChildThread(ChildThread),
    /// 自分のプロセスのトークンか、それを複製したなりすましのトークン (権利と種類)。
    Token(token::Rights, token::Kind),
    /// 写像 (CreateFileMappingA) と、ハンドルが許す見え方。
    Section(SectionKey, SectionRights),
    /// 完了ポート (CreateIoCompletionPort)。
    Port(PortKey),
    /// スレッドのデスクトップ (`GetThreadDesktop`)。
    Desktop,
    /// プロセスのウィンドウステーション (`GetProcessWindowStation`)。
    Station,
    /// ソケット (`socket`)。
    Socket(SocketKey),
    /// プロセスの一覧の写し (CreateToolhelp32Snapshot)。
    Snapshot(crate::process::toolhelp::SnapshotKey),
    /// 開いたディレクトリ。
    Directory(FileKey),
    /// NT ハンドルで共有する資源 (IDXGIResource1::CreateSharedHandle)。
    Shared(SharedRef),
}

/// ハンドルの表の一つの枠の大きさの上限 (バイト)。プロセスごとに枠を並べて持つので、一つの種類の欄が増えると全ての枠が大きくなり、
/// 確保が増える (変化の通知の 32 バイトの欄が最も大きい)。欄を足すときはこの大きさに収める。
const SLOT_BYTES: usize = 40;
const _: () = assert!(core::mem::size_of::<Option<Object>>() <= SLOT_BYTES, "ハンドルの表の枠が大きすぎる (種類の欄を小さくする)");

impl Object {
    /// システム全体の名前空間に数えたもの。
    ///
    /// # 契約
    /// - 拒む: 名前空間に数えないものは `None` @kani(objects_counted)
    /// - 後: イベント・セマフォ・mutex・待機可能タイマ・写像はその名前空間の項目 @kani(objects_counted) @test(sake::guests childproc::the_default_host_matches_windows)
    #[must_use]
    pub const fn counted(&self) -> Option<Shared> {
        match *self {
            Object::Event(event) => Some(Shared::Event(event.object)),
            Object::Semaphore(semaphore) => Some(Shared::Semaphore(semaphore.object)),
            Object::Timer(timer) => Some(Shared::Timer(timer.object)),
            Object::Mutex(mutex) => Some(Shared::Mutex(mutex.key)),
            Object::Section(key, _) => Some(Shared::Section(key)),
            Object::Shared(shared) => Some(Shared::Resource(shared.key)),
            Object::Null
            | Object::Pipe(_)
            | Object::ConsoleOutput(_)
            | Object::File(_)
            | Object::Thread(_)
            | Object::Key(..)
            | Object::Desktop
            | Object::Station
            | Object::Process(_)
            | Object::Change(_) | Object::Port(_)
            | Object::ChildProcess(_)
            | Object::ChildThread(_)
            | Object::Token(..)
            | Object::Socket(_)
            | Object::Snapshot(_) | Object::Directory(_) => None,
        }
    }
}

#[cfg(kani)]
mod proofs;
