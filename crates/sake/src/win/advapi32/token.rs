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
//! - CloseHandle で閉じると TRUE (kernel32 の CloseHandle、最後のエラーを変えない)。

#[cfg(kani)]
mod proofs;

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
    api!(Advapi32, "OpenProcessToken", open_process_token),
    api!(Advapi32, "GetTokenInformation", get_token_information),
];

/// TOKEN_QUERY。
const TOKEN_QUERY: u32 = 0x8;
/// TokenElevationType。
const ELEVATION_TYPE: u32 = 18;
/// TokenElevation。
const ELEVATION: u32 = 20;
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
    /// 値を書かずに FALSE と ERROR_INSUFFICIENT_BUFFER。
    Short,
}

/// 権利 `access` で開いたトークンへの、種類 `class`・大きさ `length` の問いの答え (`elevated` は管理者に上げたプロセスか)。
/// どちらも書いた大きさは 4。
///
/// # 契約
/// - 拒む: TOKEN_QUERY の無い権利、昇格の種類と昇格したかの他の種類は (測っていない) `None`
/// - 後: 大きさが 4 未満なら [`Answer::Short`]、他は上げていなければ昇格の種類 3・昇格したか 0 (guest/token.golden)、上げていれば
///   2・1 (guest/runas.golden の child) @kani(advapi_token_answer) @test(sake::guests token::the_default_host_matches_windows) @test(sake::guests runas::the_default_host_matches_windows)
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
        _ => return None,
    };
    Some(if length < DWORD_LEN { Answer::Short } else { Answer::Value(value) })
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
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32)) -> Result<Reply, End>)]
fn open_process_token(ctx: &mut Ctx<'_, '_, Advapi32>, (process, access, token_out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "OpenProcessToken";
    match process {
        0 => {
            abi::write_u32(ctx.process(), ctx.env(), Va::new(token_out), 0).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            ctx.fail(WinError::INVALID_HANDLE, FALSE)
        }
        CURRENT_PROCESS => {
            let handle = ctx.parts().1.handles.insert(Object::Token(access)).ok_or(End::Limit(kome::Resource::Objects))?;
            abi::write_u32(ctx.process(), ctx.env(), Va::new(token_out), handle.0).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            Ok(Reply::Return(TRUE))
        }
        _ => Err(unsupported(API, Advapi32Case::OtherProcessToken)),
    }
}

/// `GetTokenInformation(トークン, 種類, 置き場, 大きさ, 書いた大きさ)`。
///
/// # 契約
/// - 拒む: トークンの疑似ハンドル・トークンでない開いたハンドル、[`token_answer`] の拒むもの、書けない置き場は `Unsupported`
/// - 後: [`token_answer`] の値を書いて書いた大きさ 4 と TRUE (最後のエラーを変えない)。小さい大きさは書いた大きさ 4 だけ書いて FALSE と ERROR_INSUFFICIENT_BUFFER。閉じたハンドルは何も書かずに FALSE と ERROR_INVALID_HANDLE (guest/token.golden) @test(sake::guests token::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書いた後で書いた大きさを書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
fn get_token_information(ctx: &mut Ctx<'_, '_, Advapi32>, (token, class, buffer, length, written): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "GetTokenInformation";
    // トークンの疑似ハンドル (-4・-5・-6) は表に無い。
    if token >= 0xFFFF_FFFA {
        return Err(unsupported(API, Advapi32Case::NotToken));
    }
    let access = match ctx.core().handles.get(Handle(token)) {
        Some(Object::Token(access)) => access,
        Some(
            Object::ConsoleInput
            | Object::Pipe(_)
            | Object::ConsoleOutput(_)
            | Object::File(_)
            | Object::Event(_)
            | Object::Thread(_)
            | Object::Mutex(_)
            | Object::Semaphore(_)
            | Object::Key(_)
            | Object::Process(_)
            | Object::Timer(_)
            | Object::Change(_)
            | Object::ChildProcess(_)
            | Object::ChildThread(_)
            | Object::Section(..)
            | Object::Snapshot(_),
        ) => return Err(unsupported(API, Advapi32Case::NotToken)),
        None => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
    };
    let answer = token_answer(access, class, length, ctx.core().start.elevated).ok_or(unsupported(API, Advapi32Case::UnmeasuredTokenInformation))?;
    match answer {
        Answer::Value(value) => abi::write_u32(ctx.process(), ctx.env(), Va::new(buffer), value).or_unsupported(API, Advapi32Case::UnwritableReceiver)?,
        Answer::Short => {}
    }
    abi::write_u32(ctx.process(), ctx.env(), Va::new(written), DWORD_LEN).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
    match answer {
        Answer::Value(_) => Ok(Reply::Return(TRUE)),
        Answer::Short => ctx.fail(WinError::INSUFFICIENT_BUFFER, FALSE),
    }
}
