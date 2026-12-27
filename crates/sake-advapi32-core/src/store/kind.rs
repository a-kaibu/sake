//! 資格情報の種類と残る長さ。

use sake_save::Save;

/// 資格情報の種類 (CRED_TYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// CRED_TYPE_GENERIC (1)。
    #[save(1)]
    Generic,
    /// CRED_TYPE_DOMAIN_PASSWORD (2)。
    #[save(2)]
    DomainPassword,
    /// CRED_TYPE_DOMAIN_CERTIFICATE (3)。
    #[save(3)]
    DomainCertificate,
    /// CRED_TYPE_DOMAIN_VISIBLE_PASSWORD (4)。
    #[save(4)]
    DomainVisible,
    /// CRED_TYPE_GENERIC_CERTIFICATE (5)。
    #[save(5)]
    GenericCertificate,
}

impl Kind {
    /// 番号の種類。
    ///
    /// # 契約
    /// - 拒む: 1 から 5 の他は `None` (6 の CRED_TYPE_DOMAIN_EXTENDED も実機は受けない) @test(every_written_credential_reads_back)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::Generic),
            2 => Some(Self::DomainPassword),
            3 => Some(Self::DomainCertificate),
            4 => Some(Self::DomainVisible),
            5 => Some(Self::GenericCertificate),
            _ => None,
        }
    }

    /// 種類の番号。
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Self::Generic => 1,
            Self::DomainPassword => 2,
            Self::DomainCertificate => 3,
            Self::DomainVisible => 4,
            Self::GenericCertificate => 5,
        }
    }

    /// 同じ名前を置く場所。汎用と domain の見えるパスワードは一つの場所を分け合う (guest/credstore.golden の 14・41 の組)。
    #[must_use]
    pub(super) const fn slot(self) -> u8 {
        match self {
            Self::Generic | Self::DomainVisible => 1,
            Self::DomainPassword => 2,
            Self::DomainCertificate => 3,
            Self::GenericCertificate => 5,
        }
    }

    /// 名前の形を調べ、`分野\名前` を分野で引く種類 (domain のパスワードと証明書)。
    #[must_use]
    pub(super) const fn is_domain(self) -> bool {
        matches!(self, Self::DomainPassword | Self::DomainCertificate)
    }
}

/// 残る長さ (CRED_PERSIST)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Persist {
    /// CRED_PERSIST_SESSION (1)。
    #[save(1)]
    Session,
    /// CRED_PERSIST_LOCAL_MACHINE (2)。
    #[save(2)]
    LocalMachine,
    /// CRED_PERSIST_ENTERPRISE (3)。
    #[save(3)]
    Enterprise,
}

impl Persist {
    /// 番号の長さ。
    ///
    /// # 契約
    /// - 拒む: 1 から 3 の他は `None` @test(every_written_credential_reads_back)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Self> {
        match number {
            1 => Some(Self::Session),
            2 => Some(Self::LocalMachine),
            3 => Some(Self::Enterprise),
            _ => None,
        }
    }

    /// 長さの番号。
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Self::Session => 1,
            Self::LocalMachine => 2,
            Self::Enterprise => 3,
        }
    }
}
