//! 公開鍵の提供者と鍵のハンドルの表。提供者のハンドルは乱数の提供者と同じ所 (`sake_advapi32_core::bcrypt::Providers`)
//! が渡し、ここはそのアルゴリズムを持つ。閉じた提供者で読んだ鍵は使い続けられる。

use sake_ordered::BTreeMap;
use sake_save::Save;

use crate::{Algorithm, Key, PublicKey, Unfinished};

/// 最初に渡す鍵のハンドル。
const FIRST_KEY: u32 = 0x00BD_0000;
/// ハンドルの間隔。
const KEY_STEP: u32 = 0x10;

/// ハンドルの指す鍵。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// 使える鍵。
    Ready(Key),
    /// 仕上げていない鍵。
    Unfinished(Unfinished),
}

/// 公開鍵の表。
#[derive(Debug, Default, Save)]
pub struct Keys {
    /// 開いている公開鍵の提供者のアルゴリズム。
    #[save(1)]
    providers: BTreeMap<u32, Algorithm>,
    /// 渡した鍵のハンドルの数。
    #[save(2)]
    made: u32,
    /// 使える鍵の公開の部分。
    #[save(3)]
    live: BTreeMap<u32, PublicKey>,
    /// 使える鍵の秘密の部分。
    #[save(4, absent = BTreeMap::new())]
    secrets: BTreeMap<u32, Vec<u8>>,
    /// 仕上げていない鍵。
    #[save(5, absent = BTreeMap::new())]
    unfinished: BTreeMap<u32, Unfinished>,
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
    pub fn add(&mut self, held: Held) -> Option<u32> {
        let handle = self.made.checked_mul(KEY_STEP)?.checked_add(FIRST_KEY)?;
        self.made = self.made.checked_add(1)?;
        self.put(handle, held);
        Some(handle)
    }

    /// ハンドル `handle` の鍵を置き換える。
    pub fn put(&mut self, handle: u32, held: Held) {
        self.destroy(handle);
        match held {
            Held::Ready(Key { public, secret }) => {
                self.live.insert(handle, public);
                if let Some(secret) = secret {
                    self.secrets.insert(handle, secret);
                }
            }
            Held::Unfinished(unfinished) => {
                self.unfinished.insert(handle, unfinished);
            }
        }
    }

    /// 壊していない鍵。
    #[must_use]
    pub fn key(&self, handle: u32) -> Option<Held> {
        if let Some(unfinished) = self.unfinished.get(&handle) {
            return Some(Held::Unfinished(*unfinished));
        }
        let public = self.live.get(&handle)?.clone();
        Some(Held::Ready(Key { public, secret: self.secrets.get(&handle).cloned() }))
    }

    /// 鍵を壊す。表に無ければ `false`。
    pub fn destroy(&mut self, handle: u32) -> bool {
        let public = self.live.remove(&handle).is_some();
        self.secrets.remove(&handle);
        let unfinished = self.unfinished.remove(&handle).is_some();
        public || unfinished
    }
}
