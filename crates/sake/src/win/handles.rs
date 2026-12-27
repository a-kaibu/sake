//! ゲストに見せるハンドルの表。ハンドルの数値と、内部の資源の対応を持つ。
//!
//! ハンドルの数値は 4 の倍数で、下位 2 ビットは無視する (Windows と同じ)。閉じた数値は
//! 再利用する。内部の ID の世代とは別の契約である。

pub mod key;

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake_ordered::BTreeSet;

use kome::ObjectId;

use crate::host::Stream;
use crate::svc::files::FileKey;
use crate::win::kernel32::mutex::MutexKey;
use crate::win::kernel32::rights::Rights;

/// ゲストから見たハンドルの数値。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Handle(pub u32);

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
    Pipe(#[save(1)] super::kernel32::pipe::EndKey),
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
    /// 待つ合図で [`super::kernel32::waitable::Waitables`] を引く。
    #[save(11)]
    Timer(#[save(1)] Signal),
    /// ディレクトリの変化の通知 (FindFirstChangeNotificationA)。
    #[save(12)]
    Change(#[save(1)] super::kernel32::notify::ChangeWatch),
    /// 作った子のプロセス (`CreateProcessA` の PROCESS_INFORMATION)。
    #[save(13)]
    ChildProcess(#[save(1)] super::kernel32::child::ChildProcess),
    /// 作った子のプロセスの最初のスレッド (`CreateProcessA` の PROCESS_INFORMATION)。
    #[save(14)]
    ChildThread(#[save(1)] super::kernel32::child::ChildThread),
    /// 自分のプロセスのトークンか、それを複製したなりすましのトークン (権利と種類)。
    #[save(15)]
    Token(#[save(1)] sake_advapi32_core::token::Rights, #[save(2, absent = sake_advapi32_core::token::Kind::Primary)] sake_advapi32_core::token::Kind),
    /// 写像 (CreateFileMappingA) と、ハンドルが許す見え方。
    #[save(16)]
    Section(#[save(1)] super::kernel32::mapping::SectionKey, #[save(2)] super::kernel32::mapping::SectionRights),
    /// 完了ポート (CreateIoCompletionPort)。
    #[save(17)]
    Port(#[save(1)] super::kernel32::ports::PortKey),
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
    Snapshot(#[save(1)] sake_kernel32_core::process::toolhelp::SnapshotKey),
    /// 開いたディレクトリ。
    #[save(22)]
    Directory(#[save(1)] FileKey),
}

impl super::Core {
    /// ハンドル `handle` のイベントの、kome のオブジェクト。
    ///
    /// # 契約
    /// - 拒む: イベントのハンドルでなければ `None`
    /// - 後: イベントを立てる kome のオブジェクト @test(sake::dsound dsound::the_dsound_scenario_matches_windows)
    #[must_use]
    pub fn event(&self, handle: u32) -> Option<ObjectId> {
        match self.handles.get(Handle(handle)) {
            Some(Object::Event(event)) => Some(event.object),
            _ => None,
        }
    }
}

/// ハンドルの表の一つの枠の大きさの上限 (バイト)。プロセスごとに枠を並べて持つので、一つの種類の欄が増えると全ての枠が大きくなり、
/// 確保が増える (変化の通知の 32 バイトの欄が最も大きい)。欄を足すときはこの大きさに収める。
const SLOT_BYTES: usize = 40;
const _: () = assert!(core::mem::size_of::<Option<Object>>() <= SLOT_BYTES, "ハンドルの表の枠が大きすぎる (種類の欄を小さくする)");

/// ハンドルの表。
#[derive(Debug, Default, Save)]
pub struct Handles {
    #[save(1)]
    slots: Vec<Option<Object>>,
    /// 空いている添字。後から空いたものを先に使う。
    #[save(2)]
    free: Vec<usize>,
    /// 継承の印を付けた添字。
    #[save(3)]
    inherited: BTreeSet<usize>,
    /// 最後のハンドルを閉じたソケット。呼び出しの終わりに通信の表へ知らせて空にする。
    #[save(skip = Vec::new())]
    dropped: Vec<SocketKey>,
}

impl Handles {
    /// 数値の下位 2 ビットを除いた 4 の単位から 1 を引いた添字。
    fn index(handle: Handle) -> Option<usize> {
        usize::try_from(handle.0 >> 2).ok()?.checked_sub(1)
    }

    /// `wanted` の当たるもののハンドルがあるか。
    ///
    /// # 契約
    /// - 後: `wanted` の当たるもののハンドルが開いていれば真 @test(sake::guests timershare::the_default_host_matches_windows)
    pub(in crate::win) fn holds(&self, wanted: impl Fn(&Object) -> bool) -> bool {
        self.slots.iter().flatten().any(wanted)
    }

    /// 登録して、ハンドルの数値を返す。数値を表せなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 数値を表せなければ `None` で何も変えない
    /// - 後: 後から空いた添字を先に使って `object` を登録し、その 4 の倍数の数値を返す @test(handles_follow_the_map_model)
    /// - 変える: self.free, self.slots
    /// - 失敗: 何も変えない @test(handles_follow_the_map_model)
    pub fn insert(&mut self, object: Object) -> Option<Handle> {
        // 数値と置く欄を先に確かめ、表せなければ何も変えない。
        let reused = self.free.last().copied();
        let index = reused.absent(Absent::Omitted, self.slots.len());
        let value = u32::try_from(index).ok()?.checked_add(1)?.checked_mul(4)?;
        match reused {
            Some(index) => {
                let slot = self.slots.get_mut(index)?;
                *slot = Some(object);
                self.free.pop();
            }
            None => self.slots.push(Some(object)),
        }
        Some(Handle(value))
    }

    /// ハンドルが指すもの。
    ///
    /// # 契約
    /// - 拒む: 開いていない数値なら `None`
    /// - 後: 数値 (下位 2 ビットは無視) が指すもの @test(handles_follow_the_map_model)
    #[must_use]
    pub fn get(&self, handle: Handle) -> Option<Object> {
        self.slots.get(Handles::index(handle)?).copied().flatten()
    }

    /// 子のプロセスに継ぐ表: 継承の印のある欄と、`also` の欄だけを、同じ数値で持つ。
    ///
    /// # 契約
    /// - 拒む: 開いていない数値の `also` は持たない
    /// - 後: 継承の印のある欄と `also` の欄を同じ添字に持ち (継承の印はそのまま)、他の欄は空き @test(sake::guests childpipe::the_default_host_matches_windows)
    pub(in crate::win) fn handed_down(&self, also: &[Handle]) -> Handles {
        let mut table = Handles::default();
        for (index, slot) in self.slots.iter().enumerate() {
            let kept = self.inherited.contains(&index) || also.iter().any(|&handle| Handles::index(handle) == Some(index));
            table.slots.push(slot.filter(|_| kept));
        }
        for (index, slot) in table.slots.iter().enumerate().rev() {
            if slot.is_none() {
                table.free.push(index);
            }
        }
        table.inherited.clone_from(&self.inherited);
        table
    }

    /// 開いているハンドルの指すもの。
    pub(in crate::win) fn objects(&self) -> Vec<Object> {
        let mut objects = Vec::new();
        for &slot in &self.slots {
            if let Some(object) = slot {
                objects.push(object);
            }
        }
        objects
    }

    /// 開いているハンドルの継承の印を `inherit` にする。
    ///
    /// # 契約
    /// - 後: 開いていれば継承の印を `inherit` にする。開いていない数値は何もしない @test(handles_follow_the_map_model)
    /// - 変える: self.inherited
    pub fn set_inherited(&mut self, handle: Handle, inherit: bool) {
        let Some(index) = Handles::index(handle).filter(|_| self.get(handle).is_some()) else { return };
        if inherit {
            self.inherited.insert(index);
        } else {
            self.inherited.remove(&index);
        }
    }

    /// 開いているハンドルの継承の印。
    ///
    /// # 契約
    /// - 拒む: 開いていない数値なら `None`
    /// - 後: [`Handles::set_inherited`] で最後に付けた印 (付けていなければ偽) @test(handles_follow_the_map_model)
    #[must_use]
    pub fn inherited(&self, handle: Handle) -> Option<bool> {
        self.get(handle)?;
        Some(self.inherited.contains(&Handles::index(handle)?))
    }

    /// ハンドルを閉じて、指していたものを返す。
    ///
    /// # 契約
    /// - 拒む: 開いていない数値なら `None` で何も変えない
    /// - 後: ハンドルを閉じ、継承の印を外し、その添字を空きに足して、指していたものを返す @test(handles_follow_the_map_model)
    /// - 変える: self.free, self.inherited, self.slots
    /// - 失敗: 何も変えない @test(handles_follow_the_map_model)
    pub fn remove(&mut self, handle: Handle) -> Option<Object> {
        let index = Handles::index(handle)?;
        // 開いていることを先に確かめ、閉じた数値なら何も変えない。
        let object = self.slots.get(index).copied().flatten()?;
        if let Some(slot) = self.slots.get_mut(index) {
            *slot = None;
            self.free.push(index);
            self.inherited.remove(&index);
        }
        if let Object::Socket(key) = object
            && !self.holds(|other| matches!(other, Object::Socket(rest) if *rest == key))
        {
            self.dropped.push(key);
        }
        Some(object)
    }

    /// 前に呼んでから、最後のハンドルを閉じたソケット。
    ///
    /// # 契約
    /// - 後: 同じソケットは二度返さない @test(sake::guests winbind::the_default_host_matches_windows)
    /// - 変える: self.dropped
    pub(in crate::win) fn take_dropped(&mut self) -> Vec<SocketKey> {
        core::mem::take(&mut self.dropped)
    }

    /// 欄の数 (閉じた欄も数える)。[`Handles::slot`] で添字の順に読む (確保せずに全てを回すため)。
    ///
    /// # 契約
    /// - 後: 欄の数 @test(handles_follow_the_map_model)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[must_use]
    pub const fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// 添字 `index` の欄が開いていれば、その指すもの。
    ///
    /// # 契約
    /// - 拒む: 閉じた欄か範囲の外なら `None` @test(handles_follow_the_map_model)
    /// - 後: 開いている欄の中身 @test(handles_follow_the_map_model)
    ///
    /// 篩型で絞らない: 添字はどの値でも (範囲の外は `None`)
    #[must_use]
    pub fn slot(&self, index: usize) -> Option<Object> {
        self.slots.get(index).copied().flatten()
    }

    /// 全てのハンドルを閉じる。
    ///
    /// # 契約
    /// - 後: 全てのハンドルを閉じ、空きも忘れる (次の数値は 4 から) @test(handles_follow_the_map_model)
    /// - 変える: self.free, self.inherited, self.slots
    pub fn clear(&mut self) {
        self.slots.clear();
        self.inherited.clear();
        self.free.clear();
    }

    /// 開いているハンドルの数。
    ///
    /// # 契約
    /// - 後: 開いているハンドルの数 @test(handles_follow_the_map_model)
    #[must_use]
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// 一つも開いていないか。
    ///
    /// # 契約
    /// - 後: 一つも開いていないか @test(handles_follow_the_map_model)
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
