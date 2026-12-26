//! CoCreateInstance で作る DirectDraw とクリッパ。作った物は Initialize を呼ぶまで使えない (guest/ddcom.golden)。

use sake::end::End;
use sake::win::companions::Deed;
use sake::win::ctx::Ctx;
use sake::win::leaf::{Aggregation, Class, Maker as ClassMaker, enter};

use sake::win::ole32::com::{IID_IUNKNOWN, guid};

use super::faces::{DrawVersion, Maker};
use super::refs::new_object;
use super::vtables::IDIRECTDRAWCLIPPER;
use super::{Clipper, Ddraw, Device, Kind};

/// CLSID_DirectDraw {D7B70EE0-4340-11CF-B063-0020AFC2CD35}。
const CLSID_DIRECT_DRAW: [u8; 16] = guid(0xD7B7_0EE0, 0x4340, 0x11CF, [0xB0, 0x63, 0x00, 0x20, 0xAF, 0xC2, 0xCD, 0x35]);
/// CLSID_DirectDraw7 {3C305196-50DB-11D3-9CFE-00C04FD930C5}。
const CLSID_DIRECT_DRAW7: [u8; 16] = guid(0x3C30_5196, 0x50DB, 0x11D3, [0x9C, 0xFE, 0x00, 0xC0, 0x4F, 0xD9, 0x30, 0xC5]);
/// CLSID_DirectDrawClipper {593817A0-7DB3-11CF-A2DE-00AA00B93356}。
const CLSID_CLIPPER: [u8; 16] = guid(0x5938_17A0, 0x7DB3, 0x11CF, [0xA2, 0xDE, 0x00, 0xAA, 0x00, 0xB9, 0x33, 0x56]);
/// IID_IDirectDrawClipper {6C14DB85-A733-11CE-A521-0020AF0BE560}。
const IID_CLIPPER: [u8; 16] = guid(0x6C14_DB85, 0xA733, 0x11CE, [0xA5, 0x21, 0x00, 0x20, 0xAF, 0x0B, 0xE5, 0x60]);

/// `iid` の版の DirectDraw を、Initialize の前の物として作る。版に無い IID なら `None`。
fn draw(ctx: &mut Ctx<'_, '_, Ddraw>, iid: [u8; 16]) -> Result<Option<u32>, End> {
    let Some(version) = DrawVersion::of_iid(&iid) else { return Ok(None) };
    // どちらの CLSID でも、作るときに求めた版で Direct3D のインターフェイスが決まる (guest/ddcom.golden)。
    let maker = if version == DrawVersion::Seventh { Maker::Ex } else { Maker::Old };
    let device = Device { pending: true, ..Device::new(version, maker) };
    new_object(ctx, version.interface(), Kind::Device(Box::new(device))).map(Some)
}

/// どの DirectDraw の子でもないクリッパを、Initialize の前の物として作る。
fn clipper(ctx: &mut Ctx<'_, '_, Ddraw>, iid: [u8; 16]) -> Result<Option<u32>, End> {
    if iid != IID_CLIPPER && iid != IID_IUNKNOWN {
        return Ok(None);
    }
    new_object(ctx, &IDIRECTDRAWCLIPPER, Kind::Clipper(Clipper { owner: None, hwnd: None, list: None, pending: true })).map(Some)
}

/// CoCreateInstance で作れるクラス。
pub(super) static CLASSES: [Class; 2] = [
    Class { ids: &[CLSID_DIRECT_DRAW, CLSID_DIRECT_DRAW7], deed: Deed::Unmeasured, aggregation: Aggregation::Unmeasured, make: ClassMaker(|loans, process, at, _, iid| draw(&mut enter(loans, process, at)?, iid)) },
    Class { ids: &[CLSID_CLIPPER], deed: Deed::Unmeasured, aggregation: Aggregation::Unmeasured, make: ClassMaker(|loans, process, at, _, iid| clipper(&mut enter(loans, process, at)?, iid)) },
];
