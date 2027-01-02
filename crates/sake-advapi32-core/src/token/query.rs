//! GetTokenInformation の答え。

use sake_winapi::word::Word;
use super::{Kind, Token};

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
/// x64 の整合性の水準の答えの大きさ (SID の番地が 8 バイトで、詰め物が 4 バイト)。
const WIDE_LABEL_LEN: u32 = 28;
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
    /// 番地が 8 バイトの呼び出しか。
    pub word: Word,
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
        let Question { class, length, elevated, word } = question;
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
                let needed = Label::len(word);
                return Some(if length < needed { Answer::Short(needed) } else { Answer::Label(if elevated { HIGH } else { MEDIUM }) });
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
    /// 答えの大きさ。
    ///
    /// # 契約
    /// - 後: 32 ビットは 20、x64 は 28 @test(sake::guests x64tokenlevel::the_default_host_matches_windows)
    #[must_use]
    pub const fn len(word: Word) -> u32 {
        if word.is_wide() { WIDE_LABEL_LEN } else { LABEL_LEN }
    }

    /// 書く番地と、そこに書く語。x64 は SID の番地が 8 バイトで、SID は 16 バイト目から。詰め物は書かない。
    ///
    /// # 契約
    /// - 後: 番地は置き場の SID の位置を指し、SID は [`Label::words`] のもの @test(sake::guests x64tokenlevel::the_default_host_matches_windows)
    #[must_use]
    pub fn places(self, word: Word) -> Vec<(u32, Vec<u32>)> {
        let [pointer, attributes, head, authority, level] = self.words();
        if word.is_wide() {
            vec![(self.buffer, vec![self.buffer.wrapping_add(16), 0, attributes]), (self.buffer.wrapping_add(16), vec![head, authority, level])]
        } else {
            vec![(self.buffer, vec![pointer, attributes, head, authority, level])]
        }
    }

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

/// SECURITY_ATTRIBUTES の欄の番地。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttributeFields {
    /// lpSecurityDescriptor の番地。
    pub descriptor: u32,
    /// bInheritHandle の番地。
    pub inherit: u32,
}

impl AttributeFields {
    /// 属性 `at` の欄。記述子は番地の幅の所、継ぐかはその次の番地の幅の所にある。
    ///
    /// # 契約
    /// - 後: 32 ビットは 4 と 8、x64 は 8 と 16 バイト目 @test(sake::guests x64imperson::the_default_host_matches_windows) @test(sake::guests imperson::the_default_host_matches_windows)
    #[must_use]
    pub const fn of(at: u32, word: Word) -> Self {
        let word = if word.is_wide() { 8 } else { 4 };
        Self { descriptor: at.wrapping_add(word), inherit: at.wrapping_add(word).wrapping_add(word) }
    }
}
