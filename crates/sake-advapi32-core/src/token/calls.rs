//! トークンの関数 (advapi32 の `OpenProcessToken`・`GetTokenInformation`・`ImpersonateSelf`・`OpenThreadToken`・`RevertToSelf`・
//! `DuplicateToken`・`DuplicateTokenEx`)。
//!
//! sake のプロセスのトークンは、Windows 実機 808 の管理者に上げていない普段の利用者 (UAC の分けたトークン) と同じものを見せる
//! (guest/token.golden、[`crate::sid::token`] の所属と同じ利用者): 昇格の種類 (TokenElevationType) は TokenElevationTypeLimited (3)、
//! 昇格したか (TokenElevation) は 0。管理者に上げて起こしたプロセス (shell32 の ShellExecuteExA の runas、UAC の確認は「はい」) は、
//! 808 で「はい」を押して起こした子と同じ TokenElevationTypeFull (2)・昇格した (1) (guest/runas.golden の child type・elevation)。
//!
//! なりすまし (guest/imperson.golden): 匿名と識別の水準の間は、他の物を開く呼び出し (ファイル・プロセスのトークン) が
//! ERROR_BAD_IMPERSONATION_LEVEL で拒まれる。sake はこの拒みをファイルなどの全ての入口で再現する仕組みを持たないので、その二つの
//! 水準の ImpersonateSelf は [`Advapi32Case::LowImpersonation`] で止まる。
//!
//! 疑似ハンドル -4 (プロセス)・-5 (スレッド)・-6 (どちらか効く方) は GetTokenInformation だけが受け、複製は ERROR_INVALID_HANDLE。

mod duplicate;
#[cfg(test)]
pub(crate) mod tests;

pub use self::duplicate::{duplicate_token, duplicate_token_ex};

use kome::ThreadId;
use sake_kernel32_core::handles::{Handles, Object, ThreadRef};
use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{AccessMask, Bool32, Capacity, Handle, InfoClass};
use sake_winapi::error::{Side, WinError};
use sake_winapi::guest::{Guest, OrFault, Va};
use sake_winapi::portable::HandleOut;
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::Word;

use super::{Asked, DWORD_LEN, Kind, Label, Level, Question, Refusal, Rights, ThreadRights, Token, Worn};
use crate::cases::Advapi32Case;

/// TokenIntegrityLevel。
const INTEGRITY_LEVEL: u32 = 25;
/// 閉じたハンドルに整合性の水準を問うたときに、書いた大きさの受け取り先へ書かれる値 (64 ビットの Windows の、空の大きさ 0 から
/// 32 ビットの形との差の 8 を引いた値)。
const CLOSED_LABEL_LEN: u32 = 0xFFFF_FFF8;
/// GetCurrentProcess の疑似ハンドル。
const CURRENT_PROCESS: Handle = Handle(0xFFFF_FFFF);
/// GetCurrentThread の疑似ハンドル。
const CURRENT_THREAD: Handle = Handle(0xFFFF_FFFE);
/// GetCurrentProcessToken の疑似ハンドル。
pub(crate) const PROCESS_TOKEN: Handle = Handle(0xFFFF_FFFC);
/// GetCurrentThreadToken の疑似ハンドル。
pub(crate) const THREAD_TOKEN: Handle = Handle(0xFFFF_FFFB);
/// GetCurrentThreadEffectiveToken の疑似ハンドル。
pub(crate) const EFFECTIVE_TOKEN: Handle = Handle(0xFFFF_FFFA);

/// ハンドルの表と、スレッドのなりすまし。
pub trait Threads {
    /// ハンドルの表。
    fn handles(&mut self) -> &mut Handles;

    /// 番号 `id` の生きているスレッド。
    fn numbered(&self, id: u32) -> Option<ThreadId>;

    /// スレッド `thread` のなりすまし。終わったスレッドは `None`。
    fn worn(&self, thread: ThreadId) -> Option<Worn>;

    /// スレッド `thread` だけのなりすましを `worn` にする (`None` は戻す)。終わったスレッドには何もしない。
    fn wear(&mut self, thread: ThreadId, worn: Option<Worn>);
}

/// トークンの関数が借りるもの。
pub struct Tokens<'a> {
    /// 呼んだプロセスのメモリ。
    pub guest: Guest<'a>,
    /// ハンドルの表とスレッドのなりすまし。
    pub threads: &'a mut dyn Threads,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// 管理者に上げたプロセスか。
    pub elevated: bool,
    /// 呼んだプログラムの番地の幅。
    pub word: Word,
}

/// 理由 `case` で止まる。
fn refused(case: Advapi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// 最後のエラーを `error` にして FALSE。
pub(crate) const fn failed(error: WinError) -> Answer {
    Answer::fail(error, 0)
}

/// 拒みの理由の Windows の誤りの答え。
const fn denied(refusal: Refusal) -> Answer {
    failed(match refusal {
        Refusal::Parameter => WinError::INVALID_PARAMETER,
        Refusal::Level => WinError::BAD_IMPERSONATION_LEVEL,
        Refusal::Denied => WinError::ACCESS_DENIED,
        Refusal::NoToken => WinError::NO_TOKEN,
    })
}

impl Tokens<'_> {
    /// 受け取り先を確かめる。32 ビットの呼び出しは 0 を書き、x64 の呼び出しは中身を変えない (guest/x64outs.golden の token.null)。
    /// 書けなければ、内側の `Err` が FALSE と触れられないバッファの誤りの答え。
    ///
    /// Windows はトークンのハンドルを返す呼び出しで、他の引数より先に受け取り先を確かめる (guest/rawptrk.golden の *.out)。
    fn cleared(&mut self, out: HandleOut) -> Result<Result<(), Answer>, Halt> {
        let checked = if out.is_narrow() { self.guest.write_words(out.at(), &[0]) } else { self.guest.writable(out.at(), 8) };
        Ok(match checked.or_fault()? {
            Ok(()) => Ok(()),
            Err(fault) => Err(failed(WinError::of_buffer(fault, Side::Out))),
        })
    }

    /// トークン `token` のハンドルを足して、`out` に書いて TRUE (最後のエラーは変えない)。
    fn give(&mut self, token: Token, out: HandleOut) -> Result<Answer, Halt> {
        let handle = self.threads.handles().insert(Object::Token(token.rights, token.kind)).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
        refuse_fault(self.guest.write(out.at(), &out.encoded(handle.0)), Advapi32Case::UnwritableReceiver)?;
        Ok(Answer::new(1))
    }

    /// ハンドル `token` の指すトークン (疑似ハンドルを含む)。内側の `Err` は中身を読めない訳で、開いていないハンドルは
    /// ERROR_INVALID_HANDLE、なりすましていないスレッドの -5 は ERROR_NO_TOKEN。
    fn queried(&mut self, token: Handle) -> Result<Result<Token, WinError>, Halt> {
        let primary = Token { rights: Rights::granted(0x0200_0000), kind: Kind::Primary };
        let worn = self.threads.worn(self.thread).map(|worn| Token { kind: Kind::Impersonation(worn.level()), ..primary });
        Ok(match token {
            PROCESS_TOKEN => Ok(primary),
            THREAD_TOKEN => worn.ok_or(WinError::NO_TOKEN),
            EFFECTIVE_TOKEN => Ok(worn.absent(Absent::Omitted, primary)),
            _ => match self.threads.handles().get(token) {
                Some(Object::Token(rights, kind)) => Ok(Token { rights, kind }),
                Some(_) => return Err(refused(Advapi32Case::NotToken)),
                None => Err(WinError::INVALID_HANDLE),
            },
        })
    }

    /// 番地 `at` に語 `words` を書く。書けない番地の答えは測っていない。
    fn told(&mut self, at: Va, words: &[u32]) -> Result<(), Halt> {
        refuse_fault(self.guest.write_words(at, words), Advapi32Case::UnwritableReceiver)
    }
}

/// `OpenProcessToken(プロセス, 権利, 受け取り先)`。
///
/// # 契約
/// - 拒む: 自分の疑似ハンドルと NULL の他のプロセスは `Refused`、ハンドルの表が尽きたら `Exhausted`
/// - 後: 自分の疑似ハンドルは新しいトークンのハンドルを書いて TRUE で最後のエラーを変えない。NULL は受け取り先を先に確かめて FALSE と
///   ERROR_INVALID_HANDLE @test(an_opened_token_has_the_asked_rights) @test(sake::guests token::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn open_process_token(mut tokens: Tokens<'_>, (process, access, out): (Handle, AccessMask, HandleOut)) -> Result<Answer, Halt> {
    if let Err(answer) = tokens.cleared(out)? {
        return Ok(answer);
    }
    match process {
        Handle(0) => Ok(failed(WinError::INVALID_HANDLE)),
        CURRENT_PROCESS => tokens.give(Token { rights: Rights::granted(access.0), kind: Kind::Primary }, out),
        _ => Err(refused(Advapi32Case::OtherProcessToken)),
    }
}

/// `GetTokenInformation(トークン, 種類, 置き場, 大きさ, 書いた大きさ)`。
///
/// # 契約
/// - 拒む: トークンでない開いたハンドル、[`Token::answer`] の測っていない種類、書けない置き場は `Refused`
/// - 後: [`Token::answer`] の値か [`Label::words`] を書いて書いた大きさと TRUE (最後のエラーを変えない)。小さい大きさは要る大きさだけ
///   書いて FALSE と ERROR_INSUFFICIENT_BUFFER。権利の無いトークンは ERROR_ACCESS_DENIED、プロセスのトークンの水準は
///   ERROR_INVALID_PARAMETER。開いていないハンドルは、32 ビットの整合性の水準なら大きさに 0xFFFFFFF8 を書き、他 (x64 も、
///   guest/x64tokenlevel.golden の closed) は何も書かずに、FALSE と ERROR_INVALID_HANDLE @test(a_question_is_answered_as_far_as_it_fits)
///   @test(closed_and_pseudo_handles_are_told_apart) @test(sake::guests tokenlevel::the_default_host_matches_windows) @test(sake::guests imperson::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_token_information(mut tokens: Tokens<'_>, (token, class, buffer, length, written): (Handle, InfoClass, Va, Capacity, Va)) -> Result<Answer, Halt> {
    let wide = tokens.word == Word::Wide;
    let token = match tokens.queried(token)? {
        Ok(token) => token,
        Err(error) => {
            if error == WinError::INVALID_HANDLE && class.0 == INTEGRITY_LEVEL && !wide {
                tokens.told(written, &[CLOSED_LABEL_LEN])?;
            }
            return Ok(failed(error));
        }
    };
    let question = Question { class: class.0, length: length.0, elevated: tokens.elevated, wide };
    let (len, answer) = match token.answer(question).ok_or_else(|| refused(Advapi32Case::UnmeasuredTokenInformation))? {
        super::Answer::Value(value) => {
            tokens.told(buffer, &[value])?;
            (DWORD_LEN, Answer::new(1))
        }
        super::Answer::Label(level) => {
            for (at, words) in (Label { buffer: buffer.get(), level }).places(wide) {
                tokens.told(Va::new(at), &words)?;
            }
            (Label::len(wide), Answer::new(1))
        }
        super::Answer::Short(needed) => (needed, failed(WinError::INSUFFICIENT_BUFFER)),
        super::Answer::Denied => return Ok(failed(WinError::ACCESS_DENIED)),
        super::Answer::NotImpersonation => return Ok(failed(WinError::INVALID_PARAMETER)),
    };
    tokens.told(written, &[len])?;
    Ok(answer)
}

/// `ImpersonateSelf(水準)`。
///
/// # 契約
/// - 拒む: 匿名と識別の水準は `Refused` (モジュールの説明)
/// - 後: 3 を超える水準は ERROR_BAD_IMPERSONATION_LEVEL で FALSE で、今のなりすましはそのまま。他は呼んだスレッドをその水準で
///   なりすまさせて TRUE (最後のエラーは変えない) @test(a_thread_wears_and_reverts) @test(sake::guests imperson::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn impersonate_self(tokens: Tokens<'_>, (level,): (InfoClass,)) -> Result<Answer, Halt> {
    let Some(level) = Level::from_number(level.0) else { return Ok(failed(WinError::BAD_IMPERSONATION_LEVEL)) };
    let worn = Worn::at(level).ok_or_else(|| refused(Advapi32Case::LowImpersonation))?;
    tokens.threads.wear(tokens.thread, Some(worn));
    Ok(Answer::new(1))
}

/// `RevertToSelf()`。
///
/// # 契約
/// - 後: 呼んだスレッドのなりすましを戻して TRUE (なりすましていなくても。最後のエラーは変えない) @test(a_thread_wears_and_reverts) @test(sake::guests imperson::the_default_host_matches_windows)
///
/// # Errors
///
/// 無い。
pub fn revert_to_self(tokens: Tokens<'_>, (): ()) -> Result<Answer, Halt> {
    tokens.threads.wear(tokens.thread, None);
    Ok(Answer::new(1))
}

/// `OpenThreadToken(スレッド, 権利, 自分として開くか, 受け取り先)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドは `Refused`、ハンドルの表が尽きたら `Exhausted`
/// - 後: 受け取り先を先に確かめる。スレッドでないハンドルは ERROR_INVALID_HANDLE、問う権利の無いスレッドのハンドルは
///   ERROR_ACCESS_DENIED、なりすましていない (終わった) スレッドは ERROR_NO_TOKEN、権利を何も求めなければ ERROR_ACCESS_DENIED で
///   FALSE。他はなりすましのトークンのハンドル @test(only_a_wearing_thread_has_a_token) @test(sake::guests imperson::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn open_thread_token(mut tokens: Tokens<'_>, (thread, access, _as_self, out): (Handle, AccessMask, Bool32, HandleOut)) -> Result<Answer, Halt> {
    if let Err(answer) = tokens.cleared(out)? {
        return Ok(answer);
    }
    let thread = if thread == CURRENT_THREAD {
        Some(tokens.thread)
    } else {
        match tokens.threads.handles().get(thread) {
            Some(Object::Thread(ThreadRef { access, .. })) if !ThreadRights(access).opens_token() => return Ok(failed(WinError::ACCESS_DENIED)),
            Some(Object::Thread(ThreadRef { id, .. })) => tokens.threads.numbered(id),
            Some(Object::ChildThread(_)) => return Err(refused(Advapi32Case::ChildThreadToken)),
            Some(_) | None => return Ok(failed(WinError::INVALID_HANDLE)),
        }
    };
    let worn = match thread {
        Some(thread) => tokens.threads.worn(thread),
        None => None,
    };
    match Asked(access.0).open(worn) {
        Ok(token) => tokens.give(token, out),
        Err(refusal) => Ok(denied(refusal)),
    }
}
