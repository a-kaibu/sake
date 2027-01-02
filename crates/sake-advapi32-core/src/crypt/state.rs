//! 開いている提供者・ハッシュ・鍵と、開いていないハンドルの答え。

use sake_ordered::{BTreeMap, BTreeSet};
use sake_save::Save;
use sake_winapi::args::Hcrypt;
use sake_winapi::error::WinError;
use sake_winapi::step::{Answer, Halt};

use super::digest::Hashing;
use super::provider::Suite;
use super::{Stop, TRUE, unmeasured};
use crate::aes_key::AesKey;
use crate::cases::Advapi32Case;
use crate::handle::crypt_handle;
use crate::key::Rc4Key;
use crate::private_key::{RsaPrivate, Spec};
use crate::public_key::RsaPublic;

/// 共通の鍵。
#[derive(Clone, Debug, Save)]
pub(super) enum Symmetric {
    /// RC4 の鍵と暗号の列。
    Rc4(Box<Rc4Key>),
    /// AES の鍵と連鎖。
    Aes(AesKey),
}

/// ハンドルの指すもの。
#[derive(Clone, Debug, Save)]
pub(super) enum Held {
    /// 提供者。
    Provider(Suite),
    /// 提供者 `provider` のハッシュ。
    Hash {
        /// 作った提供者のハンドル。
        provider: u32,
        /// 取っているハッシュ。
        hashing: Hashing,
    },
    /// 提供者 `provider` の共通の鍵。
    Key {
        /// 作った提供者のハンドル。
        provider: u32,
        /// 鍵とその状態。
        key: Box<Symmetric>,
    },
    /// 提供者 `provider` の RSA の公開鍵。
    PublicKey {
        /// 作った提供者のハンドル。
        provider: u32,
        /// 公開鍵。
        key: RsaPublic,
    },
    /// 提供者 `provider` の RSA の鍵の組。
    PrivateKey {
        /// 作った提供者のハンドル。
        provider: u32,
        /// 鍵の組。
        key: RsaPrivate,
    },
}

/// 提供者の鍵の入れ物 (CRYPT_VERIFYCONTEXT では提供者を閉じるまで)。
#[derive(Debug, Default, Save)]
pub(super) struct Container {
    /// 鍵交換の鍵。
    pub(super) exchange: Option<RsaPrivate>,
    /// 署名の鍵。
    pub(super) signature: Option<RsaPrivate>,
}

impl Container {
    /// 使い道 `spec` の鍵の置き場。
    pub(super) const fn slot(&mut self, spec: Spec) -> &mut Option<RsaPrivate> {
        match spec {
            Spec::Exchange => &mut self.exchange,
            Spec::Signature => &mut self.signature,
        }
    }
}

/// 閉じる関数の受ける種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Class {
    /// ハッシュ。
    Hash,
    /// 鍵 (どの種類でも)。
    Key,
}

/// 鍵のハンドルの指すもの。
pub(super) enum AnyKey<'a> {
    /// 共通の鍵。
    Symmetric(&'a Symmetric),
    /// RSA の公開鍵。
    Public(&'a RsaPublic),
    /// RSA の鍵の組。
    Private(&'a RsaPrivate),
}

/// 開いている提供者とハッシュと鍵。
#[derive(Debug, Default, Save)]
pub struct Crypt {
    /// 開いているもの (ハンドルの値で引く)。閉じた値は使い直さない。
    pub(super) held: BTreeMap<u32, Held>,
    /// 今までに開いた数。
    pub(super) opened: u32,
    /// CryptCreateHash か CryptImportKey が一度でも成功したか (プロセスの最初の一度だけが最後のエラーを 0 にする)。
    pub(super) hashed: bool,
    /// 今までに渡した乱数の塊の数。
    pub(super) randoms: u64,
    /// 提供者のハンドルごとの鍵の入れ物。
    pub(super) containers: BTreeMap<u32, Container>,
    /// 提供者の解放で閉じたハンドル (提供者と、閉じていなかったハッシュと鍵)。
    released: BTreeSet<u32>,
}

/// 開いていないハンドルの終わり方。`released` は提供者の解放で閉じたハンドル。
///
/// # 契約
/// - 後: NULL と提供者の解放で閉じたハンドルは ERROR_INVALID_PARAMETER の FALSE (guest/cryptleak.golden)、他の値は Windows では
///   関係の無いメモリの番地で答えが決まらないので止まる @test(closed_handles_never_answer)
fn missing(released: &BTreeSet<u32>, Hcrypt(handle): Hcrypt) -> Stop {
    if handle == 0 || released.contains(&handle) { Stop::Told(WinError::INVALID_PARAMETER) } else { unmeasured(Advapi32Case::ForeignCryptHandle) }
}

impl Held {
    /// 作った提供者 (提供者なら `None`)。
    const fn owner(&self) -> Option<u32> {
        match self {
            Held::Provider(_) => None,
            Held::Hash { provider, .. } | Held::Key { provider, .. } | Held::PublicKey { provider, .. } | Held::PrivateKey { provider, .. } => Some(*provider),
        }
    }
}

impl Crypt {
    /// `handle` が開いている提供者か確かめる。
    pub(super) fn provider(&self, handle: Hcrypt) -> Result<Suite, Stop> {
        match self.held.get(&handle.0) {
            Some(Held::Provider(suite)) => Ok(*suite),
            Some(Held::Hash { .. } | Held::Key { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => Err(missing(&self.released, handle)),
        }
    }

    /// 開いている提供者 `provider` を、閉じていないハッシュと鍵ごと閉じる。
    pub(super) fn release(&mut self, provider: Hcrypt) {
        let mut closed = Vec::new();
        for (&handle, held) in &self.held {
            if handle == provider.0 || held.owner() == Some(provider.0) {
                closed.push(handle);
            }
        }
        for handle in closed {
            self.held.remove(&handle);
            self.released.insert(handle);
        }
        self.containers.remove(&provider.0);
    }

    /// `held` に、今まで渡していない 0 でないハンドルを付ける。番号が尽きれば止まる。
    pub(super) fn open(&mut self, held: Held) -> Result<u32, Halt> {
        let handle = crypt_handle(self.opened).ok_or(Halt::Exhausted(kome::Resource::HostMemory))?;
        self.opened = self.opened.saturating_add(1);
        self.held.insert(handle, held);
        Ok(handle)
    }

    /// 種類 `class` の開いている `handle` を閉じた TRUE。
    pub(super) fn close(&mut self, handle: Hcrypt, class: Class) -> Result<Answer, Stop> {
        match class {
            Class::Hash => {
                self.hash(handle)?;
            }
            Class::Key => {
                self.key(handle)?;
            }
        }
        self.held.remove(&handle.0);
        Ok(Answer::new(TRUE))
    }

    /// 開いているハッシュ `hash` と、その提供者。
    pub(super) fn hash(&mut self, hash: Hcrypt) -> Result<(Hcrypt, &mut Hashing), Stop> {
        match self.held.get_mut(&hash.0) {
            Some(Held::Hash { provider, hashing }) => Ok((Hcrypt(*provider), hashing)),
            Some(Held::Provider(_) | Held::Key { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => Err(missing(&self.released, hash)),
        }
    }

    /// 鍵を使う処理に渡すハッシュ `hash` と、その提供者。鍵の操作は [`Suite::Strong`] の提供者でだけ測った。
    pub(super) fn keyed_hash(&mut self, hash: Hcrypt) -> Result<(Hcrypt, &mut Hashing), Stop> {
        let owner = self.hash(hash)?.0;
        self.keyed_provider(owner)?;
        self.hash(hash)
    }

    /// `handle` が鍵を作れる (鍵の操作を測った) 提供者か確かめる。
    pub(super) fn keyed_provider(&self, handle: Hcrypt) -> Result<(), Stop> {
        match self.provider(handle)? {
            Suite::Strong => Ok(()),
            Suite::Aes | Suite::Base | Suite::Enhanced => Err(unmeasured(Advapi32Case::ProviderKey)),
        }
    }

    /// ハッシュ `hash` と鍵 `key` で署名を確かめる前に、同じ種類の、測った提供者のものか確かめる。
    pub(super) fn verifying(&mut self, hash: Hcrypt, key: Hcrypt) -> Result<(), Stop> {
        let owner = self.hash(hash)?.0;
        let suite = self.public_provider(owner)?;
        let maker = match self.held.get(&key.0) {
            Some(Held::Key { provider, .. } | Held::PublicKey { provider, .. } | Held::PrivateKey { provider, .. }) => Hcrypt(*provider),
            Some(Held::Provider(_) | Held::Hash { .. }) | None => return Err(missing(&self.released, key)),
        };
        if self.provider(maker)? == suite { Ok(()) } else { Err(unmeasured(Advapi32Case::ProviderKey)) }
    }

    /// `handle` が、公開鍵の読み込みと署名の確かめを測った提供者か確かめる。
    fn public_provider(&self, handle: Hcrypt) -> Result<Suite, Stop> {
        match self.provider(handle)? {
            suite @ (Suite::Strong | Suite::Enhanced | Suite::Aes) => Ok(suite),
            Suite::Base => Err(unmeasured(Advapi32Case::ProviderKey)),
        }
    }

    /// 鍵を作れる提供者 `handle` の種類。AES を足した提供者は共通の鍵でだけ測った。
    pub(super) fn symmetric_provider(&self, handle: Hcrypt) -> Result<Suite, Stop> {
        match self.provider(handle)? {
            suite @ (Suite::Strong | Suite::Aes) => Ok(suite),
            Suite::Base | Suite::Enhanced => Err(unmeasured(Advapi32Case::ProviderKey)),
        }
    }

    /// 開いているハッシュ `hash` を、種類 `suite` の提供者の共通の鍵で使えるハッシュとして借りる。RSA_FULL の提供者のハッシュを
    /// RSA_AES の提供者で使うのは NTE_BAD_UID。
    pub(super) fn hash_for(&mut self, suite: Suite, hash: Hcrypt) -> Result<&mut Hashing, Stop> {
        let owner = self.hash(hash)?.0;
        match (suite, self.symmetric_provider(owner)?) {
            (Suite::Strong, Suite::Strong) | (Suite::Aes, Suite::Aes) => Ok(self.hash(hash)?.1),
            (Suite::Aes, Suite::Strong) => Err(Stop::Told(WinError::BAD_UID)),
            (Suite::Strong | Suite::Base | Suite::Enhanced, _) | (Suite::Aes, Suite::Base | Suite::Enhanced) => {
                Err(unmeasured(Advapi32Case::ProviderKey))
            }
        }
    }

    /// 開いている共通の鍵 `key` と、それを作った提供者の種類。
    pub(super) fn symmetric(&mut self, key: Hcrypt) -> Result<(Suite, &mut Symmetric), Stop> {
        let owner = match self.held.get(&key.0) {
            Some(Held::Key { provider, .. }) => Hcrypt(*provider),
            Some(Held::Provider(_) | Held::Hash { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => return Err(missing(&self.released, key)),
        };
        let suite = self.provider(owner)?;
        match self.held.get_mut(&key.0) {
            Some(Held::Key { key, .. }) => Ok((suite, key)),
            Some(Held::Provider(_) | Held::Hash { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => Err(missing(&self.released, key)),
        }
    }

    /// 開いている RC4 の鍵 `key`。
    pub(super) fn rc4_of(&mut self, key: Hcrypt) -> Result<&mut Rc4Key, Stop> {
        match self.symmetric(key)?.1 {
            Symmetric::Rc4(rc4) => Ok(rc4),
            Symmetric::Aes(_) => Err(unmeasured(Advapi32Case::OtherKeyAlgorithm)),
        }
    }

    /// 開いている鍵 `key` (種類を問わない)。
    pub(super) fn key(&self, key: Hcrypt) -> Result<AnyKey<'_>, Stop> {
        match self.held.get(&key.0) {
            Some(Held::Key { key, .. }) => Ok(AnyKey::Symmetric(key)),
            Some(Held::PublicKey { key, .. }) => Ok(AnyKey::Public(key)),
            Some(Held::PrivateKey { key, .. }) => Ok(AnyKey::Private(key)),
            Some(Held::Provider(_) | Held::Hash { .. }) | None => Err(missing(&self.released, key)),
        }
    }

    /// 提供者 `provider` の入れ物にある、使い道 `spec` の鍵の組。
    pub(super) fn contained(&self, provider: Hcrypt, spec: Spec) -> Option<RsaPrivate> {
        let container = self.containers.get(&provider.0)?;
        match spec {
            Spec::Exchange => container.exchange.clone(),
            Spec::Signature => container.signature.clone(),
        }
    }
}

#[cfg(test)]
mod tests;
