//! トークンの複製 (`DuplicateToken`・`DuplicateTokenEx`)。

use sake_kernel32_core::handles::Object;
use sake_winapi::args::{AccessMask, Handle, InfoClass};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::{HandleOut, SecurityIn};
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use super::{Tokens, denied, failed, refused};
use crate::cases::Advapi32Case;
use crate::token::{Asked, AttributeFields, Duplicate, KindNumber, LevelNumber, Refusal, Rights, Token};

impl Tokens<'_> {
    /// トークン `from` を `requested` の形で、権利 `rights` (元の権利から決める) のハンドルに複製する。
    ///
    /// 受け取り先・形の拒み・開いていないハンドル・[`Duplicate::of`] の拒みの順に調べる (guest/imperson.golden の order.*)。トークンで
    /// ない開いたハンドルも ERROR_INVALID_HANDLE。
    fn duplicated(&mut self, from: Handle, requested: Result<Duplicate, Refusal>, rights: impl Fn(Rights) -> Rights, out: HandleOut) -> Result<Answer, Halt> {
        if let Err(answer) = self.cleared(out)? {
            return Ok(answer);
        }
        let requested = match requested {
            Ok(requested) => requested,
            Err(refusal) => return Ok(denied(refusal)),
        };
        let Some(Object::Token(held, kind)) = self.threads.handles().get(from) else { return Ok(failed(WinError::INVALID_HANDLE)) };
        match requested.of(Token { rights: held, kind }) {
            Ok(kind) => self.give(Token { rights: rights(held), kind }, out),
            Err(refusal) => Ok(denied(refusal)),
        }
    }
}

/// `DuplicateToken(トークン, 水準, 受け取り先)`。
///
/// # 契約
/// - 拒む: ハンドルの表が尽きたら `Exhausted`
/// - 後: 水準のなりすましのトークン (権利は TOKEN_QUERY と TOKEN_IMPERSONATE)。できなければ理由の誤りで FALSE @test(a_copy_keeps_the_asked_shape) @test(sake::guests imperson::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn duplicate_token(mut tokens: Tokens<'_>, (from, level, out): (Handle, InfoClass, HandleOut)) -> Result<Answer, Halt> {
    let requested = Duplicate::requested(LevelNumber(level.0), KindNumber::IMPERSONATION);
    tokens.duplicated(from, requested, |_| Rights::COPIED, out)
}

/// `DuplicateTokenEx(トークン, 権利, 属性, 水準, 種類, 受け取り先)`。
///
/// 記述子と継ぐかの欄は番地の幅の所にある。Windows は継ぐかの欄から読む (guest/rawptrk.golden の DuplicateTokenEx.attributes)。
///
/// # 契約
/// - 拒む: 読めない属性は `Fault`、記述子のある属性は `Refused`、ハンドルの表が尽きたら `Exhausted`
/// - 後: 求めた種類・水準・権利 (0 は元と同じ) のトークン。できなければ理由の誤りで FALSE @test(a_copy_keeps_the_asked_shape) @test(sake::guests imperson::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn duplicate_token_ex(mut tokens: Tokens<'_>, (from, access, attributes, level, kind, out): (Handle, AccessMask, SecurityIn, InfoClass, InfoClass, HandleOut)) -> Result<Answer, Halt> {
    if !attributes.is_null() {
        let fields = AttributeFields::of(attributes.at().get(), attributes.width() == Word::Wide);
        tokens.guest.read::<4>(Va::new(fields.inherit))?;
        let descriptor = Va::new(fields.descriptor);
        let given = match attributes.width() {
            Word::Narrow => tokens.guest.read::<4>(descriptor)? != [0; 4],
            Word::Wide => tokens.guest.read::<8>(descriptor)? != [0; 8],
        };
        if given {
            return Err(refused(Advapi32Case::TokenAttributes));
        }
    }
    let requested = Duplicate::requested(LevelNumber(level.0), KindNumber(kind.0));
    tokens.duplicated(from, requested, |held| Asked(access.0).over(held), out)
}
