//! 共有の資源のハンドルと錠。
//!
//! ハンドルはカーネルのハンドルの形 (下の 2 ビットが 2、上の 2 ビットが 1) で、渡した順に 4 ずつ進む
//! (guest/d3d11handle.golden の答えは形と、同じ資源なら同じ値であること)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;

/// 一つ目に渡すハンドル。
const FIRST: u32 = 0x4000_0002;

/// 渡したハンドルと相手。相手が消えても番号は使い直さない。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Handles<T> {
    /// 渡した順の相手。
    #[save(1)]
    targets: Vec<T>,
}

impl<T> Default for Handles<T> {
    fn default() -> Self {
        Handles { targets: Vec::new() }
    }
}

impl<T: Copy + PartialEq> Handles<T> {
    /// `target` のハンドル。初めての相手には次の番号を渡す。
    ///
    /// # 契約
    /// - 拒む: 番号が 32 ビットを超えるなら `None`
    /// - 後: 同じ相手には同じハンドル、違う相手には違うハンドル @test(a_handle_finds_its_target)
    pub fn give(&mut self, target: T) -> Option<u32> {
        let at = self.targets.iter().position(|known| *known == target).absent(Absent::NotFound, self.targets.len());
        let handle = u32::try_from(at).ok()?.checked_mul(4)?.checked_add(FIRST)?;
        if at == self.targets.len() {
            self.targets.push(target);
        }
        Some(handle)
    }

    /// ハンドル `handle` の相手。
    ///
    /// # 契約
    /// - 拒む: 渡したことのない値は `None`
    /// - 後: [`Handles::give`] の相手 @test(a_handle_finds_its_target)
    #[must_use]
    pub fn find(&self, handle: u32) -> Option<T> {
        let past = handle.checked_sub(FIRST)?;
        if past & 3 != 0 {
            return None;
        }
        self.targets.get(sake_num::host_len(past.wrapping_shr(2))).copied()
    }
}

/// 錠付きの共有の資源の錠。持ち主は資源の物一つで、返した鍵を持つ者が次に取る (guest/d3d11keyed.golden)。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
pub struct Mutex<T, W> {
    /// 持ち主。持ち主が消えても空かない。
    #[save(1)]
    holder: Option<T>,
    /// 最後に返した鍵。
    #[save(2)]
    key: u64,
    /// 待つ者。来た順。
    #[save(3)]
    waiting: Vec<Waiter<T, W>>,
}

/// 錠を待つ者。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub struct Waiter<T, W> {
    /// 起こす相手。
    #[save(1)]
    wake: W,
    /// 持ち主になる資源の物。
    #[save(2)]
    owner: T,
    /// 待つ鍵。
    #[save(3)]
    key: u64,
}

/// AcquireSync の答え。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Acquired {
    /// 取った。
    Taken,
    /// 自分がもう持っている。
    Again,
    /// 空いていないか、鍵が違う。
    Busy,
}

/// 32 bit の二語で渡る 64 bit の鍵。
#[derive(Debug, Clone, Copy)]
pub struct Key {
    /// 下の 32 ビット。
    pub low: u32,
    /// 上の 32 ビット。
    pub high: u32,
}

impl Key {
    /// 一つの値。
    ///
    /// # 契約
    /// - 後: 下の語が下の 32 ビット、上の語が上の 32 ビット @test(a_key_keeps_both_words)
    #[must_use]
    pub fn value(self) -> u64 {
        u64::from(self.high).wrapping_shl(32) | u64::from(self.low)
    }
}

/// 持っていない者が返した。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotHeld;

impl<T, W> Default for Mutex<T, W> {
    fn default() -> Self {
        Mutex { holder: None, key: 0, waiting: Vec::new() }
    }
}

impl<T: Copy + PartialEq, W: Copy + PartialEq> Mutex<T, W> {
    /// `owner` が持っているか。
    #[must_use]
    pub fn holds(&self, owner: T) -> bool {
        self.holder == Some(owner)
    }

    /// `owner` が鍵 `key` で取る。
    ///
    /// # 契約
    /// - 後: 空いていて `key` が返した鍵 (始めは 0) なら持ち主になる @test(a_mutex_has_one_holder)
    pub fn acquire(&mut self, owner: T, key: u64) -> Acquired {
        if self.holds(owner) {
            Acquired::Again
        } else if self.holder.is_none() && self.key == key {
            self.holder = Some(owner);
            Acquired::Taken
        } else {
            Acquired::Busy
        }
    }

    /// `owner` が鍵 `key` を残して返す。同じ鍵を待つ初めの者が持ち主になり、起こす相手を返す。
    ///
    /// # 契約
    /// - 拒む: 持っていなければ [`NotHeld`]
    /// - 後: 持ち主は鍵の合う初めの待つ者か、無し @test(a_mutex_has_one_holder)
    ///
    /// # Errors
    /// 持っていない者が返した。
    pub fn release(&mut self, owner: T, key: u64) -> Result<Option<W>, NotHeld> {
        if !self.holds(owner) {
            return Err(NotHeld);
        }
        self.key = key;
        self.holder = None;
        let Some(at) = self.waiting.iter().position(|waiter| waiter.key == key) else {
            return Ok(None);
        };
        let next = self.waiting.remove(at);
        self.holder = Some(next.owner);
        Ok(Some(next.wake))
    }

    /// `wake` を待つ者に加える。
    pub fn wait(&mut self, wake: W, owner: T, key: u64) {
        self.waiting.push(Waiter { wake, owner, key });
    }

    /// `wake` を待つ者から除く。待っていたら真 (持ち主に選ばれた者は待っていない)。
    ///
    /// # 契約
    /// - 後: `wake` は待つ者に無い @test(a_mutex_has_one_holder)
    pub fn forget(&mut self, wake: W) -> bool {
        let before = self.waiting.len();
        self.waiting.retain(|waiter| waiter.wake != wake);
        before != self.waiting.len()
    }
}

#[cfg(test)]
mod tests;
