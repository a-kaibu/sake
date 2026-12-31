//! ゲストに見せるハンドルの表。ハンドルの数値と、内部の資源の対応を持つ。
//!
//! ハンドルの数値は 4 の倍数で、下位 2 ビットは無視する (Windows と同じ)。閉じた数値は
//! 再利用する。内部の ID の世代とは別の契約である。

pub mod key;
pub mod information;
pub mod keys;
mod object;
pub mod rights;
pub mod standard;
#[cfg(test)]
mod tests;
pub mod token;

pub use self::keys::{ChangeWatch, ChildProcess, ChildThread, FileKey, PortKey, SectionRights, WatchKey};
pub use self::object::{MutexRef, NetOwner, Object, SharedRef, Signal, SocketKey, ThreadRef};
pub use crate::sync::EndKey;
pub use sake_winapi::args::Handle;

/// スレッドの番号を知る状態。
pub trait ThreadIds {
    /// このプロセスの番号 `id` の生きているスレッド。
    fn thread_with_id(&self, id: u32) -> Option<kome::ThreadId>;
}

/// 呼んだプロセスのハンドルの表と、生きているスレッド。
pub trait Session {
    /// ハンドルの表。
    fn handles(&mut self) -> &mut Handles;

    /// スレッド ID が `id` の生きているスレッドがあるか。
    fn has_thread(&self, id: u32) -> bool;
}

use sake_num::{Absent, OrAbsent as _};
use sake_ordered::BTreeSet;
use sake_save::Save;

use crate::counts::Numbered;

/// ハンドルの表。
#[derive(Debug, Default, Save)]
pub struct Handles {
    slots: Vec<Option<Object>>,
    /// 空いている添字。後から空いたものを先に使う。
    free: Vec<usize>,
    /// 継承の印を付けた添字。
    inherited: BTreeSet<usize>,
    /// 最後のハンドルを閉じたソケット。呼び出しの終わりに通信の表へ知らせて空にする。
    #[save(skip = Vec::new())]
    dropped: Vec<SocketKey>,
}

impl Handles {
    /// 数値の下位 2 ビットを除いた 4 の単位から 1 を引いた添字。
    fn index(handle: Handle) -> Option<usize> {
        usize::try_from(Numbered(handle.0).index()?).ok()
    }

    /// `wanted` の当たるもののハンドルがあるか。
    ///
    /// # 契約
    /// - 後: `wanted` の当たるもののハンドルが開いていれば真 @test(sake::guests timershare::the_default_host_matches_windows)
    pub fn holds(&self, wanted: impl Fn(&Object) -> bool) -> bool {
        self.slots.iter().flatten().any(wanted)
    }

    /// 登録して、ハンドルの数値を返す。数値を表せなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 数値を表せなければ `None` で何も変えない
    /// - 後: 後から空いた添字を先に使って `object` を登録し、その 4 の倍数の数値を返す @test(handles_follow_the_map_model)
    /// - 失敗: 何も変えない @test(handles_follow_the_map_model)
    pub fn insert(&mut self, object: Object) -> Option<Handle> {
        // 数値と置く欄を先に確かめ、表せなければ何も変えない。
        let reused = self.free.last().copied();
        let index = reused.absent(Absent::Omitted, self.slots.len());
        let value = Numbered::of_index(u32::try_from(index).ok()?)?;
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
    /// - 後: 継承の印のある欄と `also` の欄を同じ添字に持ち (継承の印はそのまま)、他の欄は空き @test(handles_follow_the_map_model) @test(sake::guests childpipe::the_default_host_matches_windows)
    #[must_use]
    pub fn handed_down(&self, also: &[Handle]) -> Handles {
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
    #[must_use]
    pub fn objects(&self) -> Vec<Object> {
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
    pub fn take_dropped(&mut self) -> Vec<SocketKey> {
        core::mem::take(&mut self.dropped)
    }

    /// 欄の数 (閉じた欄も数える)。[`Handles::slot`] で添字の順に読む (確保せずに全てを回すため)。
    ///
    /// # 契約
    /// - 後: 欄の数 @test(handles_follow_the_map_model)
    #[must_use]
    pub const fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// 添字 `index` の欄が開いていれば、その指すもの。
    ///
    /// # 契約
    /// - 拒む: 閉じた欄か範囲の外なら `None` @test(handles_follow_the_map_model)
    /// - 後: 開いている欄の中身 @test(handles_follow_the_map_model)
    #[must_use]
    pub fn slot(&self, index: usize) -> Option<Object> {
        self.slots.get(index).copied().flatten()
    }

    /// 全てのハンドルを閉じる。
    ///
    /// # 契約
    /// - 後: 全てのハンドルを閉じ、空きも忘れる (次の数値は 4 から) @test(handles_follow_the_map_model)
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
