//! ID3DXSprite の表の行と、装置の方法の呼び方。処理は [`sake_d3dx9_core::sprite`] にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Api, Widths, api};
use sake::win::args::ComObject;
use sake::win::callback::{Arg, Callback, Then};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Guest, Keep};
use sake_d3dx9_core::sprite::operation::drawing::{Begin, Draw, End as Finish, Flush, OnLostDevice, OnResetDevice};
use sake_d3dx9_core::sprite::operation::object::{AddRef, Create, GetDevice, GetTransform, QueryInterface, Release, SetTransform, SetWorldViewLh, SetWorldViewRh};
use sake_d3dx9_core::sprite::operation::{Answered, Given, Method, Request, Screen, Scripted, script};
use sake_save::Save;

use super::{D3dx9, needs};

/// 借りる状態。
fn screen<'a>(ctx: &'a mut Ctx<'_, '_, D3dx9>) -> Screen<'a> {
    let floats = needs::floats(ctx, "ID3DXSprite").ok();
    let process = ctx.process();
    let (d3dx9, _, env) = ctx.parts();
    Screen { sprites: &mut d3dx9.sprites, guest: Guest::new(env, process), floats }
}

/// 装置を呼ぶ番地と引数が 32 ビットなので、32 ビットのプログラムの関数。
macro_rules! narrow {
    ($name:literal, $operation:ty) => {
        Api { widths: Widths::Narrow, ..api!(D3dx9, $name, step(screen) $operation) }
    };
}

/// 仮想関数の並びは d3dx9core.h の宣言の順。
pub(in crate::d3dx9) static ID3DXSPRITE: Interface = Interface {
    module: sake::win::api::Dll::D3dx9,
    name: "ID3DXSprite",
    slots: &[
        Slot::Api(narrow!("ID3DXSprite::QueryInterface", Scripted<QueryInterface>)),
        Slot::Api(narrow!("ID3DXSprite::AddRef", Scripted<AddRef>)),
        Slot::Api(narrow!("ID3DXSprite::Release", Scripted<Release>)),
        Slot::Api(narrow!("ID3DXSprite::GetDevice", Scripted<GetDevice>)),
        Slot::Api(narrow!("ID3DXSprite::GetTransform", Scripted<GetTransform>)),
        Slot::Api(narrow!("ID3DXSprite::SetTransform", Scripted<SetTransform>)),
        Slot::Api(narrow!("ID3DXSprite::SetWorldViewRH", Scripted<SetWorldViewRh>)),
        Slot::Api(narrow!("ID3DXSprite::SetWorldViewLH", Scripted<SetWorldViewLh>)),
        Slot::Api(narrow!("ID3DXSprite::Begin", Scripted<Begin>)),
        Slot::Api(narrow!("ID3DXSprite::Draw", Scripted<Draw>)),
        Slot::Api(narrow!("ID3DXSprite::Flush", Scripted<Flush>)),
        Slot::Api(narrow!("ID3DXSprite::End", Scripted<Finish>)),
        Slot::Api(narrow!("ID3DXSprite::OnLostDevice", Scripted<OnLostDevice>)),
        Slot::Api(narrow!("ID3DXSprite::OnResetDevice", Scripted<OnResetDevice>)),
    ],
};

/// 実装している d3dx9 の関数。
pub(in crate::d3dx9) static APIS: [Api; 1] = [narrow!("D3DXCreateSprite", Create)];

/// 装置の方法を呼び、戻ったら `then`。
pub(super) fn invoke(ctx: &mut Ctx<'_, '_, D3dx9>, method: Method, then: Then) -> Result<Reply, End> {
    if let Some(object) = method.frees {
        ctx.free_com_object(object)?;
    }
    let target = match ctx.method_at(ComObject(method.object), method.slot)? {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    let mut args = vec![Arg::Value(method.object)];
    args.extend(method.args.into_iter().map(|given| match given {
        Given::Value(value) => Arg::Value(value),
        Given::Block(bytes) => Arg::Block(bytes),
    }));
    Ok(Reply::Call(Callback { target, args, then }))
}

impl Carry<D3dx9> for Request {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, D3dx9>, keep: Keep<N>) -> Result<Carried<Answered, N>, End> {
        let method = match self {
            Request::Call(method) => method,
            Request::Create(sprite) => {
                let object = ctx.com_object(&ID3DXSPRITE)?;
                let sprites = &mut ctx.dll_mut().sprites;
                sprites.adopt(object, *sprite);
                script::pop(sprites, object).map(|(method, _)| method).ok_or(state("作ったばかりのスプライトに呼ぶものが無い"))?
            }
        };
        invoke(ctx, method, keep.then()).map(Carried::Later)
    }

    fn received(arrived: Arrived<'_>) -> Result<Answered, End> {
        answered(arrived)
    }
}

/// 装置の呼び出しの戻り。
pub(super) fn answered(arrived: Arrived<'_>) -> Result<Answered, End> {
    match arrived {
        Arrived::Long(..) => Err(state("x64 の手続きの 32 ビットに収まらない答え")),
        Arrived::Returned(result, contents) => Ok(Answered { result, contents: contents.to_vec() }),
        Arrived::Woken(_) => Err(state("装置の呼び出しの戻りを待つ続きに、待ちの解けた知らせが届いた")),
    }
}
