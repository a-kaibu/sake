//! 状態の物 (混ぜ方・深さとステンシル・塗り方・標本の取り方) を作る。
//!
//! 実機 (guest/d3d11make.golden・d3d10state.golden・d3d11state.golden・d3d11later.golden): 説明は使わない欄を決まった値に直して持ち、直した説明が同じなら同じ物を返す。

use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Kind;
use super::child::Child;
use super::lookup::device;
use super::making::{Making, Which};
use super::parts::State;
use crate::describe::Refused;
use crate::faces::Face;
use crate::lives::Objects;
use crate::refusal::refusal;
use crate::states::{Class, blend, blend1, blend10, depth, raster, raster2, sampler};

mod resources;
mod surfaces;
pub use resources::{Building, CreateBuffer, CreateBuffer10, CreateTexture1D, CreateTexture1D10, CreateTexture2D, CreateTexture2D1, CreateTexture2D10, CreateTexture3D, CreateTexture3D1, CreateTexture3D10, Next, Stage};
pub use surfaces::{CreateSurface, Surfacing};
#[cfg(test)]
mod tests;

/// S_OK。
const S_OK: u32 = 0;
/// S_FALSE。
const S_FALSE: u32 = 1;

/// 作る関数が見る、オブジェクトの表とゲストのメモリ。
pub struct Creating<'a> {
    /// オブジェクトの表。
    pub objects: &'a Objects<Kind>,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 作った後の続き: 面の番地の出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Placed {
    /// 出力先の番地。
    out: u32,
}

pub(super) type Created = Result<Step<Making, Placed>, Halt>;

/// 読んで直した説明。
type Checked = Result<Result<Vec<u32>, Refused>, Halt>;

/// 説明の語。NULL は読まない。
pub(super) fn words<const N: usize>(guest: &mut Guest<'_>, desc: Va) -> Result<Option<[u32; N]>, Halt> {
    if desc.get() == 0 {
        return Ok(None);
    }
    guest.words(desc).map(Some)
}

fn blend_of(guest: &mut Guest<'_>, desc: Va) -> Checked {
    Ok(words::<66>(guest, desc)?.ok_or(Refused::Bad).and_then(|desc| blend(&desc)))
}

fn blend1_of(guest: &mut Guest<'_>, desc: Va) -> Checked {
    Ok(words::<82>(guest, desc)?.ok_or(Refused::Bad).and_then(|desc| blend1(&desc)))
}

fn blend10_of(guest: &mut Guest<'_>, desc: Va) -> Checked {
    Ok(words::<17>(guest, desc)?.ok_or(Refused::Bad).and_then(|desc| blend10(&desc)))
}

fn depth_of(guest: &mut Guest<'_>, desc: Va) -> Checked {
    Ok(words(guest, desc)?.ok_or(Refused::Bad).and_then(depth))
}

/// 版 0 の塗り方の説明は 10 語で、切り抜きの数の欄が無い。
fn raster_of(guest: &mut Guest<'_>, desc: Va) -> Checked {
    Ok(words::<10>(guest, desc)?.ok_or(Refused::Bad).and_then(|[a, b, c, d, e, f, g, h, i, j]| raster([a, b, c, d, e, f, g, h, i, j, 0])))
}

fn raster1_of(guest: &mut Guest<'_>, desc: Va) -> Checked {
    Ok(words(guest, desc)?.ok_or(Refused::Bad).and_then(raster))
}

fn raster2_of(guest: &mut Guest<'_>, desc: Va) -> Checked {
    Ok(words(guest, desc)?.ok_or(Refused::Bad).and_then(raster2))
}

fn sampler_of(guest: &mut Guest<'_>, desc: Va) -> Checked {
    Ok(words(guest, desc)?.ok_or(Refused::Bad).and_then(sampler))
}

/// 作る状態。
#[derive(Clone, Copy)]
struct Wanted {
    class: Class,
    face: Face,
    check: fn(&mut Guest<'_>, Va) -> Checked,
}

/// 装置 `this` の、`desc` の説明の状態を `out` へ作る。
fn create(mut creating: Creating<'_>, wanted: Wanted, this: ComObject, (desc, out): (Va, Va)) -> Created {
    let checked = (wanted.check)(&mut creating.guest, desc)?;
    let (device, _) = device(creating.objects, this.0)?;
    let desc = match checked {
        Ok(desc) => desc,
        // ID3D10Device の CreateBlendState と CreateBlendState1 は、拒んだ出力先に書かない。
        Err(refused) => return declined(creating.guest, if wanted.face == Face::D3d10Blend { Va::new(0) } else { out }, refused),
    };
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(S_FALSE)));
    }
    let state = State { class: wanted.class, device, desc };
    let known = creating.objects.find(|object| matches!(&object.kind, Kind::Child(Child::State(known)) if *known == state));
    let which = match known {
        Some(id) => Which::Known(id),
        None => Which::New { kind: Box::new(Kind::Child(Child::State(state))), parents: vec![device], held: Vec::new() },
    };
    Ok(Step::Ask(Making { which, face: wanted.face, then: None }, Placed { out: out.get() }))
}

/// 作れなかった答え。出力先が NULL でなければ NULL を書く。
pub(super) fn declined<A, N>(mut guest: Guest<'_>, out: Va, refused: Refused) -> Result<Step<A, N>, Halt> {
    let code = refusal(refused)?;
    if out.get() != 0 {
        guest.write(out, &0u32.to_le_bytes())?;
    }
    Ok(Step::Done(Answer::new(code)))
}

/// 出力先 `out` へ面の番地を書く続き。
pub(super) const fn placing(out: Va) -> Placed {
    Placed { out: out.get() }
}

/// 見せた面の番地を出力先へ書く。
pub(super) fn placed(mut creating: Creating<'_>, next: Placed, address: u32) -> Created {
    creating.guest.write(Va::new(next.out), &address.to_le_bytes())?;
    Ok(Step::Done(Answer::new(S_OK)))
}

/// 状態を一つ作る方法の操作。
macro_rules! creating {
    ($(#[$doc:meta])* $name:ident => $class:ident, $face:ident, $check:ident) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = (ComObject, Va, Va);
            type State<'a> = Creating<'a>;
            type Ask = Making;
            type Next = Placed;

            fn start(creating: Creating<'_>, (this, desc, out): Self::Args) -> Created {
                create(creating, Wanted { class: Class::$class, face: Face::$face, check: $check }, this, (desc, out))
            }

            fn resume(creating: Creating<'_>, next: Placed, address: u32) -> Created {
                placed(creating, next, address)
            }
        }
    };
}

creating! {
    /// ID3D11Device::CreateBlendState。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら混ぜ方の状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateBlendState => Blend, Main, blend_of
}

creating! {
    /// ID3D11Device1::CreateBlendState1。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら混ぜ方の状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11state::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateBlendState1 => Blend, Main, blend1_of
}

creating! {
    /// ID3D11Device::CreateDepthStencilState。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら深さとステンシルの状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateDepthStencilState => Depth, Main, depth_of
}

creating! {
    /// ID3D11Device::CreateRasterizerState。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateRasterizerState => Raster, Main, raster_of
}

creating! {
    /// ID3D11Device1::CreateRasterizerState1。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11state::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateRasterizerState1 => Raster, Main, raster1_of
}

creating! {
    /// ID3D11Device3::CreateRasterizerState2。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら塗り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11later::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateRasterizerState2 => Raster, Main, raster2_of
}

creating! {
    /// ID3D11Device::CreateSamplerState。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら標本の取り方の状態で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateSamplerState => Sampler, Main, sampler_of
}

creating! {
    /// ID3D10Device1::CreateBlendState。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら混ぜ方の状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10state::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateBlendState10 => Blend, D3d10Blend, blend10_of
}

creating! {
    /// ID3D10Device1::CreateBlendState1。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら混ぜ方の状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10state::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateBlendState101 => Blend, D3d10Blend, blend_of
}

creating! {
    /// ID3D10Device1::CreateDepthStencilState。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら深さとステンシルの状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10state::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateDepthStencilState10 => Depth, D3d10Depth, depth_of
}

creating! {
    /// ID3D10Device1::CreateRasterizerState。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら塗り方の状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10state::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateRasterizerState10 => Raster, D3d10Raster, raster_of
}

creating! {
    /// ID3D10Device1::CreateSamplerState。
    ///
    /// # 契約
    /// - 拒む: 装置でないか、読み書きできない番地
    /// - 後: 受ける説明なら標本の取り方の状態の D3D10 の面で S_OK、誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10state::the_default_host_matches_windows) @test(sake_d3d11_core::object::creating::tests::equal_descriptions_share_one_state)
    CreateSamplerState10 => Sampler, D3d10Sampler, sampler_of
}
