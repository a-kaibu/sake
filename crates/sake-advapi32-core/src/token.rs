//! トークンの権利・種類・なりすましの水準と、OpenThreadToken・DuplicateToken(Ex)・GetTokenInformation の答え
//! (guest/imperson.golden・guest/token.golden・guest/tokenlevel.golden)。ゲストのメモリとハンドルの表は `sake-advapi32` が扱う。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

mod open;
mod query;
pub use self::open::{LevelNumber, KindNumber, Duplicate, Asked, ThreadRights};
pub use self::query::{LABEL_LEN, DWORD_LEN, Question, Answer, Label};

use sake_save::Save;
pub use sake_kernel32_core::handles::token::{Kind, Level, Rights};

/// THREAD_QUERY_INFORMATION・THREAD_QUERY_LIMITED_INFORMATION。
const THREAD_QUERY: u32 = 0x0840;

/// スレッドがなりすませる水準。匿名と識別の水準でスレッドがなりすますと、他の物を開く呼び出しがすべて拒まれる
/// (guest/imperson.golden の under.*) ので、sake はスレッドに持たせない。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Worn {
    /// SecurityImpersonation。
    #[save(1)]
    Impersonation,
    /// SecurityDelegation。
    #[save(2)]
    Delegation,
}

impl Worn {
    /// 水準 `level` でのなりすまし。
    ///
    /// # 契約
    /// - 拒む: 匿名と識別の水準は `None`
    /// - 後: [`Worn::level`] が `level` @kani(token_levels) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn at(level: Level) -> Option<Worn> {
        match level {
            Level::Anonymous | Level::Identification => None,
            Level::Impersonation => Some(Worn::Impersonation),
            Level::Delegation => Some(Worn::Delegation),
        }
    }

    /// 水準。
    ///
    /// # 契約
    /// - 後: 同じ名の水準 @kani(token_levels) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn level(self) -> Level {
        match self {
            Worn::Impersonation => Level::Impersonation,
            Worn::Delegation => Level::Delegation,
        }
    }
}

/// トークンのハンドル。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Token {
    /// ハンドルの権利。
    pub rights: Rights,
    /// トークンの種類。
    pub kind: Kind,
}

/// 開けない理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// 引数が正しくない (ERROR_INVALID_PARAMETER)。
    Parameter,
    /// 水準が合わない (ERROR_BAD_IMPERSONATION_LEVEL)。
    Level,
    /// 権利が足りない (ERROR_ACCESS_DENIED)。
    Denied,
    /// スレッドがなりすましていない (ERROR_NO_TOKEN)。
    NoToken,
}
