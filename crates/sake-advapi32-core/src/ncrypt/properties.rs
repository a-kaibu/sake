//! `NCryptGetProperty` と `NCryptSetProperty`。答えは [`sake_cng_core::ncrypt::properties`]。

use sake_cng_core::ncrypt::properties::{self, Change, LastError, Property, Query, Reading};
use sake_num::host_len;
use sake_winapi::args::{Capacity, Flags};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::PropertyAt;
use sake_winapi::step::{Answer, Halt};

use super::{NcryptCase, ObjectHandle, View, refused};
use crate::cng_guest::{Cng, pointers, room};

#[cfg(test)]
mod tests;

/// 名前 `at` のプロパティ。NULL は `None`。
fn property_at(cng: &mut Cng<'_>, at: Va) -> Result<Option<Property>, Halt> {
    cng.case = NcryptCase::UnreadableName.into();
    let property = cng.name_at(at)?.map(|name| Property::named(&name));
    cng.case = NcryptCase::UnmeasuredProperty.into();
    Ok(property)
}

/// 答え `reading` を `result` と `out` へ書いて状態を返す。
fn told(cng: &mut Cng<'_>, reading: Reading, (out, result): (Va, Va)) -> Result<Answer, Halt> {
    let mut answer = cng.give(reading.output, (out, result))?;
    answer.error = reading.last_error.map(|error| match error {
        LastError::Cleared => WinError::SUCCESS,
        LastError::BadSecurityDescriptor => WinError::code::<1338>(),
    });
    Ok(answer)
}

/// `NCryptGetProperty(ハンドル, 名前, 出力先, 大きさ, 要る大きさの出力先, 旗)`。
///
/// # 契約
/// - 拒む: 渡していないハンドル、[`sake_cng_core::ncrypt::NcryptKeys::property`] と [`properties::provider_property`] の拒むもの、書けない出力先は `Refused`
/// - 後: NULL のハンドルは INVALID_HANDLE、他は property の答えを書く @test(sake::guests ncryptprop::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn get_property(
    mut view: View<'_>,
    (ObjectHandle(handle), name, value, size, result, Flags(flags)): (ObjectHandle, Va, PropertyAt, Capacity, Va, Flags),
) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(NcryptCase::UnmeasuredProperty);
    let out = value.at();
    if handle == 0 {
        return told(&mut cng, properties::null_object(), (out, result));
    }
    let property = property_at(&mut cng, name)?;
    let query = Query { property, room: room(out, size), size: host_len(size.0), counted: result.get() != 0, flags, pointers: pointers(value.width()) };
    let reading = if state.keys.holds(handle) {
        state.keys.property(handle, query)
    } else if state.providers.holds(handle) {
        properties::provider_property(query)
    } else {
        return Err(refused(NcryptCase::UnknownHandle));
    };
    let reading = reading.ok_or_else(|| cng.refused())?;
    told(&mut cng, reading, (out, result))
}

/// `NCryptSetProperty(ハンドル, 名前, 値, 大きさ, 旗)`。
///
/// # 契約
/// - 拒む: 渡していないハンドル、[`sake_cng_core::ncrypt::NcryptKeys::set_property`] と [`properties::set_provider_property`] の拒むもの、
///   読めない値は `Refused`
/// - 後: NULL のハンドルは INVALID_HANDLE、他は set の答え @test(sake::guests ncryptprop::the_default_host_matches_windows)
/// - 失敗: 読むために借りるだけで何も変えないか、値を覚えた後で止まる
///
/// # Errors
///
/// 上の拒むもの。
pub fn set_property(mut view: View<'_>, (ObjectHandle(handle), name, input, size, Flags(flags)): (ObjectHandle, Va, PropertyAt, Capacity, Flags)) -> Result<Answer, Halt> {
    let (mut cng, state) = view.parts(NcryptCase::UnmeasuredProperty);
    let none = (Va::new(0), Va::new(0));
    if handle == 0 {
        return told(&mut cng, properties::null_object(), none);
    }
    let property = property_at(&mut cng, name)?;
    let value = if input.at().get() == 0 { None } else { Some(cng.bytes_at(input.at(), size)?) };
    let change = Change { property, value: value.as_deref(), size: host_len(size.0), flags };
    let reading = if state.keys.holds(handle) {
        state.keys.set_property(handle, change)
    } else if state.providers.holds(handle) {
        properties::set_provider_property(change)
    } else {
        return Err(refused(NcryptCase::UnknownHandle));
    };
    let reading = reading.ok_or_else(|| cng.refused())?;
    told(&mut cng, reading, none)
}
