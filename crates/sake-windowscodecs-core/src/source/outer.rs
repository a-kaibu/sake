//! 引数で渡された源の扱い方: 仮想関数の表を通して呼ぶ源と、WIC の物の表から読める源。

use sake_winapi::step::Halt;

use super::{Facts, Objects, facts, reads_guest};
use crate::answering::Stop;
use crate::cases::WindowscodecsCase;
use crate::object::Object;

/// 源 `under` を、仮想関数の表を通して呼ぶか: ゲストの作った物か、その上に作った WIC の物 ([`reads_guest`])。
///
/// # 契約
/// - 後: NULL でなく、WIC の物の表に無いか、ゲストの作った源を読む物なら真 @test(sake::guests wicguest::the_default_host_matches_windows) @test(sake::guests wicstack::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::tests::only_wic_objects_are_read_directly)
#[must_use]
pub fn guest_source(objects: &Objects, under: u32) -> bool {
    under != 0 && (objects.kind_ref(under).is_none() || reads_guest(objects, under))
}

/// WIC の物の源 `under` の大きさ・形式・解像度。
///
/// # 契約
/// - 拒む: WIC の物でないポインタと、ゲストの作った源を毎回読むビットマップは `ForeignSource` で止まる。ほかは [`facts`] と同じ
/// - 後: 源の [`facts`] @test(sake::guests wicconvert::the_default_host_matches_windows) @test(sake_windowscodecs_core::source::tests::only_wic_objects_are_read_directly)
pub(crate) fn own_facts(objects: &Objects, under: u32) -> Result<Facts, Stop> {
    let viewed = matches!(objects.kind_ref(under), Some(Object::Bitmap(bitmap)) if bitmap.guest().is_some());
    if objects.kind_ref(under).is_none() || viewed {
        return Err(Halt::Refused(WindowscodecsCase::ForeignSource.into()).into());
    }
    Ok(facts(objects, under)?)
}
