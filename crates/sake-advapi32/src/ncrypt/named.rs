//! ncrypt の名前の付いた鍵の関数。ゲストから値を読み、[`sake_cng_core::ncrypt::named`] に答えを出させて書き戻す。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::args::Flags;
use sake::win::ctx::Ctx;
use sake_cng_core::ncrypt::Opening;
use sake_cng_core::ncrypt::named::{Lookup, NO_MORE_ITEMS, Walking, walk_refusal};
use sake_cng_core::storage::{INVALID_PARAMETER, SUCCESS};

use super::cases::NcryptCase;
use super::{Ncrypt, ObjectHandle, put, refused_provider, unsupported};
use crate::cng_guest::{Refusal, key_name_at, word_at, write};

/// `NCryptOpenKey(提供者, 鍵の出力先, 鍵の名前, 旧い鍵の種類, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、[`sake_cng_core::ncrypt::NcryptKeys::open`] の拒むもの、読めない名前、書けない出力先は `Unsupported`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の出力先は INVALID_PARAMETER、他は open の答えで、成功ならだけ鍵を書く @test(sake::guests ncryptname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鍵を置いた後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn open_key(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(provider), out, name, Flags(spec), Flags(flags)): (ObjectHandle, Va, Va, Flags, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptOpenKey";
    if let Some(refused) = refused_provider(ctx, API, provider)? {
        return Ok(refused);
    }
    if out.get() == 0 {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let name = key_name_at(ctx, Refusal { api: API, case: NcryptCase::UnreadableName.into() }, name)?;
    match ctx.dll_mut().keys.open(Lookup { name: name.as_deref(), spec, flags }).ok_or(unsupported(API, NcryptCase::UnmeasuredOpen))? {
        Ok(key) => {
            ctx.dll_mut().keys.opened_by(Opening { key, provider });
            put(ctx, API, out, key)?;
            Ok(Reply::Return(SUCCESS))
        }
        Err(status) => Ok(Reply::Return(status)),
    }
}

/// `NCryptEnumKeys(提供者, 範囲, 鍵の名前の出力先, 状態の出力先, 旗)`。
///
/// # 契約
/// - 拒む: 開いていない提供者、渡していない状態の番地、尽きたヒープ、読み書きできない番地は `Unsupported`
/// - 後: NULL の提供者は INVALID_HANDLE、NULL の出力先は INVALID_PARAMETER、受けない旗と範囲は出力先を NULL にして [`walk_refusal`]。
///   他は次の鍵の `NCryptKeyName` を確保して書き、終わりは NULL を書いて NTE_NO_MORE_ITEMS @test(sake::guests ncryptname::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一覧を進めた後で書けずに止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
pub(super) fn enum_keys(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(provider), scope, out, state, Flags(flags)): (ObjectHandle, Va, Va, Va, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptEnumKeys";
    let refusal = || Refusal { api: API, case: NcryptCase::UnwritableOutput.into() };
    let exhausted = || unsupported(API, NcryptCase::HeapExhausted);
    if let Some(refused) = refused_provider(ctx, API, provider)? {
        return Ok(refused);
    }
    if out.get() == 0 || state.get() == 0 {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    if let Some(status) = walk_refusal(flags, scope.get() != 0) {
        put(ctx, API, out, 0)?;
        return Ok(Reply::Return(status));
    }
    let mut walking = word_at(ctx, refusal(), state)?;
    if walking == 0 {
        walking = ctx.heap_alloc(4)?.ok_or_else(exhausted)?;
        ctx.dll_mut().keys.start_walk(Walking { state: walking, flags });
        put(ctx, API, state, walking)?;
    }
    let Some(found) = ctx.dll_mut().keys.walk(walking).ok_or(unsupported(API, NcryptCase::UnknownWalk))? else {
        put(ctx, API, out, 0)?;
        return Ok(Reply::Return(NO_MORE_ITEMS));
    };
    let size = found.block(0).and_then(|bytes| u32::try_from(bytes.len()).ok()).ok_or_else(exhausted)?;
    let at = ctx.heap_alloc(size)?.ok_or_else(exhausted)?;
    let bytes = found.block(at).ok_or_else(exhausted)?;
    write(ctx, refusal(), Va::new(at), &bytes)?;
    put(ctx, API, out, at)?;
    Ok(Reply::Return(SUCCESS))
}
