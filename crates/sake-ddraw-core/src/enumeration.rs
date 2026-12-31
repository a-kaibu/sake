//! IDirect3D の装置と装置の形式の列挙: 呼び返しに一つずつ渡す ([`Offered`]) と、FindDevice。

#[cfg(test)]
mod tests;

use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::args::{ComObject, Param};
use sake_winapi::guest::Va;
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::borrow::Surfaces;
use crate::cases::DdrawCase;
use crate::codes::{DD_OK, DDERR_NOTFOUND, E_INVALIDARG};
use crate::depth::{depth_formats, third_root_depth_formats};
use crate::device7::broken;
use crate::devices::Named;
use crate::faces::Direct3dVersion;
use crate::listing::{HAL_TEXTURE_FORMATS, Root, described, guid_of, texture_formats};
use crate::objects::{Kind, Table};
use crate::tables::{DEVICES, FORMATS};
use crate::devices::Rasterizer;

/// 呼び返しに渡すものの列: 項目ごとの中身の並び。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Offers {
    /// 呼び返し。
    target: u32,
    /// 呼び返しに渡す値。
    context: u32,
    /// 残りの項目 (後ろから渡す)。
    rest: Vec<Vec<Vec<u8>>>,
}

impl Offers {
    /// 呼び返し `target` に `items` を順に渡す列。
    fn new((target, context): (Va, Param), mut items: Vec<Vec<Vec<u8>>>) -> Self {
        items.reverse();
        Offers { target: target.get(), context: context.0, rest: items }
    }

    /// 次の呼び出し。無ければ DD_OK。
    fn next(mut self) -> Step<Invoke, Offers> {
        let Some(item) = self.rest.pop() else { return Step::Done(Answer::new(DD_OK)) };
        let mut args: Vec<Argument> = item.into_iter().map(Argument::Block).collect();
        args.push(Argument::Value(self.context));
        Step::Ask(Invoke { target: self.target, args }, self)
    }
}

/// 呼び返しに渡すものを決める関数。
pub trait Offering {
    /// 引数の組。
    type Args: PortableArgs;

    /// 渡すものの列か、呼ばずに答える戻り値。
    ///
    /// # Errors
    ///
    /// 答えずに止まる訳。
    fn offers(state: Surfaces<'_>, args: Self::Args) -> Result<Result<Offers, u32>, Halt>;
}

/// [`Offering`] を、呼び返しが 0 を返せば止める [`Operation`] にする。
pub struct Offered<T>(PhantomData<T>);

impl<T: Offering> Operation for Offered<T> {
    type Args = T::Args;
    type State<'a> = Surfaces<'a>;
    type Ask = Invoke;
    type Next = Offers;

    fn start(state: Surfaces<'_>, args: T::Args) -> Result<Step<Invoke, Offers>, Halt> {
        Ok(match T::offers(state, args)? {
            Ok(offers) => offers.next(),
            Err(value) => Step::Done(Answer::new(value)),
        })
    }

    fn resume(_: Surfaces<'_>, offers: Offers, returned: Returned) -> Result<Step<Invoke, Offers>, Halt> {
        Ok(if returned.value == 0 { Step::Done(Answer::new(DD_OK)) } else { offers.next() })
    }
}

impl Table {
    /// `this` が IDirect3D7 のオブジェクトであることを確かめる。
    fn require_d3d7(&self, this: u32) -> Result<(), Halt> {
        if matches!(self.kind(this)?, Kind::Direct3d { .. }) { Ok(()) } else { Err(Halt::Refused(DdrawCase::NotDirect3d7.into())) }
    }

    /// IDirect3D・2・3 の版。
    fn root_of(&self, this: u32) -> Result<Root, Halt> {
        let other = || Halt::Refused(DdrawCase::OtherDirectDrawKind.into());
        let &Kind::Direct3d { version, .. } = self.kind(this)? else { return Err(other()) };
        match version {
            Direct3dVersion::First => Ok(Root::First),
            Direct3dVersion::Second => Ok(Root::Second),
            Direct3dVersion::Third => Ok(Root::Third),
            Direct3dVersion::Seventh => Err(other()),
        }
    }
}

/// IDirect3D7::EnumDevices。説明・名前・能力で呼び返す。
///
/// # 契約
/// - 拒む: IDirect3D7 でなければ扱わない使い方
/// - 後: 装置の順に呼び返し、0 が返れば止めて DD_OK @test(sake::guests d3d7fmt::the_default_host_matches_windows)
pub struct EnumDevices;

impl Offering for EnumDevices {
    type Args = (ComObject, Va, Param);

    fn offers(state: Surfaces<'_>, (this, target, context): Self::Args) -> Result<Result<Offers, u32>, Halt> {
        state.table.require_d3d7(this.0)?;
        let items = DEVICES.iter().map(|device| vec![device.desc.to_vec(), device.name.to_vec(), device.caps.to_vec()]);
        Ok(Ok(Offers::new((target, context), items.collect())))
    }
}

/// IDirect3D・2・3::EnumDevices。GUID・説明・名前・ハードウェアとソフトウェアの能力で呼び返す。
///
/// # 契約
/// - 拒む: IDirect3D・2・3 でなければ扱わない使い方
/// - 後: 版の並べる装置の順に呼び返し、0 が返れば止めて DD_OK @test(sake::guests d3d6lists::the_default_host_matches_windows)
pub struct EnumDevicesEarly;

impl Offering for EnumDevicesEarly {
    type Args = (ComObject, Va, Param);

    fn offers(state: Surfaces<'_>, (this, target, context): Self::Args) -> Result<Result<Offers, u32>, Halt> {
        let root = state.table.root_of(this.0)?;
        let items = root.listed().iter().map(|&rasterizer| {
            let [about, name] = described(rasterizer);
            let [hal, hel] = root.records(rasterizer);
            vec![guid_of(rasterizer).to_vec(), about.to_vec(), name.to_vec(), hal, hel]
        });
        Ok(Ok(Offers::new((target, context), items.collect())))
    }
}

/// IDirect3DDevice7::EnumTextureFormats。
///
/// # 契約
/// - 拒む: IDirect3DDevice7 でなければ扱わない使い方。呼び返しが NULL なら E_INVALIDARG @test(sake::guests d3d7fmt::the_default_host_matches_windows)
/// - 後: 装置の形式の順に呼び返し、0 が返れば止めて DD_OK @test(sake::guests d3d7fmt::the_default_host_matches_windows)
pub struct EnumTextureFormats;

impl Offering for EnumTextureFormats {
    type Args = (ComObject, Va, Param);

    fn offers(state: Surfaces<'_>, (this, target, context): Self::Args) -> Result<Result<Offers, u32>, Halt> {
        let rasterizer = state.table.any_device7(this.0)?.rasterizer;
        if target.get() == 0 {
            return Ok(Err(E_INVALIDARG));
        }
        let blocks: Vec<Vec<u8>> = match rasterizer {
            Rasterizer::Rgb | Rasterizer::Mmx | Rasterizer::Ramp => FORMATS.iter().map(|format| format.to_vec()).collect(),
            Rasterizer::Hal | Rasterizer::Tnl => HAL_TEXTURE_FORMATS.iter().map(|format| format.iter().flat_map(|word| word.to_le_bytes()).collect()).collect(),
        };
        Ok(Ok(Offers::new((target, context), blocks.into_iter().map(|block| vec![block]).collect())))
    }
}

/// IDirect3DDevice2・3::EnumTextureFormats。
///
/// # 契約
/// - 拒む: 古い版の装置でなければ扱わない使い方。呼び返しが NULL なら E_INVALIDARG
/// - 後: 版の形式の順に呼び返し、0 が返れば止めて DD_OK @test(sake::guests d3d6lists::the_default_host_matches_windows)
pub struct EnumTextureFormatsEarly;

impl Offering for EnumTextureFormatsEarly {
    type Args = (ComObject, Va, Param);

    fn offers(state: Surfaces<'_>, (this, target, context): Self::Args) -> Result<Result<Offers, u32>, Halt> {
        let core = state.table.core_of(this.0);
        let early = state.table.any_device7(core)?.early.as_ref().ok_or(Halt::Refused(DdrawCase::OtherDirectDrawKind.into()))?;
        if target.get() == 0 {
            return Ok(Err(E_INVALIDARG));
        }
        let items = texture_formats(early.edition, &FORMATS).into_iter().map(|block| vec![block]);
        Ok(Ok(Offers::new((target, context), items.collect())))
    }
}

/// IDirect3D7::EnumZBufferFormats。装置の GUID ごとの形式で呼び返す。
///
/// # 契約
/// - 後: RGB Emulation と MMX Emulation は 16 ビットとステンシル付きの順 (ddzdraw.golden) @test(sake::guests ddzdraw::the_default_host_matches_windows)
pub struct EnumZBufferFormats;

impl Offering for EnumZBufferFormats {
    type Args = (ComObject, Va, Va, Param);

    fn offers(mut state: Surfaces<'_>, (this, guid, target, context): Self::Args) -> Result<Result<Offers, u32>, Halt> {
        state.table.require_d3d7(this.0)?;
        let wanted = state.read(guid, 16)?;
        let items = depth_formats(Named::of(&wanted)).iter().map(|format| vec![format.iter().flat_map(|word| word.to_le_bytes()).collect()]);
        Ok(Ok(Offers::new((target, context), items.collect())))
    }
}

/// IDirect3D3::EnumZBufferFormats。
///
/// # 契約
/// - 拒む: 呼び返しが NULL か、並べない装置の GUID なら E_INVALIDARG @test(sake::guests d3d3zfmt::the_default_host_matches_windows)
pub struct EnumZBufferFormatsEarly;

impl Offering for EnumZBufferFormatsEarly {
    type Args = (ComObject, Va, Va, Param);

    fn offers(mut state: Surfaces<'_>, (this, guid, target, context): Self::Args) -> Result<Result<Offers, u32>, Halt> {
        state.table.root_of(this.0)?;
        let wanted = state.read(guid, 16)?;
        let Some(formats) = third_root_depth_formats(Named::of(&wanted)).filter(|_| target.get() != 0) else { return Ok(Err(E_INVALIDARG)) };
        let items = formats.iter().map(|format| vec![format.iter().flat_map(|word| word.to_le_bytes()).collect()]);
        Ok(Ok(Offers::new((target, context), items.collect())))
    }
}

/// IDirect3D・2・3::FindDevice。D3DFINDDEVICESEARCH の GUID (旗 2) の装置か、条件が無ければ HAL の GUID と能力を書く。
/// 無ければ何も書かず DDERR_NOTFOUND。
///
/// # Errors
///
/// IDirect3D・2・3 でない、ほかの条件、読み書きできない引数なら扱わない使い方。
///
/// # 契約
/// - 後: 見つけた装置の GUID と能力を構造体の 4 バイト目から書いて DD_OK @test(sake::guests d3d6lists::the_default_host_matches_windows)
pub fn find_device(mut state: Surfaces<'_>, (this, search, out): (ComObject, Va, Va)) -> Result<Answer, Halt> {
    let root = state.table.root_of(this.0)?;
    let asked = state.read(search, 32)?;
    let flags = asked.get(4..8).and_then(|word| word.first_chunk()).map(|word| u32::from_le_bytes(*word));
    let wanted = match flags {
        Some(0) => guid_of(Rasterizer::Hal),
        Some(2) => asked.get(16..32).ok_or(broken("装置の GUID"))?,
        _ => return Err(Halt::Refused(DdrawCase::OtherDeviceSearch.into())),
    };
    let Some(rasterizer) = root.find(wanted) else { return Ok(Answer::new(DDERR_NOTFOUND)) };
    let [hal, hel] = root.records(rasterizer);
    let found = [guid_of(rasterizer), &hal, &hel].concat();
    state.put(Va::new(out.get().wrapping_add(4)), &found)?;
    Ok(Answer::new(DD_OK))
}
