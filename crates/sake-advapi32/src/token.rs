//! プロセスのトークンとなりすまし (advapi32 の `OpenProcessToken`・`GetTokenInformation`・`ImpersonateSelf`・`OpenThreadToken`・
//! `RevertToSelf`・`DuplicateToken`・`DuplicateTokenEx`)。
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

//!
//! なりすまし (guest/imperson.golden): ImpersonateSelf は呼んだスレッドだけを水準 0〜3 でなりすまさせ、3 を超える水準は
//! ERROR_BAD_IMPERSONATION_LEVEL。匿名と識別の水準の間は、他の物を開く呼び出し (ファイル・プロセスのトークン) が
//! ERROR_BAD_IMPERSONATION_LEVEL で拒まれる。sake はこの拒みをファイルなどの全ての入口で再現する仕組みを持たないので、
//! その二つの水準の ImpersonateSelf は [`Advapi32Case::LowImpersonation`] で止まる。
//!
//! 疑似ハンドル -4 (プロセス)・-5 (スレッド)・-6 (どちらか効く方) は GetTokenInformation だけが受け、複製は
//! ERROR_INVALID_HANDLE。

use sake::end::End;
use sake_num::{Absent, OrAbsent};
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::args::{AccessMask, Bool32, InfoClass};
use sake::win::api::{Api, CURRENT_PROCESS, CURRENT_THREAD, FALSE, TRUE, api, unsupported};
use sake::win::ctx::{Capacity, Ctx};
use sake::win::error::{Side, WinError};
use sake::win::handles::{Handle as KernelHandle, Handle, Object, ThreadRef};
use sake_advapi32_core::token::{Answer, Asked, Duplicate, KindNumber, Label, Level, LevelNumber, Question, Refusal, Rights, ThreadRights, Token, Worn, Kind, DWORD_LEN, LABEL_LEN};

use crate::Advapi32;
use crate::cases::Advapi32Case;

/// トークンの関数。
pub static APIS: [Api; 7] = [
    api!(Advapi32, "OpenProcessToken", open_process_token),
    api!(Advapi32, "GetTokenInformation", get_token_information),
    api!(Advapi32, "ImpersonateSelf", impersonate_self),
    api!(Advapi32, "RevertToSelf", revert_to_self),
    api!(Advapi32, "OpenThreadToken", open_thread_token),
    api!(Advapi32, "DuplicateToken", duplicate_token),
    api!(Advapi32, "DuplicateTokenEx", duplicate_token_ex),
];

/// TokenIntegrityLevel。
const INTEGRITY_LEVEL: u32 = 25;
/// 閉じたハンドルに整合性の水準を問うたときに、書いた大きさの受け取り先へ書かれる値。
const CLOSED_LABEL_LEN: u32 = 0xFFFF_FFF8;
/// GetCurrentProcessToken・GetCurrentThreadToken・GetCurrentThreadEffectiveToken の疑似ハンドル。
const PROCESS_TOKEN: u32 = 0xFFFF_FFFC;
/// スレッドのトークンの疑似ハンドル。
const THREAD_TOKEN: u32 = 0xFFFF_FFFB;
/// 効いているトークンの疑似ハンドル。
const EFFECTIVE_TOKEN: u32 = 0xFFFF_FFFA;

/// 拒みの理由の Windows の誤り。
///
/// # 契約
/// - 後: 理由ごとの誤り @test(sake::guests imperson::the_default_host_matches_windows)
const fn error_of(refusal: Refusal) -> WinError {
    match refusal {
        Refusal::Parameter => WinError::INVALID_PARAMETER,
        Refusal::Level => WinError::BAD_IMPERSONATION_LEVEL,
        Refusal::Denied => WinError::ACCESS_DENIED,
        Refusal::NoToken => WinError::NO_TOKEN,
    }
}

/// 権利 `rights`・種類 `kind` のトークンのハンドルを足して、`out` に書いて TRUE。
///
/// # 契約
/// - 拒む: 書けない受け取り先は `Unsupported`、ハンドルの表が尽きたら `End`
/// - 後: 新しいハンドルを書いて TRUE (最後のエラーは変えない) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを足した後で受け取り先に書けずに止まる
///
/// 篩型で絞らない: 受け取り先はどの番地でも
fn give(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, token: Token, out: Va) -> Result<Reply, End> {
    let handle = ctx.parts().1.handles.insert(Object::Token(token.rights, token.kind)).ok_or(End::Limit(kome::Resource::Objects))?;
    abi::write_u32(ctx.process(), ctx.env(), out, handle.0).or_unsupported(api, Advapi32Case::UnwritableReceiver)?;
    Ok(Reply::Return(TRUE))
}

/// 受け取り先に 0 を書く。書けなければ FALSE と触れられないバッファの誤りの返事。
///
/// Windows はトークンのハンドルを返す呼び出しで、他の引数より先に受け取り先を確かめる (guest/rawptrk.golden の *.out)。
///
/// # 契約
/// - 拒む: 書けない受け取り先は [`WinError::of_buffer`] の返事。kome の失敗は `End`
/// - 後: 受け取り先に 0 @test(sake::guests rawptrk::the_default_host_matches_windows) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 受け取り先はどの番地でも
fn cleared(ctx: &mut Ctx<'_, '_, Advapi32>, out: Va) -> Result<Result<(), Reply>, End> {
    match abi::write_u32(ctx.process(), ctx.env(), out, 0).or_fault()? {
        Ok(()) => Ok(Ok(())),
        Err(fault) => ctx.fail(WinError::of_buffer(fault, Side::Out), FALSE).map(Err),
    }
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
    if let Err(reply) = cleared(ctx, token_out)? {
        return Ok(reply);
    }
    match process.0 {
        0 => ctx.fail(WinError::INVALID_HANDLE, FALSE),
        CURRENT_PROCESS => {
            give(ctx, API, Token { rights: Rights::granted(access.0), kind: Kind::Primary }, token_out)
        }
        _ => Err(unsupported(API, Advapi32Case::OtherProcessToken)),
    }
}

/// ハンドル `token` の指すトークン (疑似ハンドルを含む)。`None` は開いていないハンドル。
///
/// # 契約
/// - 拒む: なりすましていないスレッドの -5 は ERROR_NO_TOKEN の返事になる `Err`。トークンでない開いたハンドルは `Unsupported`
/// - 後: -4 と、なりすましていない -6 はプロセスのトークン、他はスレッドのなりすまし (guest/imperson.golden の pseudo.*) @test(sake::guests imperson::the_default_host_matches_windows)
///
/// 篩型で絞らない: ハンドルはどの値でも
fn queried(ctx: &Ctx<'_, '_, Advapi32>, api: &'static str, token: u32) -> Result<Result<Option<Token>, WinError>, End> {
    let primary = Token { rights: Rights::granted(0x0200_0000), kind: Kind::Primary };
    let worn = ctx.core().impersonation(ctx.thread()).map(|worn| Token { kind: Kind::Impersonation(worn.level()), ..primary });
    Ok(match token {
        PROCESS_TOKEN => Ok(Some(primary)),
        THREAD_TOKEN => worn.map(Some).ok_or(WinError::NO_TOKEN),
        EFFECTIVE_TOKEN => Ok(Some(worn.absent(Absent::Omitted, primary))),
        _ => match ctx.core().handles.get(Handle(token)) {
            Some(Object::Token(rights, kind)) => Ok(Some(Token { rights, kind })),
            Some(_) => return Err(unsupported(api, Advapi32Case::NotToken)),
            None => Ok(None),
        },
    })
}

/// `GetTokenInformation(トークン, 種類, 置き場, 大きさ, 書いた大きさ)`。
///
/// # 契約
/// - 拒む: トークンでない開いたハンドル、[`Token::answer`] の測っていない種類、書けない置き場は `Unsupported`
/// - 後: [`Token::answer`] の値か [`Label::words`] を書いて書いた大きさと TRUE (最後のエラーを変えない)。小さい大きさは要る大きさだけ書いて FALSE と ERROR_INSUFFICIENT_BUFFER。権利の無いトークンは ERROR_ACCESS_DENIED、プロセスのトークンの水準は ERROR_INVALID_PARAMETER。開いていないハンドルは、整合性の水準なら大きさに 0xFFFFFFF8 を書き、他は何も書かずに、FALSE と ERROR_INVALID_HANDLE (guest/token.golden・guest/tokenlevel.golden・guest/imperson.golden) @test(sake::guests tokenlevel::the_default_host_matches_windows) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 値を書いた後で書いた大きさを書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, InfoClass, Va, Capacity, Va)) -> Result<Reply, End>)]
fn get_token_information(ctx: &mut Ctx<'_, '_, Advapi32>, (token, class, buffer, length, written): (KernelHandle, InfoClass, Va, Capacity, Va)) -> Result<Reply, End> {
    const API: &str = "GetTokenInformation";
    let token = match queried(ctx, API, token.0)? {
        Ok(Some(token)) => token,
        Ok(None) => {
            if class.0 == INTEGRITY_LEVEL {
                abi::write_u32(ctx.process(), ctx.env(), written, CLOSED_LABEL_LEN).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            }
            return ctx.fail(WinError::INVALID_HANDLE, FALSE);
        }
        Err(error) => return ctx.fail(error, FALSE),
    };
    let question = Question { class: class.0, length: length.0, elevated: ctx.core().start.elevated };
    let answer = token.answer(question).ok_or(unsupported(API, Advapi32Case::UnmeasuredTokenInformation))?;
    let (len, done) = match answer {
        Answer::Value(value) => {
            abi::write_u32(ctx.process(), ctx.env(), buffer, value).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            (DWORD_LEN, None)
        }
        Answer::Label(level) => {
            let bytes = sake::guest::le_bytes(&Label { buffer: buffer.get(), level }.words());
            abi::write_bytes(ctx.process(), ctx.env(), buffer, &bytes).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
            (LABEL_LEN, None)
        }
        Answer::Short(needed) => (needed, Some(WinError::INSUFFICIENT_BUFFER)),
        Answer::Denied => return ctx.fail(WinError::ACCESS_DENIED, FALSE),
        Answer::NotImpersonation => return ctx.fail(WinError::INVALID_PARAMETER, FALSE),
    };
    abi::write_u32(ctx.process(), ctx.env(), written, len).or_unsupported(API, Advapi32Case::UnwritableReceiver)?;
    match done {
        None => Ok(Reply::Return(TRUE)),
        Some(error) => ctx.fail(error, FALSE),
    }
}

/// `ImpersonateSelf(水準)`。
///
/// # 契約
/// - 拒む: 匿名と識別の水準は `Unsupported` (モジュールの説明)
/// - 後: 3 を超える水準は ERROR_BAD_IMPERSONATION_LEVEL で FALSE で、今のなりすましはそのまま。他は呼んだスレッドをその水準でなりすまさせて TRUE (最後のエラーは変えない) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (InfoClass,)) -> Result<Reply, End>)]
fn impersonate_self(ctx: &mut Ctx<'_, '_, Advapi32>, (level,): (InfoClass,)) -> Result<Reply, End> {
    let Some(level) = Level::from_number(level.0) else { return ctx.fail(WinError::BAD_IMPERSONATION_LEVEL, FALSE) };
    let worn = Worn::at(level).ok_or(unsupported("ImpersonateSelf", Advapi32Case::LowImpersonation))?;
    let thread = ctx.thread();
    ctx.parts().1.set_impersonation(thread, Some(worn));
    Ok(Reply::Return(TRUE))
}

/// `RevertToSelf()`。
///
/// # 契約
/// - 後: 呼んだスレッドのなりすましを戻して TRUE (なりすましていなくても。最後のエラーは変えない) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, ()) -> Result<Reply, End>)]
fn revert_to_self(ctx: &mut Ctx<'_, '_, Advapi32>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    ctx.parts().1.set_impersonation(thread, None);
    Ok(Reply::Return(TRUE))
}

/// `OpenThreadToken(スレッド, 権利, 自分として開くか, 受け取り先)`。
///
/// # 契約
/// - 拒む: 子のプロセスのスレッドと書けない受け取り先は `Unsupported`
/// - 後: 受け取り先を先に確かめ ([`cleared`])、失敗は 0 を残して FALSE。スレッドでないハンドルは ERROR_INVALID_HANDLE、問う権利の無いスレッドのハンドルは ERROR_ACCESS_DENIED、なりすましていない (終わった) スレッドは ERROR_NO_TOKEN、権利を何も求めなければ ERROR_ACCESS_DENIED。他はなりすましのトークンのハンドル (guest/imperson.golden) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを足した後で受け取り先に書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, AccessMask, Bool32, Va)) -> Result<Reply, End>)]
fn open_thread_token(ctx: &mut Ctx<'_, '_, Advapi32>, (thread, access, _as_self, token_out): (KernelHandle, AccessMask, Bool32, Va)) -> Result<Reply, End> {
    const API: &str = "OpenThreadToken";
    if let Err(reply) = cleared(ctx, token_out)? {
        return Ok(reply);
    }
    let thread = if thread.0 == CURRENT_THREAD {
        Some(ctx.thread())
    } else {
        match ctx.core().handles.get(thread) {
            Some(Object::Thread(ThreadRef { id, access })) => {
                if !ThreadRights(access).opens_token() {
                    return ctx.fail(WinError::ACCESS_DENIED, FALSE);
                }
                ctx.core().thread_numbered(id)
            }
            Some(Object::ChildThread(_)) => return Err(unsupported(API, Advapi32Case::ChildThreadToken)),
            Some(_) | None => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
        }
    };
    let worn = thread.and_then(|thread| ctx.core().impersonation(thread));
    match Asked(access.0).open(worn) {
        Ok(token) => give(ctx, API, token, token_out),
        Err(refusal) => ctx.fail(error_of(refusal), FALSE),
    }
}

/// トークン `from` を `requested` の形で、権利 `rights` (元の権利から決める) のハンドルに複製する。
///
/// # 契約
/// - 拒む: 書けない受け取り先は `Unsupported`、トークンでない開いたハンドルは ERROR_INVALID_HANDLE
/// - 後: 形の拒み・開いていないハンドル・[`Duplicate::of`] の拒みの順に調べ、0 を残して FALSE。他は新しいハンドル (guest/imperson.golden の duplicate・ex.*・order.*) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを足した後で受け取り先に書けずに止まる
///
/// 篩型で絞らない: ハンドルと番地はどの値でも
fn duplicated(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, from: KernelHandle, requested: Result<Duplicate, Refusal>, rights: impl Fn(Rights) -> Rights, out: Va) -> Result<Reply, End> {
    if let Err(reply) = cleared(ctx, out)? {
        return Ok(reply);
    }
    let requested = match requested {
        Ok(requested) => requested,
        Err(refusal) => return ctx.fail(error_of(refusal), FALSE),
    };
    let Some(Object::Token(held, kind)) = ctx.core().handles.get(from) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    match requested.of(Token { rights: held, kind }) {
        Ok(kind) => give(ctx, api, Token { rights: rights(held), kind }, out),
        Err(refusal) => ctx.fail(error_of(refusal), FALSE),
    }
}

/// `DuplicateToken(トークン, 水準, 受け取り先)`。
///
/// # 契約
/// - 後: 水準のなりすましのトークン (権利は TOKEN_QUERY と TOKEN_IMPERSONATE) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`duplicated`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, InfoClass, Va)) -> Result<Reply, End>)]
fn duplicate_token(ctx: &mut Ctx<'_, '_, Advapi32>, (from, level, out): (KernelHandle, InfoClass, Va)) -> Result<Reply, End> {
    let requested = Duplicate::requested(LevelNumber(level.0), KindNumber::IMPERSONATION);
    duplicated(ctx, "DuplicateToken", from, requested, |_| Rights::COPIED, out)
}

/// `DuplicateTokenEx(トークン, 権利, 属性, 水準, 種類, 受け取り先)`。
///
/// # 契約
/// - 拒む: 読めない属性は access violation、記述子のある属性は `Unsupported`
/// - 後: 求めた種類・水準・権利 (0 は元と同じ) のトークン @test(sake::guests imperson::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`duplicated`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, AccessMask, Va, InfoClass, InfoClass, Va)) -> Result<Reply, End>)]
fn duplicate_token_ex(ctx: &mut Ctx<'_, '_, Advapi32>, (from, access, attributes, level, kind, out): (KernelHandle, AccessMask, Va, InfoClass, InfoClass, Va)) -> Result<Reply, End> {
    const API: &str = "DuplicateTokenEx";
    if attributes.get() != 0 {
        // Windows は継ぐかの欄から読む (guest/rawptrk.golden の DuplicateTokenEx.attributes)。
        if let Err(reply) = ctx.read_or_raise::<[u8; 4]>(attributes.wrapping_add(8))? {
            return Ok(reply);
        }
        let head = match ctx.read_or_raise::<[u8; 8]>(attributes)? {
            Ok(head) => head,
            Err(reply) => return Ok(reply),
        };
        let [_, _, _, _, d0, d1, d2, d3] = head;
        if [d0, d1, d2, d3] != [0; 4] {
            return Err(unsupported(API, Advapi32Case::TokenAttributes));
        }
    }
    let requested = Duplicate::requested(LevelNumber(level.0), KindNumber(kind.0));
    duplicated(ctx, API, from, requested, |held| Asked(access.0).over(held), out)
}
