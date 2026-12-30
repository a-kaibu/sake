//! シェーダと頂点の並び (ID3D11InputLayout) を作る。
//!
//! 実機 (guest/d3d11shader.golden・d3d11linkage.golden・d3d10objects.golden)。

use std::rc::Rc;

use sake_raster::shading::program::reader;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Kind;
use super::child::Child;
use super::creating::{Created, Creating, Placed, declined, placed, placing};
use super::lookup::{device, object_of};
use super::making::{Making, Which};
use super::parts::Shader;
use crate::address::Table;
use crate::cases::D3d11CoreCase;
use crate::describe::Refused;
use crate::dxbc::{Stage, parse, signature};
use crate::faces::Face;
use crate::lives::{Id, Objects};
use crate::ten::shader_model;
use crate::vertices::{Element, matched};

#[cfg(test)]
mod tests;

/// S_FALSE。
const S_FALSE: u32 = 1;
/// 測った要素の数の上限。
const MOST_ELEMENTS: u32 = 32;
/// 読む意味の名前の長さの上限。
const LONGEST_NAME: usize = 256;

fn bad_pointer() -> Halt {
    Halt::Refused(D3d11CoreCase::BadPointer.into())
}

/// ゲストの DXBC を `read` で読む。NULL と 4 バイト未満は読まない。
fn program<T>(guest: &mut Guest<'_>, (code, size): (Va, DataLength), read: fn(&[u8]) -> Option<T>) -> Result<Option<T>, Halt> {
    if code.get() == 0 || size.0 < 4 {
        return Ok(None);
    }
    let len = usize::try_from(size.0).map_err(|_| bad_pointer())?;
    let bytes = guest.read_vec(code, len)?;
    Ok(read(&bytes))
}

/// 面 `this` が装置 `owner` のクラスの結び付きであること。
fn linked(objects: &Objects<Kind>, this: ComObject, owner: Id) -> Result<(), Halt> {
    let id = objects.id(this.0).ok_or_else(|| Halt::Refused(D3d11CoreCase::NotObject.into()))?;
    let ours = matches!(object_of(objects, id)?.kind, Kind::Child(Child::Linkage(_))) && objects.above(id, |kind| matches!(kind, Kind::Device(_))) == Some(owner);
    if ours { Ok(()) } else { Err(Halt::Refused(D3d11CoreCase::NotInstance.into())) }
}

/// 作る物を装置 `device` の子にして、`face` の面で返す頼み。
fn child(device: Id, made: Child, face: Face, out: Va) -> Created {
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(S_FALSE)));
    }
    let which = Which::New { kind: Box::new(Kind::Child(made)), parents: vec![device], held: Vec::new() };
    Ok(Step::Ask(Making { which, face, then: None }, placing(out)))
}

/// 作るシェーダの段と面。
#[derive(Clone, Copy)]
struct Wanted {
    stage: Stage,
    face: Face,
}

/// シェーダを作る関数の引数: 装置、コード、長さ、クラスの結び付き、出力先。
type Args = (ComObject, Va, DataLength, ComObject, Va);

fn shader(mut creating: Creating<'_>, Wanted { stage, face }: Wanted, (this, code, size, linkage, out): Args) -> Created {
    let (device, state) = device(creating.objects, this.0)?;
    let level = state.level();
    // 同じ装置の結び付きは、インターフェイスの無いシェーダの作成を変えない (guest/d3d11linkage.golden)。
    if linkage.0 != 0 {
        linked(creating.objects, linkage, device)?;
    }
    let Some(found) = program(&mut creating.guest, (code, size), parse)?.filter(|found| found.stage == stage) else {
        return declined(creating.guest, out, Refused::Bad);
    };
    // ID3D10Device は装置の段の版まで。
    if face != Face::Main && found.model > shader_model(level) {
        return declined(creating.guest, out, Refused::Bad);
    }
    if found.model > (5, 0) {
        return Err(Halt::Refused(D3d11CoreCase::ShaderModel.into()));
    }
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(S_FALSE)));
    }
    let code = stage.runs().and_then(|stage| reader::parse(stage, &found.words)).map(Rc::new);
    child(device, Child::Shader(Shader { stage, code }), face, out)
}

/// ゲストの要素の並びを読む。
fn elements(guest: &mut Guest<'_>, base: Va, many: DataLength) -> Result<Vec<Element>, Halt> {
    if many.0 > MOST_ELEMENTS {
        return Err(Halt::Refused(D3d11CoreCase::LayoutElements.into()));
    }
    let mut found = Vec::new();
    for at in 0..many.0 {
        let entry = Table { base: base.get(), stride: 28 }.at(at).ok_or_else(bad_pointer)?;
        let [name, index, format, slot, offset, class, rate] = guest.words::<7>(Va::new(entry))?;
        let name = guest.c_string(Va::new(name), LONGEST_NAME)?.ok_or_else(|| Halt::Refused(D3d11CoreCase::LayoutElements.into()))?;
        found.push(Element { name, index, format, slot, offset, class, rate });
    }
    Ok(found)
}

/// 頂点の並びを作る関数の引数: 装置、要素の並び、数、コード、長さ、出力先。
type Laid = (ComObject, Va, DataLength, Va, DataLength, Va);

fn layout(mut creating: Creating<'_>, face: Face, (this, base, many, code, size, out): Laid) -> Created {
    let (device, _) = device(creating.objects, this.0)?;
    let elements = elements(&mut creating.guest, base, many)?;
    let inputs = program(&mut creating.guest, (code, size), signature)?;
    let places = match inputs.ok_or(Refused::Bad).and_then(|inputs| matched(&inputs, &elements)) {
        Ok(places) => places,
        Err(refused) => return declined(creating.guest, out, refused),
    };
    child(device, Child::Layout(Rc::new(places)), face, out)
}

/// 作る方法の操作。
macro_rules! shading {
    ($(#[$doc:meta])* $name:ident: $args:ty => |$creating:ident, $given:pat_param| $start:expr) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Creating<'a>;
            type Ask = Making;
            type Next = Placed;

            fn start($creating: Creating<'_>, $given: Self::Args) -> Created {
                $start
            }

            fn resume(creating: Creating<'_>, next: Placed, address: u32) -> Created {
                placed(creating, next, address)
            }
        }
    };
}

shading! {
    /// ID3D11Device::CreateVertexShader。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない版、読み書きできない番地
    /// - 後: 良い頂点シェーダの入れ物なら参照 1 のシェーダで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake_d3d11_core::object::shading::tests::no_code_makes_no_shader)
    CreateVertexShader: Args => |creating, args| shader(creating, Wanted { stage: Stage::Vertex, face: Face::Main }, args)
}

shading! {
    /// ID3D11Device::CreateHullShader。
    ///
    /// # 契約
    /// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地
    /// - 後: 他の段の入れ物は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake_d3d11_core::object::shading::tests::no_code_makes_no_shader)
    CreateHullShader: Args => |creating, args| shader(creating, Wanted { stage: Stage::Hull, face: Face::Main }, args)
}

shading! {
    /// ID3D11Device::CreateDomainShader。
    ///
    /// # 契約
    /// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地
    /// - 後: 他の段の入れ物は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake_d3d11_core::object::shading::tests::no_code_makes_no_shader)
    CreateDomainShader: Args => |creating, args| shader(creating, Wanted { stage: Stage::Domain, face: Face::Main }, args)
}

shading! {
    /// ID3D11Device::CreateGeometryShader。
    ///
    /// # 契約
    /// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地
    /// - 後: 他の段の入れ物は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake_d3d11_core::object::shading::tests::no_code_makes_no_shader)
    CreateGeometryShader: Args => |creating, args| shader(creating, Wanted { stage: Stage::Geometry, face: Face::Main }, args)
}

shading! {
    /// ID3D11Device::CreatePixelShader。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない版、読み書きできない番地
    /// - 後: 良い画素シェーダの入れ物なら参照 1 のシェーダで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake_d3d11_core::object::shading::tests::no_code_makes_no_shader)
    CreatePixelShader: Args => |creating, args| shader(creating, Wanted { stage: Stage::Pixel, face: Face::Main }, args)
}

shading! {
    /// ID3D11Device::CreateComputeShader。
    ///
    /// # 契約
    /// - 拒む: この段の良い入れ物 (測っていない)、装置でない、読み書きできない番地
    /// - 後: 他の段の入れ物は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake_d3d11_core::object::shading::tests::no_code_makes_no_shader)
    CreateComputeShader: Args => |creating, args| shader(creating, Wanted { stage: Stage::Compute, face: Face::Main }, args)
}

shading! {
    /// ID3D10Device1::CreateVertexShader (クラスの結び付きの引数が無い)。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない版、読み書きできない番地
    /// - 後: 装置の段の版までの良い入れ物なら D3D10 の面のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
    CreateVertexShader10: (ComObject, Va, DataLength, Va) => |creating, (this, code, size, out)| {
        shader(creating, Wanted { stage: Stage::Vertex, face: Face::D3d10VertexShader }, (this, code, size, ComObject(0), out))
    }
}

shading! {
    /// ID3D10Device1::CreateGeometryShader (クラスの結び付きの引数が無い)。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない版、読み書きできない番地
    /// - 後: 装置の段の版までの良い入れ物なら D3D10 の面のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
    CreateGeometryShader10: (ComObject, Va, DataLength, Va) => |creating, (this, code, size, out)| {
        shader(creating, Wanted { stage: Stage::Geometry, face: Face::D3d10GeometryShader }, (this, code, size, ComObject(0), out))
    }
}

shading! {
    /// ID3D10Device1::CreatePixelShader (クラスの結び付きの引数が無い)。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない版、読み書きできない番地
    /// - 後: 装置の段の版までの良い入れ物なら D3D10 の面のシェーダで S_OK、他は E_INVALIDARG で NULL @test(sake::guests d3d10objects::the_default_host_matches_windows)
    CreatePixelShader10: (ComObject, Va, DataLength, Va) => |creating, (this, code, size, out)| {
        shader(creating, Wanted { stage: Stage::Pixel, face: Face::D3d10PixelShader }, (this, code, size, ComObject(0), out))
    }
}

shading! {
    /// ID3D11Device::CreateInputLayout。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない並び、読み書きできない番地
    /// - 後: 頂点シェーダの入力に合う並びなら参照 1 の並びで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d11shader::the_default_host_matches_windows) @test(sake_d3d11_core::object::shading::tests::no_code_makes_no_shader)
    CreateInputLayout: Laid => |creating, args| layout(creating, Face::Main, args)
}

shading! {
    /// ID3D10Device1::CreateInputLayout。
    ///
    /// # 契約
    /// - 拒む: 装置でない、測っていない並び、読み書きできない番地
    /// - 後: 頂点シェーダの入力に合う並びなら参照 1 の並びで S_OK、他は E_INVALIDARG で NULL。出力先が NULL なら作らず S_FALSE @test(sake::guests d3d10objects::the_default_host_matches_windows) @test(sake_d3d11_core::object::shading::tests::no_code_makes_no_shader)
    CreateInputLayout10: Laid => |creating, args| layout(creating, Face::D3d10Layout, args)
}
