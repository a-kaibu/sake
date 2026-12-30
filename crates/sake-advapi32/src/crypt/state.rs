//! 開いている提供者・ハッシュ・鍵の状態と、開いていないハンドルと受け取り先の大きさの答え。

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{FALSE, unsupported};
use sake::win::args::Hcrypt;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::handle::crypt_handle;
use sake_advapi32_core::key::Rc4Key;
use sake_advapi32_core::private_key::{RsaPrivate, Spec};
use sake_advapi32_core::public_key::RsaPublic;
use sake_ordered::BTreeMap;
use sake_save::Save;

use super::digest::Hashing;
use crate::Advapi32;
use crate::cases::Advapi32Case;

/// ハンドルの指すもの。
#[derive(Clone, Debug, Save)]
pub(super) enum Held {
    /// 提供者。
    Provider,
    /// 提供者 `provider` のハッシュ。
    Hash {
        /// 作った提供者のハンドル。
        provider: u32,
        /// 取っているハッシュ。
        hashing: Hashing,
    },
    /// 提供者 `provider` の RC4 の鍵。
    Key {
        /// 作った提供者のハンドル。
        provider: u32,
        /// 鍵と暗号の列。
        key: Box<Rc4Key>,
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

/// 鍵のハンドルの指すもの。
pub(super) enum AnyKey<'a> {
    /// RC4 の鍵。
    Rc4(&'a Rc4Key),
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
}

impl Crypt {
    /// `handle` が開いている提供者か。
    pub(super) fn is_provider(&self, handle: Hcrypt) -> bool {
        matches!(self.held.get(&handle.0), Some(Held::Provider))
    }

    /// `held` に新しいハンドルを付ける。
    ///
    /// # 契約
    /// - 拒む: 番号が 32 ビットに尽きれば `Limit`
    /// - 後: 今まで渡していない 0 でないハンドルで `held` を引ける @test(sake::guests cryptmd5::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, Held) -> Result<u32, End>)]
    pub(super) fn open(&mut self, held: Held) -> Result<u32, End> {
        let handle = crypt_handle(self.opened).ok_or(End::Limit(kome::Resource::HostMemory))?;
        self.opened = self.opened.saturating_add(1);
        self.held.insert(handle, held);
        Ok(handle)
    }

    /// ハッシュ `hash`。
    ///
    /// # 契約
    /// - 拒む: 開いているハッシュのハンドルでなければ、NULL なら `Bad::Null`、他は `Bad::Unknown`
    /// - 後: そのハッシュ @test(sake::guests cryptmd5::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<&mut Hashing, Bad>)]
    pub(super) fn hash(&mut self, hash: u32) -> Result<&mut Hashing, Bad> {
        match self.held.get_mut(&hash) {
            Some(Held::Hash { hashing, .. }) => Ok(hashing),
            Some(Held::Provider | Held::Key { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => Err(Bad::of(hash)),
        }
    }

    /// 鍵 `handle`。
    ///
    /// # 契約
    /// - 拒む: 開いている鍵のハンドルでなければ、NULL なら `Bad::Null`、他は `Bad::Unknown`
    /// - 後: その鍵 @test(sake::guests cryptrc4::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self, u32) -> Result<&mut Box<Rc4Key>, Bad>)]
    pub(super) fn key(&mut self, key: u32) -> Result<&mut Box<Rc4Key>, Bad> {
        match self.held.get_mut(&key) {
            Some(Held::Key { key, .. }) => Ok(key),
            Some(Held::Provider | Held::Hash { .. } | Held::PublicKey { .. } | Held::PrivateKey { .. }) | None => Err(Bad::of(key)),
        }
    }

    /// 鍵 `handle` (種類を問わない)。
    ///
    /// # 契約
    /// - 拒む: 開いている鍵のハンドルでなければ、NULL なら `Bad::Null`、他は `Bad::Unknown`
    /// - 後: その鍵 @test(sake::guests cryptrsa::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&Self, u32) -> Result<AnyKey, Bad>)]
    pub(super) fn any_key(&self, key: u32) -> Result<AnyKey<'_>, Bad> {
        match self.held.get(&key) {
            Some(Held::Key { key, .. }) => Ok(AnyKey::Rc4(key)),
            Some(Held::PublicKey { key, .. }) => Ok(AnyKey::Public(key)),
            Some(Held::PrivateKey { key, .. }) => Ok(AnyKey::Private(key)),
            Some(Held::Provider | Held::Hash { .. }) | None => Err(Bad::of(key)),
        }
    }
}

/// 開いていないハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Bad {
    /// NULL (ERROR_INVALID_PARAMETER)。
    Null,
    /// 他の値 (Windows では関係の無いメモリの番地で、答えが決まらない)。
    Unknown,
}

impl Bad {
    /// 開いていないハンドル `handle` の扱い。
    ///
    /// # 契約
    /// - 後: 0 は `Null`、他は `Unknown` @kani(advapi_crypt_param_answers)
    pub(super) const fn of(handle: u32) -> Bad {
        if handle == 0 { Bad::Null } else { Bad::Unknown }
    }

    /// `api` の答え。
    ///
    /// # 契約
    /// - 拒む: `Unknown` なら `ForeignCryptHandle`、最後のエラーを書けなければ `End`
    /// - 後: `Null` は ERROR_INVALID_PARAMETER で FALSE @test(sake::guests cryptmd5::the_default_host_matches_windows)
    pub(super) fn answer(self, ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str) -> Result<Reply, End> {
        match self {
            Bad::Null => ctx.fail(WinError::INVALID_PARAMETER, FALSE),
            Bad::Unknown => Err(unsupported(api, Advapi32Case::ForeignCryptHandle)),
        }
    }
}

/// CryptGetHashParam の受け取り先への答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Room {
    /// 値を書いて TRUE。
    Write,
    /// 受け取り先が NULL: 要る大きさだけを答えて TRUE。
    Ask,
    /// 足りない: 要る大きさを書いて ERROR_MORE_DATA で FALSE。
    Short,
}

/// 長さ `need` の値を、大きさ `room` の受け取り先 `data` へ渡すときの答え。
///
/// # 契約
/// - 後: `data` が NULL なら `Ask`、`room` が `need` 以上なら `Write`、他は `Short` @kani(advapi_crypt_param_answers) @test(sake::guests cryptmd5::the_default_host_matches_windows)
pub(super) const fn room_for(data: u32, room: u32, need: u32) -> Room {
    if data == 0 {
        Room::Ask
    } else if room >= need {
        Room::Write
    } else {
        Room::Short
    }
}
