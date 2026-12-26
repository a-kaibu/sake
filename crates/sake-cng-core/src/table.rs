//! 公開鍵の提供者と鍵のハンドルの表。提供者のハンドルは乱数の提供者と同じ所 (`sake_advapi32_core::bcrypt::Providers`)
//! が渡し、ここはそのアルゴリズムを持つ。閉じた提供者で読んだ鍵は使い続けられる。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::{Algorithm, PublicKey};

/// 最初に渡す鍵のハンドル。
const FIRST_KEY: u32 = 0x00BD_0000;
/// ハンドルの間隔。
const KEY_STEP: u32 = 0x10;

/// 公開鍵の表。
#[derive(Debug, Default, Save)]
pub struct Keys {
    /// 開いている公開鍵の提供者のアルゴリズム。
    #[save(1)]
    providers: BTreeMap<u32, Algorithm>,
    /// 渡した鍵のハンドルの数。
    #[save(2)]
    made: u32,
    /// 壊していない鍵。
    #[save(3)]
    live: BTreeMap<u32, PublicKey>,
}

impl Keys {
    /// 提供者のハンドル `handle` のアルゴリズムを覚える。
    pub fn opened(&mut self, handle: u32, algorithm: Algorithm) {
        self.providers.insert(handle, algorithm);
    }

    /// 提供者のハンドル `handle` を忘れる。
    pub fn closed(&mut self, handle: u32) {
        self.providers.remove(&handle);
    }

    /// 開いている公開鍵の提供者 `handle` のアルゴリズム。
    #[must_use]
    pub fn algorithm(&self, handle: u32) -> Option<Algorithm> {
        self.providers.get(&handle).copied()
    }

    /// 鍵を置いてハンドルを渡す。
    ///
    /// # 契約
    /// - 後: 前に渡していないハンドル。渡し尽くしたら `None` @test(handles_are_not_reused)
    /// - 変える: self
    pub fn add(&mut self, key: PublicKey) -> Option<u32> {
        let handle = self.made.checked_mul(KEY_STEP)?.checked_add(FIRST_KEY)?;
        self.made = self.made.checked_add(1)?;
        self.live.insert(handle, key);
        Some(handle)
    }

    /// 壊していない鍵。
    #[must_use]
    pub fn key(&self, handle: u32) -> Option<&PublicKey> {
        self.live.get(&handle)
    }

    /// 鍵を壊す。表に無ければ `false`。
    pub fn destroy(&mut self, handle: u32) -> bool {
        self.live.remove(&handle).is_some()
    }
}
