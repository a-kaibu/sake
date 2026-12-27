//! トークンの複製 (DuplicateToken・DuplicateTokenEx)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{FALSE, unsupported};
use sake::win::args::{AccessMask, InfoClass};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::handles::{Handle as KernelHandle, Object};
use sake::win::portable::HandleOut;
use sake_advapi32_core::token::{Asked, Duplicate, KindNumber, LevelNumber, Refusal, Rights, Token};

use crate::Advapi32;
use crate::cases::Advapi32Case;

use super::{cleared, error_of, give};

/// トークン `from` を `requested` の形で、権利 `rights` (元の権利から決める) のハンドルに複製する。
///
/// # 契約
/// - 拒む: 書けない受け取り先は `Unsupported`、トークンでない開いたハンドルは ERROR_INVALID_HANDLE
/// - 後: 形の拒み・開いていないハンドル・[`Duplicate::of`] の拒みの順に調べ、0 を残して FALSE。他は新しいハンドル (guest/imperson.golden の duplicate・ex.*・order.*) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — ハンドルを足した後で受け取り先に書けずに止まる
pub(super) fn duplicated(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, from: KernelHandle, requested: Result<Duplicate, Refusal>, rights: impl Fn(Rights) -> Rights, out: Va) -> Result<Reply, End> {
    if let Err(reply) = cleared(ctx, HandleOut::narrow(out))? {
        return Ok(reply);
    }
    let requested = match requested {
        Ok(requested) => requested,
        Err(refusal) => return ctx.fail(error_of(refusal), FALSE),
    };
    let Some(Object::Token(held, kind)) = ctx.core().handles.get(from) else { return ctx.fail(WinError::INVALID_HANDLE, FALSE) };
    match requested.of(Token { rights: held, kind }) {
        Ok(kind) => give(ctx, api, Token { rights: rights(held), kind }, HandleOut::narrow(out)),
        Err(refusal) => ctx.fail(error_of(refusal), FALSE),
    }
}

/// `DuplicateToken(トークン, 水準, 受け取り先)`。
///
/// # 契約
/// - 後: 水準のなりすましのトークン (権利は TOKEN_QUERY と TOKEN_IMPERSONATE) @test(sake::guests imperson::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`duplicated`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, InfoClass, Va)) -> Result<Reply, End>)]
pub(super) fn duplicate_token(ctx: &mut Ctx<'_, '_, Advapi32>, (from, level, out): (KernelHandle, InfoClass, Va)) -> Result<Reply, End> {
    let requested = Duplicate::requested(LevelNumber(level.0), KindNumber::IMPERSONATION);
    duplicated(ctx, "DuplicateToken", from, requested, |_| Rights::COPIED, out)
}

/// `DuplicateTokenEx(トークン, 権利, 属性, 水準, 種類, 受け取り先)`。
///
/// # 契約
/// - 拒む: 読めない属性は access violation、記述子のある属性は `Unsupported`
/// - 後: 求めた種類・水準・権利 (0 は元と同じ) のトークン @test(sake::guests imperson::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`duplicated`] と同じ
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (KernelHandle, AccessMask, Va, InfoClass, InfoClass, Va)) -> Result<Reply, End>)]
pub(super) fn duplicate_token_ex(ctx: &mut Ctx<'_, '_, Advapi32>, (from, access, attributes, level, kind, out): (KernelHandle, AccessMask, Va, InfoClass, InfoClass, Va)) -> Result<Reply, End> {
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
