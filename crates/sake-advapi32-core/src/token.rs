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

/// TOKEN_DUPLICATE。
const DUPLICATE: u32 = 0x0002;
/// TOKEN_IMPERSONATE。
const IMPERSONATE: u32 = 0x0004;
/// TOKEN_QUERY。
const QUERY: u32 = 0x0008;
/// TOKEN_ADJUST_PRIVILEGES。
const ADJUST_PRIVILEGES: u32 = 0x0020;
/// TOKEN_ALL_ACCESS。
const ALL_ACCESS: u32 = 0x000F_01FF;
/// GENERIC_READ の読み替え (READ_CONTROL・TOKEN_QUERY・TOKEN_DUPLICATE)。
const READ: u32 = 0x0002_000A;
/// GENERIC_WRITE の読み替え (READ_CONTROL と特権・グループ・既定の変更)。
const WRITE: u32 = 0x0002_00E0;
/// GENERIC_EXECUTE の読み替え (READ_CONTROL)。
const EXECUTE: u32 = 0x0002_0000;
/// MAXIMUM_ALLOWED と GENERIC_ALL (自分のトークンには全ての権利がある)。
const EVERYTHING: u32 = 0x1200_0000;
/// GENERIC_READ・GENERIC_WRITE・GENERIC_EXECUTE。
const GENERIC: [u32; 3] = [0x8000_0000, 0x4000_0000, 0x2000_0000];
/// THREAD_QUERY_INFORMATION・THREAD_QUERY_LIMITED_INFORMATION。
const THREAD_QUERY: u32 = 0x0840;

/// なりすましの水準 (SECURITY_IMPERSONATION_LEVEL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Level {
    /// SecurityAnonymous。
    #[save(1)]
    Anonymous,
    /// SecurityIdentification。
    #[save(2)]
    Identification,
    /// SecurityImpersonation。
    #[save(3)]
    Impersonation,
    /// SecurityDelegation。
    #[save(4)]
    Delegation,
}

impl Level {
    /// 番号 `number` の水準。
    ///
    /// # 契約
    /// - 拒む: 0 から 3 の外は `None`
    /// - 後: [`Level::number`] が `number` の水準 @kani(token_levels) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn from_number(number: u32) -> Option<Level> {
        match number {
            0 => Some(Level::Anonymous),
            1 => Some(Level::Identification),
            2 => Some(Level::Impersonation),
            3 => Some(Level::Delegation),
            _ => None,
        }
    }

    /// 水準の番号。
    ///
    /// # 契約
    /// - 後: 0 から 3 @kani(token_levels) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn number(self) -> u32 {
        match self {
            Level::Anonymous => 0,
            Level::Identification => 1,
            Level::Impersonation => 2,
            Level::Delegation => 3,
        }
    }
}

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

/// トークンの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// プロセスのトークン (TokenPrimary)。
    #[save(1)]
    Primary,
    /// なりすましのトークン (TokenImpersonation) とその水準。
    #[save(2)]
    Impersonation(#[save(1)] Level),
}

/// トークンのハンドルが許す権利。総称の権利は読み替えてある。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
#[save(transparent)]
pub struct Rights(u32);

impl Rights {
    /// DuplicateToken の作るハンドルの権利 (TOKEN_QUERY と TOKEN_IMPERSONATE)。
    pub const COPIED: Rights = Rights(QUERY | IMPERSONATE);

    /// 権利 `asked` を求めて開いたハンドルの権利。
    ///
    /// # 契約
    /// - 後: 総称の権利を読み替えた和。MAXIMUM_ALLOWED と GENERIC_ALL は全ての権利 @kani(token_rights) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn granted(asked: u32) -> Rights {
        let [read, write, execute] = GENERIC;
        let mut bits = asked & !(EVERYTHING | read | write | execute);
        if asked & EVERYTHING != 0 {
            bits |= ALL_ACCESS;
        }
        if asked & read != 0 {
            bits |= READ;
        }
        if asked & write != 0 {
            bits |= WRITE;
        }
        if asked & execute != 0 {
            bits |= EXECUTE;
        }
        Rights(bits)
    }

    /// 権利の旗 (待ちや印など、他の種類の物への呼び出しが調べる)。
    ///
    /// # 契約
    /// - 後: 読み替えた旗そのもの @kani(token_rights)
    #[must_use]
    pub const fn bits(self) -> u32 {
        self.0
    }

    /// 問えるか (TOKEN_QUERY)。
    ///
    /// # 契約
    /// - 後: 旗の有無 @kani(token_rights)
    #[must_use]
    pub const fn query(self) -> bool {
        self.0 & QUERY != 0
    }

    /// 複製できるか (TOKEN_DUPLICATE)。
    ///
    /// # 契約
    /// - 後: 旗の有無 @kani(token_rights) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn duplicate(self) -> bool {
        self.0 & DUPLICATE != 0
    }

    /// 特権を変えられるか (TOKEN_ADJUST_PRIVILEGES)。
    ///
    /// # 契約
    /// - 後: 旗の有無 @kani(token_rights) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn adjust_privileges(self) -> bool {
        self.0 & ADJUST_PRIVILEGES != 0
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
