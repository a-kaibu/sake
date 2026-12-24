//! プロセスのトークン (advapi32 の `OpenProcessToken`・`GetTokenInformation`)。
//!
//! sake のプロセスのトークンは、Windows 実機 808 の管理者に上げていない普段の利用者 (UAC の分けたトークン) と同じものを
//! 見せる (guest/token.golden、[`super::sid`] の所属と同じ利用者): 昇格の種類 (TokenElevationType) は
//! TokenElevationTypeLimited (3)、昇格したか (TokenElevation) は 0。管理者に上げて起こしたプロセス (shell32 の ShellExecuteExA の
//! runas、UAC の確認は「はい」) は、808 で「はい」を押して起こした子と同じ TokenElevationTypeFull (2)・昇格した (1)
//! (guest/runas.golden の child type・elevation)。
//!
//! Windows 実機で測った規則:
//!
//! - OpenProcessToken(自分の疑似ハンドル, TOKEN_QUERY) は新しいハンドルを書いて TRUE、最後のエラーを変えない。NULL の
//!   プロセスは受け取り先に 0 を書いて FALSE と ERROR_INVALID_HANDLE。
//! - GetTokenInformation は、大きさが 4 以上なら値と書いた大きさ 4 を書いて TRUE (最後のエラーを変えない)。小さい大きさ
//!   (NULL で 0 も) は値を書かずに書いた大きさ 4 を書いて FALSE と ERROR_INSUFFICIENT_BUFFER。閉じたハンドルは何も書かずに
//!   FALSE と ERROR_INVALID_HANDLE。
//! - 整合性の水準 (TokenIntegrityLevel、guest/tokenlevel.golden) は TOKEN_MANDATORY_LABEL の 20 バイト: SID の番地 (置き場の 8 バイト
//!   先)・属性 0x60・SID (S-1-16-水準)。水準は管理者に上げていなければ中 (0x2000)、上げていれば高 (0x3000)。20 に足りない大きさは
//!   何も書かずに要る大きさ 20 を書く。閉じたハンドルは大きさの受け取り先に 0xFFFFFFF8 (64 ビットの Windows の、空の大きさ 0 から
//!   32 ビットの形との差の 8 を引いた値) を書いて ERROR_INVALID_HANDLE。
//! - CloseHandle で閉じると TRUE (kernel32 の CloseHandle、最後のエラーを変えない)。

#[cfg(kani)]
mod proofs;

use crate::win::ctx::Capacity;
use crate::win::handles::Handle as KernelHandle;
use crate::win::args::{AccessMask, InfoClass};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::advapi32::Advapi32;
use crate::win::api::{Api, CURRENT_PROCESS, FALSE, TRUE, api, unsupported};
use crate::win::cases::Advapi32Case;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};

/// トークンの関数。
pub static APIS: [Api; 2] = [
    api!(Advapi32, "OpenProcessToken", typed open_process_token),
    api!(Advapi32, "GetTokenInformation", typed get_token_information),
];

/// TOKEN_QUERY。
const TOKEN_QUERY: u32 = 0x8;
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
const LABEL_LEN: u32 = 20;
/// 閉じたハンドルに整合性の水準を問うたときに、書いた大きさの受け取り先へ書かれる値。
const CLOSED_LABEL_LEN: u32 = 0xFFFF_FFF8;
/// TokenElevationTypeLimited (UAC の分けたトークンの、昇格していない側)。
const ELEVATION_TYPE_LIMITED: u32 = 3;
/// TokenElevationTypeFull (UAC の分けたトークンの、昇格した側)。
const ELEVATION_TYPE_FULL: u32 = 2;
/// 昇格の種類と昇格したかの大きさ (DWORD)。
const DWORD_LEN: u32 = 4;

/// GetTokenInformation の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Answer {
    /// 値を書いて TRUE。
    Value(u32),
    /// この水準の [`label_words`] を書いて TRUE。
    Label(u32),
    /// 値を書かずに FALSE と ERROR_INSUFFICIENT_BUFFER (要る大きさ)。
    Short(u32),
}

/// 権利 `access` で開いたトークンへの、種類 `class`・大きさ `length` の問いの答え (`elevated` は管理者に上げたプロセスか)。
/// 昇格の種類と昇格したかの大きさは 4、整合性の水準は 20。
///
/// # 契約
/// - 拒む: TOKEN_QUERY の無い権利、昇格の種類と昇格したかと整合性の水準の他の種類は (測っていない) `None`
/// - 後: 要る大きさに足りなければ [`Answer::Short`]、他は上げていなければ昇格の種類 3・昇格したか 0 (guest/token.golden)・水準 0x2000
///   (guest/tokenlevel.golden)、上げていれば 2・1 (guest/runas.golden の child)・0x3000 (scripts/ci/windows-2025/tokenlevel.diff) @kani(advapi_token_answer) @test(sake::guests token::the_default_host_matches_windows) @test(sake::guests runas::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32, u32, u32, bool) -> Option<Answer>)]
pub(super) const fn token_answer(access: u32, class: u32, length: u32, elevated: bool) -> Option<Answer> {
    if access & TOKEN_QUERY == 0 {
        return None;
    }
    let value = match (class, elevated) {
        (ELEVATION_TYPE, false) => ELEVATION_TYPE_LIMITED,
        (ELEVATION_TYPE, true) => ELEVATION_TYPE_FULL,
        (ELEVATION, false) => 0,
        (ELEVATION, true) => 1,
        (INTEGRITY_LEVEL, _) => {
            return Some(if length < LABEL_LEN { Answer::Short(LABEL_LEN) } else { Answer::Label(if elevated { HIGH } else { MEDIUM }) });
        }
        _ => return None,
    };
    Some(if length < DWORD_LEN { Answer::Short(DWORD_LEN) } else { Answer::Value(value) })
}

/// 置き場 `buffer` に書く、水準 `level` の TOKEN_MANDATORY_LABEL と SID の語。
///
/// # 契約
/// - 後: SID の番地 (置き場の 8 バイト先)、属性 SE_GROUP_INTEGRITY | SE_GROUP_INTEGRITY_ENABLED (0x60)、S-1-16-`level` の SID (版 1・部分 1 つ・権限 16・部分) @kani(advapi_token_label) @test(sake::guests tokenlevel::the_default_host_matches_windows)
///
/// 篩型で絞らない: 引数はどの値でも (番地は回す)
#[flux_rs::spec(fn(u32, u32) -> [u32; 5])]
const fn label_words(buffer: u32, level: u32) -> [u32; 5] {
    [buffer.wrapping_add(8), 0x60, u32::from_le_bytes([1, 1, 0, 0]), u32::from_le_bytes([0, 0, 0, 16]), level]
}

/// `OpenProcessToken(プロセス, 権利, 受け取り先)`。
///
/// # 契約
/// - 拒む: 自分の疑似ハンドルと NULL の他のプロセス、書けない受け取り先、ハンドルの表が尽きたら `Unsupported`・`End`
/// - 後: 自分の疑似ハンドルは新しいトークンのハンドルを書いて TRUE で最後のエラーを変えない。NULL は 0 を書いて FALSE と ERROR_INVALID_HANDLE (guest/token.golden の open・open.null) @test(sake::guests token::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを足した後で受け取り先に書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, AccessMask, Va)) -> Result<Reply, End>)]
fn open_process_token(ctx: &mut Ctx<'_, '_, Advapi32>, (process, access, token_out): (KernelHandle, AccessMask, Va)) -> Result<Reply, End> {
    const API: &str = "OpenProcessToken";
    match process.0 {
        0 => {
            abi::write_u32(ctx.process(), ctx.env(), token_out, 0).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            ctx.fail(WinError::INVALID_HANDLE, FALSE)
        }
        CURRENT_PROCESS => {
            let handle = ctx.parts().1.handles.insert(Object::Token(access.0)).ok_or(End::Limit(kome::Resource::Objects))?;
            abi::write_u32(ctx.process(), ctx.env(), token_out, handle.0).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            Ok(Reply::Return(TRUE))
        }
        _ => Err(unsupported(API, Advapi32Case::OtherProcessToken)),
    }
}

/// `GetTokenInformation(トークン, 種類, 置き場, 大きさ, 書いた大きさ)`。
///
/// # 契約
/// - 拒む: トークンの疑似ハンドル・トークンでない開いたハンドル、[`token_answer`] の拒むもの、書けない置き場は `Unsupported`
/// - 後: [`token_answer`] の値か [`label_words`] を書いて書いた大きさと TRUE (最後のエラーを変えない)。小さい大きさは要る大きさだけ書いて FALSE と ERROR_INSUFFICIENT_BUFFER。閉じたハンドルは、整合性の水準なら大きさに 0xFFFFFFF8 を書き、他は何も書かずに、FALSE と ERROR_INVALID_HANDLE (guest/token.golden・guest/tokenlevel.golden) @test(sake::guests tokenlevel::the_default_host_matches_windows) @test(sake::guests token::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書いた後で書いた大きさを書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, InfoClass, Va, Capacity, Va)) -> Result<Reply, End>)]
fn get_token_information(ctx: &mut Ctx<'_, '_, Advapi32>, (token, class, buffer, length, written): (KernelHandle, InfoClass, Va, Capacity, Va)) -> Result<Reply, End> {
    const API: &str = "GetTokenInformation";
    // トークンの疑似ハンドル (-4・-5・-6) は表に無い。
    if token.0 >= 0xFFFF_FFFA {
        return Err(unsupported(API, Advapi32Case::NotToken));
    }
    let access = match ctx.core().handles.get(Handle(token.0)) {
        Some(Object::Token(access)) => access,
        Some(
            Object::Null
            | Object::Pipe(_)
            | Object::ConsoleOutput(_)
            | Object::File(_)
            | Object::Event(_)
            | Object::Thread(_)
            | Object::Mutex(_)
            | Object::Semaphore(_)
            | Object::Key(..)
            | Object::Desktop
            | Object::Station
            | Object::Socket(_)
            | Object::Process(_)
            | Object::Timer(_)
            | Object::Change(_) | Object::Port(_)
            | Object::ChildProcess(_)
            | Object::ChildThread(_)
            | Object::Section(..)
            | Object::Snapshot(_),
        ) => return Err(unsupported(API, Advapi32Case::NotToken)),
        None => {
            if class.0 == INTEGRITY_LEVEL {
                abi::write_u32(ctx.process(), ctx.env(), written, CLOSED_LABEL_LEN).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            }
            return ctx.fail(WinError::INVALID_HANDLE, FALSE);
        }
    };
    let answer = token_answer(access, class.0, length.0, ctx.core().start.elevated).ok_or(unsupported(API, Advapi32Case::UnmeasuredTokenInformation))?;
    let len = match answer {
        Answer::Value(value) => {
            abi::write_u32(ctx.process(), ctx.env(), buffer, value).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            DWORD_LEN
        }
        Answer::Label(level) => {
            let bytes = crate::guest::le_bytes(&label_words(buffer.get(), level));
            abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            LABEL_LEN
        }
        Answer::Short(needed) => needed,
    };
    abi::write_u32(ctx.process(), ctx.env(), written, len).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
    match answer {
        Answer::Value(_) | Answer::Label(_) => Ok(Reply::Return(TRUE)),
        Answer::Short(_) => ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
    }
}
