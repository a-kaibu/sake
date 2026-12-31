//! アクセスの判定の関数 (advapi32 の `AccessCheck`・`MapGenericMask`・`AreAllAccessesGranted`・`AreAnyAccessesGranted`、
//! guest/accesscheck.golden)。
//!
//! AccessCheck の調べる順: 引数の番地 (998)、総称の権利 (1360)、トークン (6・5・1309・1346)、記述子 (1338・998・1305)、定義の無い
//! 権利 (拒む)、ACCESS_SYSTEM_SECURITY (1314)、特権の組の大きさ (122)、一覧の項目。

#[cfg(test)]
mod tests;

use sake_kernel32_core::handles::{Handles, Object};
use sake_winapi::args::{AccessMask, Handle, Psd, Psid};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, OrFault as _, Va};
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::Word;

use super::{Asked, Desired, Guarded, Held, Mapping, decide};
use crate::acl::memory::read_acl;
use crate::cases::Advapi32Case;
use crate::descriptor::{At, Head, List, Principal, REVISION};
use crate::sid::memory::read_valid;
use crate::token::{Kind, Level};

/// 特権を一つ持つ PRIVILEGE_SET の大きさ。特権を使わない判定でも、これより小さい組は受け取らない。
const PRIVILEGE_SET: u32 = 20;
/// PRIVILEGE_SET の数の後の旗の位置。
const CONTROL_AT: u32 = 4;
/// 疑似ハンドル -6 (GetCurrentThreadEffectiveToken)。これ以上は疑似ハンドルのトークン。
const EFFECTIVE_TOKEN: u32 = 0xFFFF_FFFA;

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 触れたものか、触れられない番地の ERROR_NOACCESS。
fn reached<T>(done: Result<T, Halt>) -> Result<Result<T, WinError>, Halt> {
    Ok(done.or_fault()?.map_err(|fault| WinError::of_buffer(fault, Side::Out)))
}

/// 判定の関数の借りるもの。
pub struct Judging<'a> {
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
    /// 番地で指す形の記述子の欄の幅。
    pub word: Word,
    /// ハンドルの表。
    pub handles: &'a Handles,
    /// 管理者に上げたプロセスか。
    pub elevated: bool,
}

/// AccessCheck の受け取り先。
#[derive(Clone, Copy)]
struct Outputs {
    privileges: Va,
    size: Va,
    granted: Va,
    status: Va,
}

/// 記述子の所有者の SID と許可の一覧。
struct Read {
    owner: Vec<u8>,
    dacl: Option<Vec<u8>>,
}

/// 種類 `kind` のトークンを判定に使えない訳。
///
/// # 契約
/// - 後: プロセスのトークンは ERROR_NO_IMPERSONATION_TOKEN、匿名の水準は ERROR_BAD_IMPERSONATION_LEVEL、識別の水準以上は `None`
///   @test(only_impersonation_tokens_are_judged) @test(sake::guests accesscheck::the_default_host_matches_windows)
const fn unusable(kind: Kind) -> Option<WinError> {
    match kind {
        Kind::Primary => Some(WinError::NO_IMPERSONATION_TOKEN),
        Kind::Impersonation(Level::Anonymous) => Some(WinError::BAD_IMPERSONATION_LEVEL),
        Kind::Impersonation(Level::Identification | Level::Impersonation | Level::Delegation) => None,
    }
}

impl Judging<'_> {
    /// 番地の引数を触れる順に確かめ、特権の組の大きさと写像を読む。
    ///
    /// # 契約
    /// - 拒む: 書けない成否の受け取り先
    /// - 後: 触れられない番地は ERROR_NOACCESS。大きさの足りる特権の組には数 0 を書き、大きさと写像を返す @test(sake::guests accesscheck::the_default_host_matches_windows)
    fn outputs(&mut self, out: Outputs, mapping: Va) -> Result<Result<(u32, Mapping), WinError>, Halt> {
        let size = match reached(self.guest.words(out.size))? {
            Ok([size]) => size,
            Err(error) => return Ok(Err(error)),
        };
        // 成否の受け取り先が書けないと Windows は利用者の番地で例外を起こす。その前に何を書くかは測っていない。
        refuse_fault(self.guest.writable(out.status, 4), Advapi32Case::UnwritableAccessStatus)?;
        for (at, len) in [(out.privileges, if size >= PRIVILEGE_SET { 8 } else { 0 }), (out.size, 4), (out.granted, 4)] {
            if let Err(error) = reached(self.guest.writable(at, len))? {
                return Ok(Err(error));
            }
        }
        let mapping = match reached(self.guest.words(mapping))? {
            Ok(words) => Mapping::of(words),
            Err(error) => return Ok(Err(error)),
        };
        if size >= PRIVILEGE_SET {
            refuse_fault(self.guest.write_words(out.privileges, &[0]), Advapi32Case::UnwritableReceiver)?;
        }
        Ok(Ok((size, mapping)))
    }

    /// 判定に使えないトークンなら、その訳。
    ///
    /// # 契約
    /// - 拒む: 疑似ハンドル
    /// - 後: トークンでないハンドルは ERROR_INVALID_HANDLE、TOKEN_QUERY の無いハンドルは ERROR_ACCESS_DENIED、他は [`unusable`]
    ///   @test(only_impersonation_tokens_are_judged) @test(sake::guests accesscheck::the_default_host_matches_windows)
    fn untrusted(&self, token: Handle) -> Result<Option<WinError>, Halt> {
        if token.0 >= EFFECTIVE_TOKEN {
            return Err(refused(Advapi32Case::PseudoTokenAccess));
        }
        Ok(match self.handles.get(token) {
            Some(Object::Token(rights, kind)) if rights.query() => unusable(kind),
            Some(Object::Token(..)) => Some(WinError::ACCESS_DENIED),
            Some(_) | None => Some(WinError::INVALID_HANDLE),
        })
    }

    /// 番地 `at` の記述子を読む。
    ///
    /// # 契約
    /// - 拒む: 読めない所有者や一覧、4 GiB より先を指す番地
    /// - 後: 所有者の SID と、あれば許可の一覧 (NULL の一覧は無いのと同じ)。NULL と、所有者か組の無い記述子は ERROR_INVALID_SECURITY_DESCR、触れられない
    ///   記述子は ERROR_NOACCESS、版の違いは ERROR_UNKNOWN_REVISION @test(a_missing_list_grants_what_is_asked) @test(sake::guests accesscheck::the_default_host_matches_windows)
    fn described(&mut self, at: Va) -> Result<Result<Read, WinError>, Halt> {
        if at.get() == 0 {
            return Ok(Err(WinError::INVALID_SECURITY_DESCR));
        }
        let mut head = match reached(self.guest.read(at))? {
            Ok(bytes) => Head::read(bytes),
            Err(error) => return Ok(Err(error)),
        };
        // x64 の番地で指す形は 40 バイト。
        if self.word == Word::Wide && !head.relative() {
            head = match reached(self.guest.read(at))? {
                Ok(bytes) => Head::read_wide(bytes).ok_or_else(|| refused(Advapi32Case::DescriptorAddress))?,
                Err(error) => return Ok(Err(error)),
            };
        }
        if head.revision != REVISION {
            return Ok(Err(WinError::UNKNOWN_REVISION));
        }
        let base = At(at.get());
        let owner = head.principal(base, Principal::Owner);
        if owner == 0 || head.principal(base, Principal::Group) == 0 {
            return Ok(Err(WinError::INVALID_SECURITY_DESCR));
        }
        let owner = read_valid(&mut self.guest, Psid(owner))?.ok_or_else(|| refused(Advapi32Case::UnmeasuredAccess))?;
        let dacl = match head.list(base, List::Dacl) {
            None | Some(0) => None,
            Some(list) => Some(read_acl(&mut self.guest, Va::new(list))?.ok_or_else(|| refused(Advapi32Case::UnmeasuredAccess))?),
        };
        Ok(Ok(Read { owner, dacl }))
    }

    /// 権利 `granted` と成否を書く。
    fn told(&mut self, out: Outputs, granted: Option<u32>) -> Result<(), Halt> {
        let (mask, status) = match granted {
            None => (0, 0),
            Some(granted) => (granted, 1),
        };
        refuse_fault(self.guest.write_words(out.granted, &[mask]), Advapi32Case::UnwritableReceiver)?;
        refuse_fault(self.guest.write_words(out.status, &[status]), Advapi32Case::UnwritableReceiver)
    }

    /// 権利を与えない答え。最後のエラーを `error` にする。
    fn denied(&mut self, out: Outputs, error: WinError) -> Result<Answer, Halt> {
        self.told(out, None)?;
        Ok(Answer::fail(error, 1))
    }
}

/// `AccessCheck(記述子, トークン, 求める権利, 写像, 特権の組, 大きさ, 与えた権利の出力先, 成否の出力先)`。
///
/// # 契約
/// - 拒む: 測っていない組み合わせ
/// - 後: 引数とトークンと記述子はモジュールの説明の順に確かめて FALSE。[`decide`] の答えを書いて TRUE で、拒めば最後のエラーを ERROR_ACCESS_DENIED にし、
///   与えれば最後のエラーを変えない (guest/accesscheck.golden) @test(a_missing_list_grants_what_is_asked) @test(only_impersonation_tokens_are_judged) @test(sake::guests accesscheck::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn access_check(
    mut judging: Judging<'_>,
    (descriptor, token, desired, mapping, privileges, size, granted, status): (Psd, Handle, AccessMask, Va, Va, Va, Va, Va),
) -> Result<Answer, Halt> {
    let out = Outputs { privileges, size, granted, status };
    let (size, mapping) = match judging.outputs(out, mapping)? {
        Ok(read) => read,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let desired = Desired(desired.0);
    let asked = desired.asked();
    if asked == Asked::Generic {
        return Ok(Answer::fail(WinError::GENERIC_NOT_MAPPED, 0));
    }
    if let Some(error) = judging.untrusted(token)? {
        return Ok(Answer::fail(error, 0));
    }
    let read = match judging.described(Va::new(descriptor.0))? {
        Ok(read) => read,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    match asked {
        Asked::Undefined if size < PRIVILEGE_SET => return Err(refused(Advapi32Case::ShortUndefinedAccess)),
        Asked::Undefined => return judging.denied(out, WinError::ACCESS_DENIED),
        Asked::SystemSecurity if judging.elevated => return Err(refused(Advapi32Case::ElevatedSystemSecurity)),
        Asked::SystemSecurity => return judging.denied(out, WinError::PRIVILEGE_NOT_HELD),
        Asked::Generic | Asked::Listed => {}
    }
    if size < PRIVILEGE_SET {
        refuse_fault(judging.guest.write_words(out.size, &[PRIVILEGE_SET]), Advapi32Case::UnwritableReceiver)?;
        return Ok(Answer::fail(WinError::INSUFFICIENT_BUFFER, 0));
    }
    let guarded = Guarded { owner: &read.owner, dacl: read.dacl.as_deref() };
    let decision = decide(guarded, desired, mapping, judging.elevated).map_err(|_| refused(Advapi32Case::UnmeasuredAccess))?;
    refuse_fault(judging.guest.write_words(out.privileges.wrapping_add(CONTROL_AT), &[0]), Advapi32Case::UnwritableReceiver)?;
    if !decision.status {
        return judging.denied(out, WinError::ACCESS_DENIED);
    }
    judging.told(out, Some(decision.granted))?;
    Ok(Answer::new(1))
}

/// `MapGenericMask(旗の番地, 写像の番地)`。
///
/// # 契約
/// - 拒む: 触れられない番地は `Fault`
/// - 後: 旗の総称の権利を [`Mapping::map`] で読み替えて書き戻し、最後のエラーを変えない。総称の権利が無ければ写像を読まない
///   (guest/accesscheck.golden の map、guest/rawptrk.golden の MapGenericMask) @test(a_mask_is_mapped_in_place) @test(sake::guests accesscheck::the_default_host_matches_windows) @test(sake::guests rawptrk::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn map_generic_mask(mut guest: Guest<'_>, (mask_at, mapping_at): (Va, Va)) -> Result<Answer, Halt> {
    let [mask] = guest.words(mask_at)?;
    let mapping = if Desired(mask).asked() == Asked::Generic { guest.words(mapping_at)? } else { [0; 4] };
    guest.write_words(mask_at, &[Mapping::of(mapping).map(mask)])?;
    Ok(Answer::new(0))
}

/// `AreAllAccessesGranted(持つ権利, 問う権利)`。
///
/// # 契約
/// - 後: [`Held::all`] を返し、最後のエラーを変えない @test(a_mask_is_mapped_in_place) @test(sake::guests accesscheck::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub fn are_all_accesses_granted(_guest: Guest<'_>, (granted, desired): (AccessMask, AccessMask)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(Held(granted.0).all(Desired(desired.0)))))
}

/// `AreAnyAccessesGranted(持つ権利, 問う権利)`。
///
/// # 契約
/// - 後: [`Held::any`] を返し、最後のエラーを変えない @test(a_mask_is_mapped_in_place) @test(sake::guests accesscheck::the_default_host_matches_windows)
///
/// # Errors
///
/// 止まらない。
pub fn are_any_accesses_granted(_guest: Guest<'_>, (granted, desired): (AccessMask, AccessMask)) -> Result<Answer, Halt> {
    Ok(Answer::new(u32::from(Held(granted.0).any(Desired(desired.0)))))
}
