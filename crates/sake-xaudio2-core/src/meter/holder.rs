//! 音量計の参照の数、ロックと測った値の保持。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use super::*;

/// 音量メーターの COM のオブジェクトの状態。
#[derive(Debug, Save)]
pub struct Meter {
    /// 参照の数。
    #[save(1)]
    pub(super) refs: u32,
    /// lock した形。
    #[save(2)]
    pub(super) locked: Option<Locked>,
    /// 最後の拍の値。
    #[save(3)]
    pub(super) levels: Vec<Level>,
}

/// GetParameters が値を渡せない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unreadable {
    /// lock していない (実機は落ちる)。
    Unlocked,
    /// lock したより多いチャンネルを尋ねた (実機は初期化していないメモリを返す)。
    TooMany,
}

impl Default for Meter {
    fn default() -> Meter {
        Meter::new()
    }
}

impl Meter {
    /// 作ったばかりのオブジェクト (参照の数は 1)。
    #[must_use]
    pub const fn new() -> Meter {
        Meter { refs: 1, locked: None, levels: Vec::new() }
    }

    /// AddRef。
    ///
    /// # 契約
    /// - 後: 増えた参照の数 @test(references_count_up_and_down)
    pub const fn add_ref(&mut self) -> u32 {
        self.refs = self.refs.saturating_add(1);
        self.refs
    }

    /// Release。
    ///
    /// # 契約
    /// - 後: 減った参照の数。0 なら片付ける @test(references_count_up_and_down)
    pub const fn release(&mut self) -> u32 {
        self.refs = self.refs.saturating_sub(1);
        self.refs
    }

    /// lock した形。
    #[must_use]
    pub const fn locked(&self) -> Option<Locked> {
        self.locked
    }

    /// LockForProcess。
    ///
    /// # 契約
    /// - 後: 値は 0 になる @test(a_locked_meter_starts_at_zero)
    pub fn lock(&mut self, locked: Locked) {
        self.locked = Some(locked);
        self.reset();
    }

    /// UnlockForProcess。
    pub fn unlock(&mut self) {
        self.locked = None;
        self.levels.clear();
    }

    /// Reset。
    ///
    /// # 契約
    /// - 後: 値は 0 になる @test(a_locked_meter_starts_at_zero)
    pub fn reset(&mut self) {
        let width = self.locked.map(|locked| usize::from(locked.channels));
        self.levels = vec![Level::default(); width.absent(Absent::Unset, 0)];
    }

    /// Process。`samples` が `None` (無音の旗か無効) なら値は 0。
    ///
    /// # 契約
    /// - 後: lock していなければ何もしない @test(a_locked_meter_starts_at_zero)
    pub fn process(&mut self, samples: Option<&[u8]>) {
        match (self.locked, samples) {
            (Some(locked), Some(samples)) => self.levels = measure(samples, locked),
            (Some(_), None) | (None, _) => self.reset(),
        }
    }

    /// `count` チャンネルの値。
    ///
    /// # 契約
    /// - 拒む: lock していないか、lock したより多いチャンネルなら [`Unreadable`]
    /// - 後: 先頭から `count` 個 @test(more_channels_than_locked_are_refused)
    pub fn levels(&self, count: u32) -> Result<&[Level], Unreadable> {
        if self.locked.is_none() {
            return Err(Unreadable::Unlocked);
        }
        match usize::try_from(count).ok().and_then(|count| self.levels.get(..count)) {
            Some(levels) => Ok(levels),
            None => Err(Unreadable::TooMany),
        }
    }
}
