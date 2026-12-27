//! トークンを開くときと複製するときの、求める権利と段階の決まり。

use super::{Kind, Level, Refusal, Rights, THREAD_QUERY, Token, Worn};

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
