//! 資源の見え方 (ID3D11ShaderResourceView・RenderTargetView・DepthStencilView・UnorderedAccessView と ID3D10 の面) を作る。
//! 説明の確かめ方は [`crate::view`]。
//!
//! 実機 (guest/d3d11make.golden・d3d11planes.golden・d3d11uav1.golden・d3d10view.golden)。

use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::Kind;
use super::child::Child;
use super::creating::{Created, Creating, Placed, declined, placed, placing, words};
use super::lookup::{device, missing, object_of, profile};
use super::making::{Making, Which};
use super::parts::View;
use super::resources::found;
use crate::cases::D3d11CoreCase;
use crate::describe::Refused;
use crate::faces::{Face, Iid};
use crate::lives::{Id, Objects};
use crate::resource::{MISC_STRUCTURED, Resource};
use crate::view::{self, Role, check, ten_desc};

mod handing;
#[cfg(test)]
mod tests;

pub use handing::{GetResource, GetResource10};

/// S_FALSE。
const S_FALSE: u32 = 1;

/// 見え方を作る関数の引数: 装置、資源、説明、出力先。
type Args = (ComObject, ComObject, Va, Va);

/// 説明の読み方。
#[derive(Clone, Copy)]
enum Form {
    /// 版 0 の説明。
    Plain,
    /// 版 1 の説明 (面の番号を持つ)。
    Later,
    /// D3D10 の装置の説明。
    Ten,
}

/// 作る見え方。
#[derive(Clone, Copy)]
struct Wanted {
    role: Role,
    form: Form,
}

/// 読んだ説明: 版 0 の語と面の番号。
type Asked = Result<(Option<[u32; 6]>, u32), Refused>;

fn asked(creating: &mut Creating<'_>, wanted: Wanted, (this, desc): (ComObject, Va)) -> Result<Asked, Halt> {
    let guest = &mut creating.guest;
    Ok(match wanted.form {
        Form::Plain => Ok((match wanted.role {
            Role::Shader | Role::Depth => words::<6>(guest, desc)?,
            Role::Target | Role::Unordered => words::<5>(guest, desc)?.map(|[a, b, c, d, e]| [a, b, c, d, e, 0]),
        }, 0)),
        Form::Later => {
            let words = match wanted.role {
                Role::Target | Role::Unordered => words::<6>(guest, desc)?.map(|[a, b, c, d, e, f]| [a, b, c, d, e, f, 0]),
                Role::Shader | Role::Depth => words::<7>(guest, desc)?,
            };
            let split = words.map(|words| view::split(wanted.role, words));
            Ok(match split {
                Some((asked, plane)) => (Some(asked), plane),
                None => (None, 0),
            })
        }
        Form::Ten => {
            let profile = profile(creating.objects, this.0)?;
            // シェーダの見え方の説明は 6 語、他は 5 語。
            let words = match wanted.role {
                Role::Shader => words::<6>(guest, desc)?,
                Role::Target | Role::Depth | Role::Unordered => words::<5>(guest, desc)?.map(|[a, b, c, d, e]| [a, b, c, d, e, 0]),
            };
            words.map(|words| ten_desc(wanted.role, words, profile)).transpose().map(|asked| (asked, 0))
        }
    })
}

/// 面 `this` の資源の番号と、中身の持ち主の状態。
fn resource(objects: &Objects<Kind>, this: ComObject) -> Result<(Id, &crate::object::parts::Resource), Halt> {
    let (id, root) = found(objects, this)?;
    let Kind::Child(Child::Resource(resource)) = &object_of(objects, root)?.kind else {
        return Err(Halt::Refused(D3d11CoreCase::NotResource.into()));
    };
    Ok((id, resource))
}

/// D3D10 の装置の見え方の、D3D10 の面。
fn ten_face(made: &View, holds: &Resource<crate::object::parts::Memory>) -> Result<Face, Halt> {
    let shape = crate::faces::Shape::View(made.role, made.legacy(holds.misc & MISC_STRUCTURED != 0));
    let iid = match made.role {
        Role::Shader => Some(Iid::ShaderResourceView10),
        Role::Target => Some(Iid::RenderTargetView10),
        Role::Depth => Some(Iid::DepthStencilView10),
        Role::Unordered => None,
    };
    iid.and_then(|iid| shape.answer(iid)).ok_or_else(|| missing("D3D10 の装置の見え方に D3D10 の面が無い"))
}

/// 装置 `this` の、資源 `source` の見え方を `out` へ作る。
fn create(mut creating: Creating<'_>, wanted: Wanted, (this, source, desc, out): Args) -> Created {
    let (device, _) = device(creating.objects, this.0)?;
    if source.0 == 0 {
        return declined(creating.guest, out, Refused::Bad);
    }
    let (asked, plane) = match asked(&mut creating, wanted, (this, desc))? {
        Ok(asked) => asked,
        Err(refused) => return declined(creating.guest, out, refused),
    };
    let (id, holds) = resource(creating.objects, source)?;
    let checked = check(wanted.role, id, holds, asked).and_then(|view| if plane == 0 { Ok(view) } else { Err(Refused::Bad) });
    let made = match checked {
        Ok(made) => made,
        Err(refused) => return declined(creating.guest, out, refused),
    };
    if out.get() == 0 {
        return Ok(Step::Done(Answer::new(S_FALSE)));
    }
    let then = match wanted.form {
        Form::Ten => Some(ten_face(&made, holds)?),
        Form::Plain | Form::Later => None,
    };
    let which = Which::New { kind: Box::new(Kind::Child(Child::View(made))), parents: vec![device], held: vec![id] };
    Ok(Step::Ask(Making { which, face: Face::Main, then }, placing(out)))
}

/// 見え方を作る方法の操作。
macro_rules! viewing {
    ($(#[$doc:meta])* $name:ident => $role:ident, $form:ident) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = Args;
            type State<'a> = Creating<'a>;
            type Ask = Making;
            type Next = Placed;

            fn start(creating: Creating<'_>, args: Args) -> Created {
                create(creating, Wanted { role: Role::$role, form: Form::$form }, args)
            }

            fn resume(creating: Creating<'_>, next: Placed, address: u32) -> Created {
                placed(creating, next, address)
            }
        }
    };
}

viewing! {
    /// ID3D11Device::CreateShaderResourceView。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateShaderResourceView => Shader, Plain
}

viewing! {
    /// ID3D11Device::CreateRenderTargetView。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateRenderTargetView => Target, Plain
}

viewing! {
    /// ID3D11Device::CreateDepthStencilView。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateDepthStencilView => Depth, Plain
}

viewing! {
    /// ID3D11Device::CreateUnorderedAccessView。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateUnorderedAccessView => Unordered, Plain
}

viewing! {
    /// ID3D11Device3::CreateShaderResourceView1。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE。面の番号は 0 だけを受ける @test(sake::guests d3d11planes::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateShaderResourceView1 => Shader, Later
}

viewing! {
    /// ID3D11Device3::CreateRenderTargetView1。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE。面の番号は 0 だけを受ける @test(sake::guests d3d11planes::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateRenderTargetView1 => Target, Later
}

viewing! {
    /// ID3D11Device3::CreateUnorderedAccessView1。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明なら参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE。面の番号は 0 だけを受ける @test(sake::guests d3d11uav1::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateUnorderedAccessView1 => Unordered, Later
}

viewing! {
    /// ID3D10Device1::CreateShaderResourceView。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明ならD3D10 の面の参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10view::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateShaderResourceView10 => Shader, Ten
}

viewing! {
    /// ID3D10Device1::CreateShaderResourceView1。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明ならD3D10 の面の参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10view::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateShaderResourceView101 => Shader, Ten
}

viewing! {
    /// ID3D10Device1::CreateRenderTargetView。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明ならD3D10 の面の参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10view::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateRenderTargetView10 => Target, Ten
}

viewing! {
    /// ID3D10Device1::CreateDepthStencilView。
    ///
    /// # 契約
    /// - 拒む: 装置と資源でない、測っていない段・組、読み書きできない番地
    /// - 後: 受ける説明ならD3D10 の面の参照 1 の見え方で S_OK、NULL の資源と誤った説明は E_INVALIDARG で NULL。出力先が NULL の受ける説明は S_FALSE @test(sake::guests d3d10view::the_default_host_matches_windows) @test(sake_d3d11_core::object::viewing::tests::a_null_resource_is_declined)
    CreateDepthStencilView10 => Depth, Ten
}
