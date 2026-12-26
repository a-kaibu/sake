//! トークンの権利・種類・なりすましの水準と、OpenThreadToken・DuplicateToken(Ex)・GetTokenInformation の答え
//! (guest/imperson.golden・guest/token.golden・guest/tokenlevel.golden)。ゲストのメモリとハンドルの表は `sake-advapi32` が扱う。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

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

/// 求めた水準の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LevelNumber(pub u32);

/// 求めた種類の番号 (TOKEN_TYPE)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KindNumber(pub u32);

impl KindNumber {
    /// DuplicateToken の作る種類 (TokenImpersonation)。
    pub const IMPERSONATION: KindNumber = KindNumber(2);
}

/// 複製の求める形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Duplicate {
    /// なりすましのトークンを作るか。
    impersonation: bool,
    /// 求めた水準。
    level: Level,
}

impl Duplicate {
    /// 番号で求めた形。
    ///
    /// # 契約
    /// - 拒む: 種類が 1 と 2 の外は [`Refusal::Parameter`]、他で水準が 3 を超えれば [`Refusal::Level`] (ハンドルより先に調べる)
    /// - 後: 求めた形 @kani(token_duplicate) @test(sake::guests imperson::the_default_host_matches_windows)
    pub const fn requested(level: LevelNumber, kind: KindNumber) -> Result<Duplicate, Refusal> {
        let impersonation = match kind.0 {
            1 => false,
            2 => true,
            _ => return Err(Refusal::Parameter),
        };
        match Level::from_number(level.0) {
            Some(level) => Ok(Duplicate { impersonation, level }),
            None => Err(Refusal::Level),
        }
    }

    /// トークン `source` を複製したトークンの種類。
    ///
    /// # 契約
    /// - 拒む: TOKEN_DUPLICATE が無ければ [`Refusal::Denied`]。なりすましのトークンからは、その水準より高いなりすましと、
    ///   匿名と識別の水準からのプロセスのトークンは [`Refusal::Level`]
    /// - 後: 求めた種類と水準 @kani(token_duplicate) @test(sake::guests imperson::the_default_host_matches_windows)
    pub fn of(self, source: Token) -> Result<Kind, Refusal> {
        if !source.rights.duplicate() {
            return Err(Refusal::Denied);
        }
        match source.kind {
            Kind::Impersonation(held) if (self.impersonation && self.level > held) || (!self.impersonation && held < Level::Impersonation) => Err(Refusal::Level),
            Kind::Primary | Kind::Impersonation(_) => Ok(if self.impersonation { Kind::Impersonation(self.level) } else { Kind::Primary }),
        }
    }
}

/// DuplicateTokenEx に渡した権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked(pub u32);

impl Asked {
    /// 複製の元の権利が `source` のときの、複製の権利。
    ///
    /// # 契約
    /// - 後: 0 は元と同じ、他は読み替えた権利 @kani(token_rights) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn over(self, source: Rights) -> Rights {
        if self.0 == 0 { source } else { Rights::granted(self.0) }
    }

    /// スレッドのなりすまし `worn` を開いたトークン。
    ///
    /// # 契約
    /// - 拒む: なりすましていなければ [`Refusal::NoToken`]、権利を何も求めなければ [`Refusal::Denied`]
    /// - 後: なりすましの水準のトークン @kani(token_thread) @test(sake::guests imperson::the_default_host_matches_windows)
    pub const fn open(self, worn: Option<Worn>) -> Result<Token, Refusal> {
        match worn {
            None => Err(Refusal::NoToken),
            Some(_) if self.0 == 0 => Err(Refusal::Denied),
            Some(worn) => Ok(Token { rights: Rights::granted(self.0), kind: Kind::Impersonation(worn.level()) }),
        }
    }
}

/// スレッドのハンドルの権利。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThreadRights(pub u32);

impl ThreadRights {
    /// スレッドのトークンを開けるか (THREAD_QUERY_INFORMATION か THREAD_QUERY_LIMITED_INFORMATION)。
    ///
    /// # 契約
    /// - 後: どちらかの旗の有無 @kani(token_thread) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn opens_token(self) -> bool {
        self.0 & THREAD_QUERY != 0
    }
}

/// TokenType。
const TYPE: u32 = 8;
/// TokenImpersonationLevel。
const IMPERSONATION_LEVEL: u32 = 9;
/// TokenElevationType。
const ELEVATION_TYPE: u32 = 18;
/// TokenElevation。
const ELEVATION: u32 = 20;
/// TokenIntegrityLevel。
const INTEGRITY_LEVEL: u32 = 25;
/// 整合性の水準の中 (SECURITY_MANDATORY_MEDIUM_RID、管理者に上げていない利用者)。
const MEDIUM: u32 = 0x2000;
/// 整合性の水準の高 (SECURITY_MANDATORY_HIGH_RID、管理者に上げた利用者)。
const HIGH: u32 = 0x3000;
/// 整合性の水準の答え (TOKEN_MANDATORY_LABEL と SID) の大きさ。
pub const LABEL_LEN: u32 = 20;
/// DWORD の答えの大きさ。
pub const DWORD_LEN: u32 = 4;

/// GetTokenInformation の問い。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Question {
    /// 種類 (TOKEN_INFORMATION_CLASS)。
    pub class: u32,
    /// 置き場の大きさ。
    pub length: u32,
    /// 管理者に上げたプロセスか。
    pub elevated: bool,
}

/// GetTokenInformation の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// 値を書いて TRUE。
    Value(u32),
    /// この水準の [`Label::words`] を書いて TRUE。
    Label(u32),
    /// 値を書かずに要る大きさを書いて FALSE と ERROR_INSUFFICIENT_BUFFER。
    Short(u32),
    /// 何も書かずに FALSE と ERROR_ACCESS_DENIED。
    Denied,
    /// 何も書かずに FALSE と ERROR_INVALID_PARAMETER (プロセスのトークンのなりすましの水準)。
    NotImpersonation,
}

impl Token {
    /// 問い `question` の答え。昇格の種類は上げていなければ 3・上げていれば 2、昇格したかは 0・1、水準は 0x2000・0x3000。
    ///
    /// # 契約
    /// - 拒む: 測っていない種類は `None`
    /// - 後: TOKEN_QUERY が無ければ [`Answer::Denied`]、プロセスのトークンの水準は [`Answer::NotImpersonation`]、要る大きさに
    ///   足りなければ [`Answer::Short`] (guest/token.golden・guest/tokenlevel.golden・guest/runas.golden・guest/imperson.golden)
    ///   @kani(token_answers) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn answer(self, question: Question) -> Option<Answer> {
        let Question { class, length, elevated } = question;
        if !matches!(class, TYPE | IMPERSONATION_LEVEL | ELEVATION_TYPE | ELEVATION | INTEGRITY_LEVEL) {
            return None;
        }
        if !self.rights.query() {
            return Some(Answer::Denied);
        }
        let value = match class {
            TYPE => match self.kind {
                Kind::Primary => 1,
                Kind::Impersonation(_) => 2,
            },
            IMPERSONATION_LEVEL => match self.kind {
                Kind::Primary => return Some(Answer::NotImpersonation),
                Kind::Impersonation(level) => level.number(),
            },
            ELEVATION_TYPE => {
                if elevated { 2 } else { 3 }
            }
            ELEVATION => {
                if elevated { 1 } else { 0 }
            }
            _ => {
                return Some(if length < LABEL_LEN { Answer::Short(LABEL_LEN) } else { Answer::Label(if elevated { HIGH } else { MEDIUM }) });
            }
        };
        Some(if length < DWORD_LEN { Answer::Short(DWORD_LEN) } else { Answer::Value(value) })
    }
}

/// 整合性の水準の答えを置く場所と水準。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Label {
    /// 置き場の番地。
    pub buffer: u32,
    /// 整合性の水準。
    pub level: u32,
}

impl Label {
    /// 置き場に書く TOKEN_MANDATORY_LABEL と SID の語。
    ///
    /// # 契約
    /// - 後: SID の番地 (置き場の 8 バイト先)、属性 SE_GROUP_INTEGRITY | SE_GROUP_INTEGRITY_ENABLED (0x60)、S-1-16-水準の SID
    ///   (版 1・部分 1 つ・権限 16・部分) @kani(token_label) @test(sake::guests tokenlevel::the_default_host_matches_windows)
    #[must_use]
    pub const fn words(self) -> [u32; 5] {
        [self.buffer.wrapping_add(8), 0x60, u32::from_le_bytes([1, 1, 0, 0]), u32::from_le_bytes([0, 0, 0, 16]), self.level]
    }
}
