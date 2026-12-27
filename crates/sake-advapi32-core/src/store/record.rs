//! 置き場の資格情報と、書く中身・問い・答え・断る理由。

use sake_save::Save;

use super::vault::{self, Key};
use super::{Kind, Persist};

/// 資格情報の属性 (CREDENTIAL_ATTRIBUTE)。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Attribute {
    /// キーワード。
    #[save(1)]
    pub keyword: Vec<u16>,
    /// Flags。
    #[save(2)]
    pub flags: u32,
    /// 値。
    #[save(3)]
    pub value: Vec<u8>,
}

/// 置き場の資格情報。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Stored {
    /// 種類。
    #[save(1)]
    pub kind: Kind,
    /// 残る長さ。
    #[save(2)]
    pub persist: Persist,
    /// 対象の名前。
    #[save(3)]
    pub target: Vec<u16>,
    /// 注釈。空は持たない。
    #[save(4)]
    pub comment: Option<Vec<u16>>,
    /// 書いた時刻 (FILETIME)。
    #[save(5)]
    pub written: u64,
    /// 秘密のバイトの並び。
    #[save(6)]
    pub blob: Vec<u8>,
    /// 属性。
    #[save(7)]
    pub attributes: Vec<Attribute>,
    /// 別名。空は持たない。
    #[save(8)]
    pub alias: Option<Vec<u16>>,
    /// 利用者の名前。空は持たない。
    #[save(9)]
    pub user: Option<Vec<u16>>,
}

/// 書く資格情報 (CREDENTIAL の、番号を調べる前の中身)。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Draft {
    /// Flags。
    pub flags: u32,
    /// Type。
    pub kind: u32,
    /// Persist。
    pub persist: u32,
    /// TargetName。
    pub target: Option<Vec<u16>>,
    /// Comment。
    pub comment: Option<Vec<u16>>,
    /// CredentialBlob。
    pub blob: Vec<u8>,
    /// Attributes。
    pub attributes: Vec<(Option<Vec<u16>>, u32, Vec<u8>)>,
    /// TargetAlias。
    pub alias: Option<Vec<u16>>,
    /// UserName。
    pub user: Option<Vec<u16>>,
}

/// 断る理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// ERROR_INVALID_PARAMETER。
    Parameter,
    /// ERROR_INVALID_FLAGS。
    Flags,
    /// ERROR_NOT_FOUND。
    NotFound,
    /// ERROR_BAD_USERNAME。
    UserName,
    /// Windows の 1783 (blob と属性の値が大きすぎる)。
    TooLarge,
    /// RPC_S_INVALID_BOUND (文字列が長すぎる)。
    Bound,
    /// SCARD_E_NO_SUCH_CERTIFICATE (domain の証明書の PIN を置く、証明書の無い名前)。
    NoCertificate,
}

impl Stored {
    /// 列挙で返す名前。全部を並べるときは種類ごとの前置きを付ける。
    ///
    /// # 契約
    /// - 後: `all` なら汎用と汎用の証明書は `LegacyGeneric:target=`、domain のパスワードと証明書は `Domain:target=` を前に置く。前置きを持って置いた名前は、`all` ならそのまま、他は名前だけ @test(sake::guests credstore::the_default_host_matches_windows) @test(sake::guests credorder::the_default_host_matches_windows) @test(listed_names_carry_the_namespace)
    #[must_use]
    pub fn listed_name(&self, all: bool) -> Vec<u16> {
        if let Some(key) = vault::explicit(&self.target) {
            return if !all && key.is_default(self.kind) { key.name } else { self.target.clone() };
        }
        let prefix = match (all, self.kind) {
            (true, Kind::Generic | Kind::GenericCertificate) => "LegacyGeneric:target=",
            (true, Kind::DomainPassword | Kind::DomainCertificate) => "Domain:target=",
            (true, Kind::DomainVisible) | (false, _) => "",
        };
        prefix.encode_utf16().chain(self.target.iter().copied()).collect()
    }

    /// 置き場の鍵。
    #[must_use]
    pub fn key(&self) -> Key {
        Key::stored(self.kind, &self.target)
    }

    /// 読み出しで返す blob。domain のパスワードは返さない。
    ///
    /// # 契約
    /// - 後: domain のパスワードは空、他は書いた中身 @test(domain_passwords_are_not_returned)
    #[must_use]
    pub fn returned_blob(&self) -> &[u8] {
        match self.kind {
            Kind::DomainPassword => &[],
            Kind::Generic | Kind::DomainCertificate | Kind::DomainVisible | Kind::GenericCertificate => &self.blob,
        }
    }
}

/// CredRead と CredDelete の問い。
#[derive(Clone, Copy, Debug)]
pub struct Named<'a> {
    /// TargetName。
    pub target: Option<&'a [u16]>,
    /// Type の番号。
    pub kind: u32,
    /// Flags。
    pub flags: u32,
}

/// 引いた資格情報。
#[derive(Clone, Debug)]
pub struct Found<'a> {
    /// 置き場の資格情報。
    pub stored: &'a Stored,
    /// 返す TargetName。
    pub target: Vec<u16>,
    /// 返す Flags ([`WILDCARD_MATCH`] か 0)。
    pub flags: u32,
}
