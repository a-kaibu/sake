//! 資源の説明を読んで確かめる関数。D3D10 の説明は装置の能力の段で確かめ方が変わる。

use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::Halt;

use super::super::words;
use crate::describe::{Refused, buffer, linear, plane, plane1, volume, volume1};
use crate::lives::Objects;
use crate::object::Kind;
use crate::object::lookup::profile;
use crate::resource::Resource;
use crate::ten::{self, Profile};

/// D3D11 の説明の語の数と確かめ方を、[`Check`] にする。
macro_rules! described {
    ($($name:ident = $check:ident;)*) => {$(
        pub(super) fn $name(_: &Objects<Kind>, guest: &mut Guest<'_>, _: ComObject, desc: Va) -> Result<Result<Resource<()>, Refused>, Halt> {
            Ok(words(guest, desc)?.ok_or(Refused::Bad).and_then($check))
        }
    )*};
}

described! {
    buffer_of = buffer;
    linear_of = linear;
    plane_of = plane;
    plane1_of = plane1;
    volume_of = volume;
    volume1_of = volume1;
}

/// D3D10 の説明は、装置の能力の段で確かめ方が変わる。
fn ten_checked<const N: usize>(objects: &Objects<Kind>, guest: &mut Guest<'_>, this: ComObject, desc: Va, check: fn([u32; N], Profile) -> Result<Resource<()>, Refused>) -> Result<Result<Resource<()>, Refused>, Halt> {
    let profile = profile(objects, this.0)?;
    Ok(words(guest, desc)?.ok_or(Refused::Bad).and_then(|words| check(words, profile)))
}

macro_rules! described10 {
    ($($name:ident = $check:ident;)*) => {$(
        pub(super) fn $name(objects: &Objects<Kind>, guest: &mut Guest<'_>, this: ComObject, desc: Va) -> Result<Result<Resource<()>, Refused>, Halt> {
            ten_checked(objects, guest, this, desc, ten::$check)
        }
    )*};
}

described10! {
    buffer10_of = buffer;
    linear10_of = linear;
    plane10_of = plane;
    volume10_of = volume;
}
