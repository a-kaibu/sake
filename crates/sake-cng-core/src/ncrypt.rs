//! ncrypt の鍵: 作る・仕上げる・読み込む・書き出す・署名する・確かめる・放す。名前の付いた鍵の置き場は [`named`]。
//!
//! 鍵の中身は bcrypt の公開鍵 ([`crate::Key`]) と同じで、引数の確かめ方と答え (SECURITY_STATUS) が違う。全て Windows 実機
//! (guest/ncryptkey.golden) で測った。測っていない使い方は `None` で答え、呼び出し側が拒む。
//! - 旗は NCRYPT_SILENT_FLAG (0x40) を除いて確かめる。RSA の署名と確かめは BCRYPT_PAD_PKCS1 か BCRYPT_PAD_PSS を要る
//!   (bcrypt と違い 0 は NTE_BAD_FLAGS)。
//! - 秘密の部分はどの鍵からも書き出せない (NTE_NOT_SUPPORTED)。

use sake_ordered::BTreeMap;
use sake_save::Save;

use self::named::{Identity, Named as NamedKey, Stored};
use self::properties::Settings;
use crate::storage::{BAD_FLAGS, INVALID_HANDLE, INVALID_PARAMETER, NOT_SUPPORTED, NULL_REF, SUCCESS};
use crate::{Key, Output, Unfinished};

pub use args::{Answer, Creation, Export, Flagged, Import, Imported, Opening, Signing, Verification};

pub mod agreement;
mod args;
pub mod crypt;
mod material;
pub mod named;
pub mod properties;
mod signing;
#[cfg(test)]
mod tests;

/// NTE_BAD_ALGID (暗号化できないアルゴリズム)。
pub const BAD_ALGORITHM: u32 = 0x8009_0008;
/// NTE_BAD_DATA (読めない鍵の並び)。
pub const BAD_DATA: u32 = 0x8009_0005;
/// NTE_BAD_SIGNATURE。
pub const BAD_SIGNATURE: u32 = 0x8009_0006;
/// NTE_BAD_TYPE (鍵に合わない並びの種類)。
pub const BAD_TYPE: u32 = 0x8009_000A;
/// NTE_BAD_KEY_STATE (仕上げていない鍵の書き出し)。
pub const BAD_KEY_STATE: u32 = 0x8009_000B;
/// NTE_NO_KEY (秘密の部分の無い鍵の署名)。
pub const NO_KEY: u32 = 0x8009_000D;
/// NTE_PERM (鍵の使い道に無い操作)。
pub const NO_PERMISSION: u32 = 0x8009_0010;
/// NTE_NOT_FOUND (持たないプロパティ)。
pub const NOT_FOUND_PROPERTY: u32 = 0x8009_0011;
/// NTE_BUFFER_TOO_SMALL。
pub const BUFFER_TOO_SMALL: u32 = 0x8009_0028;

/// NCRYPT_SILENT_FLAG。
const SILENT: u32 = 0x40;
/// 最初に渡す鍵のハンドル。
const FIRST: u32 = 0x4E4B_0000;
/// ハンドルの間隔。
const STEP: u32 = 0x10;

/// bcrypt の NTSTATUS `status` と同じ失敗の SECURITY_STATUS。どれでもなければそのまま (NTE_BAD_DATA は両方で同じ)。
const fn security(status: u32) -> u32 {
    match status {
        crate::INVALID_HANDLE => INVALID_HANDLE,
        crate::INVALID_PARAMETER => INVALID_PARAMETER,
        crate::BUFFER_TOO_SMALL => BUFFER_TOO_SMALL,
        crate::NOT_SUPPORTED => NOT_SUPPORTED,
        crate::INVALID_SIGNATURE => BAD_SIGNATURE,
        other => other,
    }
}

/// 出力先へ何も書かない答え。
const fn refused(status: u32, length: Option<usize>) -> Output {
    Output { status, length, bytes: None }
}

/// ハンドルの指す鍵。
#[derive(Debug, Clone, PartialEq, Eq, Save)]
enum Slot {
    /// 仕上げていない鍵。
    #[save(1)]
    Unfinished(#[save(1)] Unfinished),
    /// 使える鍵。
    #[save(2)]
    Ready(#[save(1)] Key),
}

/// 渡した鍵の表。
#[derive(Debug, Default, Save)]
pub struct NcryptKeys {
    /// 渡した鍵のハンドルの数。
    #[save(1)]
    made: u32,
    /// 放していない鍵。
    #[save(2)]
    live: BTreeMap<u32, Slot>,
    /// 鍵ごとのプロパティ。無ければ [`Settings::default`]。
    #[save(3, absent = BTreeMap::new())]
    settings: BTreeMap<u32, Settings>,
    /// 提供者が一度でも「受けない」(NTE_NOT_SUPPORTED) に当たったか。名前の無い鍵の "Name"、ECDH の鍵の
    /// "SignatureLength"、楕円曲線の公開の並びを秘密の並びとして取り込むことのうち、初めての呼び出しだけが最後のエラーを 0 にする。
    #[save(4, absent = false)]
    missed: bool,
    /// 名前の付いた鍵のハンドル。
    #[save(5, absent = BTreeMap::new())]
    named: BTreeMap<u32, NamedKey>,
    /// 名前の付いた鍵の置き場。
    #[save(6, absent = BTreeMap::new())]
    stored: BTreeMap<Identity, Stored>,
    /// 途中の `NCryptEnumKeys` の一覧 (状態の番地ごとの、残りの鍵)。
    #[save(7, absent = BTreeMap::new())]
    walks: BTreeMap<u32, Vec<Identity>>,
    /// 合意した値 (ハンドルごと)。放したものは `None`。
    #[save(8, absent = BTreeMap::new())]
    secrets: agreement::Secrets,
}

impl NcryptKeys {
    /// 鍵を置いてハンドルを渡す。渡し尽くしたら `None`。
    fn add(&mut self, slot: Slot) -> Option<u32> {
        let handle = self.next_handle()?;
        self.live.insert(handle, slot);
        Some(handle)
    }

    /// まだ渡していないハンドル。渡し尽くしたら `None`。
    fn next_handle(&mut self) -> Option<u32> {
        let handle = self.made.checked_mul(STEP)?.checked_add(FIRST)?;
        self.made = self.made.checked_add(1)?;
        Some(handle)
    }

    /// `handle` が放していない鍵か (`NCryptIsKeyHandle`)。
    ///
    /// # 契約
    /// - 後: 渡して放していないハンドルだけ真 @test(keys_match_a_set_model)
    #[must_use]
    pub fn holds(&self, handle: u32) -> bool {
        self.live.contains_key(&handle)
    }

    /// `handle` が仕上げていない鍵か。仕上げには乱数の種が要る。
    ///
    /// # 契約
    /// - 後: 作って仕上げていない鍵だけ真 @test(keys_match_a_set_model)
    #[must_use]
    pub fn pending(&self, handle: u32) -> bool {
        matches!(self.live.get(&handle), Some(Slot::Unfinished(_)))
    }

    /// 鍵か合意した値を放す (`NCryptFreeObject`)。どちらでもなければ `false`。
    ///
    /// # 契約
    /// - 後: 放していない鍵か値なら放して真 @test(keys_match_a_set_model) @test(both_sides_agree)
    pub fn free(&mut self, handle: u32) -> bool {
        self.settings.remove(&handle);
        self.named.remove(&handle);
        self.live.remove(&handle).is_some() || self.secrets.get_mut(&handle).and_then(Option::take).is_some()
    }

    /// `handle` が放し終えた合意した値か。
    ///
    /// # 契約
    /// - 後: 放した値のハンドルだけ真 @test(both_sides_agree) @test(sake::guests ncryptecdh::the_default_host_matches_windows)
    #[must_use]
    pub fn released(&self, handle: u32) -> bool {
        self.secrets.get(&handle).is_some_and(Option::is_none)
    }

    /// `NCryptDeleteKey` の答え。
    ///
    /// # 契約
    /// - 後: 受けない旗は NTE_BAD_FLAGS で何もしない。鍵でないハンドルは NTE_INVALID_HANDLE、置き場に無くなった名前の付いた鍵は NTE_BAD_KEYSET で残し、他は放して (名前の付いた仕上げた鍵は置き場から消して) 0 @test(named_keys_match_a_model) @test(keys_match_a_set_model) @test(sake::guests ncryptkey::the_default_host_matches_windows)
    pub fn delete(&mut self, Flagged { handle, flags }: Flagged) -> u32 {
        if flags & !SILENT != 0 {
            return BAD_FLAGS;
        }
        if !self.holds(handle) {
            return INVALID_HANDLE;
        }
        let status = self.discard(handle);
        if status == SUCCESS {
            self.free(handle);
        }
        status
    }

    /// 鍵のハンドルを開いた提供者を覚える。
    ///
    /// # 契約
    /// - 後: 放していない鍵の "Provider Handle" が `provider` @test(properties_match_a_model)
    pub fn opened_by(&mut self, Opening { key, provider }: Opening) {
        if self.live.contains_key(&key) {
            self.settings.entry(key).or_default().provider = Some(provider);
        }
    }

    /// 初めて「受けない」に当たったなら真にして覚える。
    const fn first_miss(&mut self) -> bool {
        !std::mem::replace(&mut self.missed, true)
    }

}
