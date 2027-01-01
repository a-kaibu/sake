//! 世界の中のファイルの置き場所: 台本の回の書き換えが、空きの不足か失敗になる。

use std::ops::Range;
use std::cell::RefCell;
use std::rc::Rc;

use sake_files::store::{ContentId, Side, Space, Store, StoreError};

/// 何回目の書き換え (作る、読む、書く、長さを変える、取っておく、穴を開ける、捨てる) を失敗させるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StoreFault {
    /// 何回目か (0 から。[`Arm::arm`] の後で数える)。
    pub nth: u32,
    /// 返す失敗。
    pub error: StoreError,
}

#[derive(Debug, Default)]
struct Acting {
    faults: Vec<StoreFault>,
    armed: bool,
    seen: u32,
}

/// 置き場所の台本を働かせる手元。始めのファイルを置いた後で [`Arm::arm`] する。
#[derive(Clone, Debug)]
pub struct Arm(Rc<RefCell<Acting>>);

impl Arm {
    /// これからの書き換えを数えて、台本の回を失敗させる。
    pub fn arm(&self) {
        self.0.borrow_mut().armed = true;
    }
}

/// 置き場所 `S` を、台本の通りに失敗させるもの。等しさは中身だけを比べる。
#[derive(Clone, Debug)]
pub struct Faulty<S> {
    inner: S,
    acting: Arm,
}

impl<S: PartialEq> PartialEq for Faulty<S> {
    fn eq(&self, other: &Faulty<S>) -> bool {
        self.inner == other.inner
    }
}

impl<S: Eq> Eq for Faulty<S> {}

impl<S> Faulty<S> {
    pub(crate) fn new(inner: S, faults: Vec<StoreFault>) -> (Faulty<S>, Arm) {
        let acting = Arm(Rc::new(RefCell::new(Acting { faults, ..Acting::default() })));
        (Faulty { inner, acting: acting.clone() }, acting)
    }

    /// 書き換えを一回数え、台本の回なら失敗。
    fn change(&self) -> Result<(), StoreError> {
        let mut acting = self.acting.0.borrow_mut();
        if !acting.armed {
            return Ok(());
        }
        let nth = acting.seen;
        acting.seen = nth.saturating_add(1);
        acting.faults.iter().find(|fault| fault.nth == nth).map_or(Ok(()), |fault| Err(fault.error))
    }
}

impl<S: Store> Store for Faulty<S> {
    fn create(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.change()?;
        self.inner.create(file)
    }

    fn size(&self, file: ContentId) -> Result<u64, StoreError> {
        self.inner.size(file)
    }

    fn read(&mut self, file: ContentId, at: u64, out: &mut [u8]) -> Result<usize, StoreError> {
        self.change()?;
        self.inner.read(file, at, out)
    }

    fn write(&mut self, file: ContentId, at: u64, data: &[u8]) -> Result<(), StoreError> {
        self.change()?;
        self.inner.write(file, at, data)
    }

    fn resize(&mut self, file: ContentId, size: u64) -> Result<(), StoreError> {
        self.change()?;
        self.inner.resize(file, size)
    }

    fn reserve(&mut self, file: ContentId, span: Range<u64>, grow: bool) -> Result<(), StoreError> {
        self.change()?;
        self.inner.reserve(file, span, grow)
    }

    fn punch(&mut self, file: ContentId, span: Range<u64>) -> Result<(), StoreError> {
        self.change()?;
        self.inner.punch(file, span)
    }

    fn held(&self, file: ContentId) -> Result<u64, StoreError> {
        self.inner.held(file)
    }

    fn next(&self, file: ContentId, at: u64, side: Side) -> Result<Option<u64>, StoreError> {
        self.inner.next(file, at, side)
    }

    fn space(&self) -> Space {
        self.inner.space()
    }

    fn remove(&mut self, file: ContentId) -> Result<(), StoreError> {
        self.change()?;
        self.inner.remove(file)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sake_files::store::InMemory;

    #[test]
    fn only_the_named_change_after_arming_fails() {
        let (mut store, arm) = Faulty::new(InMemory::new(1 << 16), vec![StoreFault { nth: 1, error: StoreError::Full }]);
        assert_eq!(store.create(ContentId::new(1)), Ok(()));
        arm.arm();
        assert_eq!(store.write(ContentId::new(1), 0, b"a"), Ok(()));
        assert_eq!(store.write(ContentId::new(1), 1, b"b"), Err(StoreError::Full));
        assert_eq!(store.write(ContentId::new(1), 1, b"b"), Ok(()));
        assert_eq!(store.size(ContentId::new(1)), Ok(2));
    }
}
