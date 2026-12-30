//! ncrypt のプロパティと提供者の列挙。ゲストから値を読み、[`sake_cng_core::ncrypt::properties`] に答えを出させて書き戻す。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::portable::{PropertyAt, WordOut};
use sake::win::Reply;
use sake::win::api::unsupported;
use sake::win::args::{Capacity, Flags};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_cng_core::Placed;
use sake_cng_core::ncrypt::properties::{self, Change, LastError, Property, Query, Reading};
use sake_cng_core::storage::{self, INVALID_PARAMETER};

use super::cases::NcryptCase;
use super::{Listing, Ncrypt, ObjectHandle, publish};
use crate::cng_guest::{Refusal, bytes_at, give, name_at, pointers, room};

/// API `api` の、扱わない使い方 `case`。
fn refusal(api: &'static str, case: NcryptCase) -> Refusal {
    Refusal { api, case: case.into() }
}

/// 名前 `at` のプロパティ。NULL は `None`。
fn property_at(ctx: &mut Ctx<'_, '_, Ncrypt>, api: &'static str, at: Va) -> Result<Option<Property>, End> {
    Ok(name_at(ctx, refusal(api, NcryptCase::UnreadableName), at)?.map(|name| Property::named(&name)))
}

/// 答え `reading` を `result` と `out` へ書いて状態を返す。
fn told(ctx: &mut Ctx<'_, '_, Ncrypt>, refusal: Refusal, reading: Reading, (out, result): (Va, Va)) -> Result<Reply, End> {
    if let Some(error) = reading.last_error {
        ctx.set_last_error(match error {
            LastError::Cleared => WinError::SUCCESS,
            LastError::BadSecurityDescriptor => WinError::code::<1338>(),
        })?;
    }
    give(ctx, refusal, reading.output, (out, result))
}

/// `NCryptGetProperty(ハンドル, 名前, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 渡していないハンドル、[`sake_cng_core::ncrypt::NcryptKeys::property`] と [`properties::provider_property`] の拒むもの、書けない出力先は `Unsupported`
/// - 後: NULL のハンドルは INVALID_HANDLE、他は property の答えを書く @test(sake::guests ncryptprop::the_default_host_matches_windows)
pub(super) fn get_property(
    ctx: &mut Ctx<'_, '_, Ncrypt>,
    (ObjectHandle(handle), name, value, size, result, Flags(flags)): (ObjectHandle, Va, PropertyAt, Capacity, Va, Flags),
) -> Result<Reply, End> {
    const API: &str = "NCryptGetProperty";
    let unmeasured = refusal(API, NcryptCase::UnmeasuredProperty);
    let out = value.at();
    if handle == 0 {
        return told(ctx, unmeasured, properties::null_object(), (out, result));
    }
    let property = property_at(ctx, API, name)?;
    let query = Query { property, room: room(out, size), size: host_len(size.0), counted: result.get() != 0, flags, pointers: pointers(value.width()) };
    let reading = if ctx.dll().keys.holds(handle) {
        ctx.dll_mut().keys.property(handle, query)
    } else if ctx.dll().providers.holds(handle) {
        properties::provider_property(query)
    } else {
        return Err(unsupported(API, NcryptCase::UnknownHandle));
    };
    told(ctx, unmeasured, reading.ok_or(unmeasured.end())?, (out, result))
}

/// `NCryptSetProperty(ハンドル, 名前, 値, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 渡していないハンドル、[`sake_cng_core::ncrypt::NcryptKeys::set_property`] と [`properties::set_provider_property`] の拒むもの、
///   読めない値は `Unsupported`
/// - 後: NULL のハンドルは INVALID_HANDLE、他は set の答え @test(sake::guests ncryptprop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えないか、値を覚えた後で止まる
pub(super) fn set_property(ctx: &mut Ctx<'_, '_, Ncrypt>, (ObjectHandle(handle), name, input, size, Flags(flags)): (ObjectHandle, Va, PropertyAt, Capacity, Flags)) -> Result<Reply, End> {
    const API: &str = "NCryptSetProperty";
    let unmeasured = refusal(API, NcryptCase::UnmeasuredProperty);
    let none = (Va::new(0), Va::new(0));
    if handle == 0 {
        return told(ctx, unmeasured, properties::null_object(), none);
    }
    let property = property_at(ctx, API, name)?;
    let value = if input.at().get() == 0 { None } else { Some(bytes_at(ctx, unmeasured, input.at(), size)?) };
    let change = Change { property, value: value.as_deref(), size: host_len(size.0), flags };
    let reading = if ctx.dll().keys.holds(handle) {
        ctx.dll_mut().keys.set_property(handle, change)
    } else if ctx.dll().providers.holds(handle) {
        properties::set_provider_property(change)
    } else {
        return Err(unsupported(API, NcryptCase::UnknownHandle));
    };
    told(ctx, unmeasured, reading.ok_or(unmeasured.end())?, none)
}

/// `NCryptEnumStorageProviders(数の出力先, 並びの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 尽きたヒープ、書けない出力先は `Unsupported`
/// - 後: 受けない旗は NTE_BAD_FLAGS、NULL の出力先は INVALID_PARAMETER (どちらも何も書かない)。成功はヒープに並びを作り数と番地を書く
///   @test(sake::guests ncryptprop::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 並びを確保した後で書けずに止まる
pub(super) fn enum_storage_providers(ctx: &mut Ctx<'_, '_, Ncrypt>, (count, list, Flags(flags)): (Va, WordOut, Flags)) -> Result<Reply, End> {
    const API: &str = "NCryptEnumStorageProviders";
    if !storage::flags_accepted(flags) {
        return Ok(Reply::Return(storage::BAD_FLAGS));
    }
    if count.get() == 0 || list.at().get() == 0 {
        return Ok(Reply::Return(INVALID_PARAMETER));
    }
    let pointers = pointers(list.width());
    publish(ctx, API, Listing { rows: storage::PROVIDERS.len(), made: |base| storage::provider_listing(Placed { base, pointers }) }, (count, list))
}
