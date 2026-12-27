//! テクスチャの段の面と、裏の面を渡すこと。
//!
//! 実機 (guest/d3d8init.golden): 同じ段はいつも同じ番地で、渡すたびにテクスチャの参照が一つ増える。無い裏の面の番号は、装置では NULL を
//! 書き、スワップチェーンでは何も書かない。

use core::marker::PhantomData;

use sake_winapi::args::{ComObject, Index, ValueType};
use sake_num::host_len;
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::cases::D3d8Case;
use super::held::give;
use super::query::{Shaped, Textured};
use super::resource::Resourcing;
use super::texture::{Mips, Subresource};
use super::update::Layout;
use super::words::write_words;
use crate::common::table::Counting;
use crate::common::INVALIDCALL;

#[cfg(test)]
mod tests;

/// 面を渡す方法が種類に尋ねること。
pub trait Handing: Shaped + Counting<Vec<u8>> {
    /// テクスチャの `index` 番目の段を、前に渡した物。
    fn handed(&self, index: usize) -> Option<u32>;

    /// IDirect3DDevice8 なら、その裏の面。
    fn device_backs(&self) -> Option<&[u32]>;

    /// IDirect3DSwapChain8 なら、その裏の面。
    fn chain_backs(&self) -> Option<&[u32]>;
}

/// テクスチャ `texture` の `index` 番目の段の物を作り、表とテクスチャに覚え、番地を返す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewFace {
    /// テクスチャ。
    pub texture: u32,
    /// 段の番号。
    pub index: usize,
    /// 立体の段か。
    pub volume: bool,
}

impl Ask for NewFace {
    type Reply = u32;
}

fn not_object() -> Halt {
    Halt::Refused(D3d8Case::NotDirect3dObject.into())
}

/// テクスチャ `this` の面 `face` の `level` 段を `out` へ書く。
///
/// # 契約
/// - 拒む: テクスチャでない、書けない出力先なら止まる
/// - 後: 渡した段があればそれを、無ければ作る頼み。無い面か段は NULL を書いて INVALIDCALL @test(tests::a_level_is_handed_once) @test(tests::a_missing_level_writes_null)
fn hand<K: Handing>(state: Resourcing<'_, K>, this: ComObject, Subresource { face, level }: Subresource, out: Va) -> Result<Step<NewFace, Va>, Halt> {
    let Resourcing { objects, mut guest } = state;
    let Textured { layout, levels, .. } = objects.get_mut(&this.0).and_then(|object| object.kind.textured()).ok_or_else(not_object)?;
    let Some(index) = (Mips { layout, levels }).index(Subresource { face, level }) else {
        write_words(&mut guest, out, &[0])?;
        return Ok(Step::Done(Answer::new(INVALIDCALL)));
    };
    match objects.get(&this.0).and_then(|object| object.kind.handed(index)) {
        Some(object) => give(objects, &mut guest, object, out).map(Step::Done),
        None => Ok(Step::Ask(NewFace { texture: this.0, index, volume: layout == Layout::Volume }, out)),
    }
}

/// 段の面の指し方。
pub trait Addressed {
    /// 引数の組。
    type Args: PortableArgs;

    /// テクスチャ、面と段、出力先。
    fn split(args: Self::Args) -> (ComObject, Subresource, Va);
}

/// 段の番号だけで指す (GetSurfaceLevel・GetVolumeLevel)。
pub struct ByLevel;

impl Addressed for ByLevel {
    type Args = (ComObject, Index, Va);

    fn split((this, level, out): Self::Args) -> (ComObject, Subresource, Va) {
        (this, Subresource { face: 0, level: level.0 }, out)
    }
}

/// 面と段の番号で指す (GetCubeMapSurface)。
pub struct ByFace;

impl Addressed for ByFace {
    type Args = (ComObject, ValueType, Index, Va);

    fn split((this, face, level, out): Self::Args) -> (ComObject, Subresource, Va) {
        (this, Subresource { face: face.0, level: level.0 }, out)
    }
}

/// IDirect3DTexture8::GetSurfaceLevel・IDirect3DVolumeTexture8::GetVolumeLevel・IDirect3DCubeTexture8::GetCubeMapSurface。
pub struct GetSurface<K, A>(PhantomData<(K, A)>);

impl<K: Handing + 'static, A: Addressed + 'static> Operation for GetSurface<K, A> {
    type Args = A::Args;
    type State<'a> = Resourcing<'a, K>;
    type Ask = NewFace;
    type Next = Va;

    fn start(state: Resourcing<'_, K>, args: A::Args) -> Result<Step<NewFace, Va>, Halt> {
        let (this, at, out) = A::split(args);
        hand(state, this, at, out)
    }

    fn resume(state: Resourcing<'_, K>, out: Va, object: u32) -> Result<Step<NewFace, Va>, Halt> {
        let Resourcing { objects, mut guest } = state;
        give(objects, &mut guest, object, out).map(Step::Done)
    }
}

/// IDirect3DDevice8::GetBackBuffer。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 参照を増やした裏の面を書いて D3D_OK (種類は見ない)。無い番号は NULL を書いて INVALIDCALL @test(tests::a_missing_back_buffer)
///
/// # Errors
/// 上の拒む場合。
pub fn get_back_buffer<K: Handing>(state: Resourcing<'_, K>, (this, index, _kind, out): (ComObject, Index, ValueType, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let backs = objects.get(&this.0).and_then(|object| object.kind.device_backs()).ok_or_else(not_object)?;
    let Some(back) = backs.get(host_len(index.0)).copied() else {
        write_words(&mut guest, out, &[0])?;
        return Ok(Answer::new(INVALIDCALL));
    };
    give(objects, &mut guest, back, out)
}

/// IDirect3DSwapChain8::GetBackBuffer。
///
/// # 契約
/// - 拒む: IDirect3DSwapChain8 でないか、書けない出力先なら止まる
/// - 後: 参照を増やした裏の面を書いて D3D_OK。無い番号は何も書かず INVALIDCALL @test(tests::a_missing_back_buffer)
///
/// # Errors
/// 上の拒む場合。
pub fn get_chain_back_buffer<K: Handing>(state: Resourcing<'_, K>, (this, index, _kind, out): (ComObject, Index, ValueType, Va)) -> Result<Answer, Halt> {
    let Resourcing { objects, mut guest } = state;
    let backs = objects.get(&this.0).and_then(|object| object.kind.chain_backs()).ok_or_else(not_object)?;
    let Some(back) = backs.get(host_len(index.0)).copied() else {
        return Ok(Answer::new(INVALIDCALL));
    };
    give(objects, &mut guest, back, out)
}
