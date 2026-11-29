//! ゲストに見せるハンドルの表。ハンドルの数値と、内部の資源の対応を持つ。
//!
//! ハンドルの数値は 4 の倍数で、下位 2 ビットは無視する (Windows と同じ)。閉じた数値は
//! 再利用する。内部の ID の世代とは別の契約である。

use kome::ObjectId;

use crate::host::Stream;
use crate::svc::files::FileKey;

/// ゲストから見たハンドルの数値。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Handle(pub u32);

/// ハンドルが指すもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Object {
    /// コンソールの入力。
    ConsoleInput,
    /// コンソールの出力。
    ConsoleOutput(Stream),
    /// ファイル。
    File(FileKey),
    /// イベント。
    Event(ObjectId),
    /// スレッド (スレッド ID で引く)。
    Thread(u32),
    /// mutex。
    Mutex(super::mutex::MutexKey),
}

/// ハンドルの表。
#[derive(Debug, Default)]
pub struct Handles {
    slots: Vec<Option<Object>>,
    /// 空いている添字。後から空いたものを先に使う。
    free: Vec<usize>,
}

impl Handles {
    fn index(handle: Handle) -> Option<usize> {
        usize::try_from(handle.0 >> 2).ok()?.checked_sub(1)
    }

    /// 登録して、ハンドルの数値を返す。数値を表せなければ `None`。
    pub fn insert(&mut self, object: Object) -> Option<Handle> {
        let index = match self.free.pop() {
            Some(index) => index,
            None => {
                self.slots.push(None);
                self.slots.len().checked_sub(1)?
            }
        };
        let value = u32::try_from(index).ok()?.checked_add(1)?.checked_mul(4)?;
        *self.slots.get_mut(index)? = Some(object);
        Some(Handle(value))
    }

    /// ハンドルが指すもの。
    #[must_use]
    pub fn get(&self, handle: Handle) -> Option<Object> {
        self.slots.get(Handles::index(handle)?).copied().flatten()
    }

    /// ハンドルを閉じて、指していたものを返す。
    pub fn remove(&mut self, handle: Handle) -> Option<Object> {
        let index = Handles::index(handle)?;
        let object = self.slots.get_mut(index)?.take()?;
        self.free.push(index);
        Some(object)
    }

    /// 全てのハンドルを閉じる。
    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
    }

    /// 開いているハンドルの数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.slots.iter().flatten().count()
    }

    /// 一つも開いていないか。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
