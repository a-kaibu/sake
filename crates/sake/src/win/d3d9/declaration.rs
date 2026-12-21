//! 頂点の宣言 (IDirect3DVertexDeclaration9) と状態のブロック (IDirect3DStateBlock9) を作ること。

use super::image::{get_words, put_words};
use super::object::{Kind, new_child};
use super::{D3D_OK, D3d9};
use crate::end::End;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;

/// 一つの頂点の宣言の要素の数の最大 (終わりを含まない、MAXD3DDECLLENGTH)。
const MOST_ELEMENTS: u32 = 64;
/// D3DDECL_END の二語。
const END: [u32; 2] = [0xFF, 0x11];
/// D3DSBT_ALL。
const BLOCK_ALL: u32 = 1;

/// D3DVERTEXELEMENT9 の二語が、位置・法線・テクスチャの座標などの、流れ 0 の普通の要素か。
///
/// # 契約
/// - 後: 流れが 0、位置が 4 の倍数、型が D3DDECLTYPE_FLOAT1 から FLOAT4 か D3DCOLOR、方法が DEFAULT、使い道が D3DDECLUSAGE の範囲なら真 @kani(d3d9_plain_elements)
///
/// 篩型で絞らない: 語はどの値でも (全ての語で定まる)
#[flux_rs::spec(fn([u32; 2]) -> bool)]
pub(super) fn plain_element([place, form]: [u32; 2]) -> bool {
    let [stream_low, stream_high, offset_low, _] = place.to_le_bytes();
    let [kind, method, usage, _] = form.to_le_bytes();
    (stream_low, stream_high) == (0, 0) && offset_low.is_multiple_of(4) && kind <= 4 && method == 0 && usage <= 13
}

/// IDirect3DDevice9::CreateVertexDeclaration。
///
/// # 契約
/// - 拒む: 装置でない、測っていない要素、終わりの無い宣言、書けない出力先、尽きた資源なら `End`
/// - 後: 参照 1 の新しい頂点の宣言 (同じ要素でも別のオブジェクト) @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_vertex_declaration(ctx: &mut Ctx<'_, '_, D3d9>, (this, elements, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateVertexDeclaration";
    ctx.dll().device(API, this)?;
    let mut ended = false;
    for index in 0..=MOST_ELEMENTS {
        let at = index.checked_mul(8).and_then(|skip| elements.checked_add(skip)).ok_or(unsupported(API, D3d9Case::UnreadableArgs))?;
        let element: [u32; 2] = get_words(ctx, API, at)?;
        if element == END {
            ended = true;
            break;
        }
        if !plain_element(element) {
            return Err(unsupported(API, D3d9Case::DeclarationElement));
        }
    }
    if !ended {
        return Err(unsupported(API, D3d9Case::DeclarationElement));
    }
    let made = new_child(ctx, API, this, &super::vtables::IDIRECT3DVERTEXDECLARATION9, Kind::Declaration { device: this })?;
    put_words(ctx, API, out, &[made])?;
    Ok(Reply::Return(D3D_OK))
}

/// IDirect3DDevice9::CreateStateBlock。
///
/// # 契約
/// - 拒む: 装置でない、D3DSBT_ALL でない種類、書けない出力先、尽きた資源なら `End`
/// - 後: 参照 1 の新しい状態のブロック @test(sake::guests d3d9init::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — オブジェクトを作った後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn create_state_block(ctx: &mut Ctx<'_, '_, D3d9>, (this, kind, out): (u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DDevice9::CreateStateBlock";
    ctx.dll().device(API, this)?;
    if kind != BLOCK_ALL {
        return Err(unsupported(API, D3d9Case::BlockType));
    }
    let made = new_child(ctx, API, this, &super::vtables::IDIRECT3DSTATEBLOCK9, Kind::StateBlock { device: this })?;
    put_words(ctx, API, out, &[made])?;
    Ok(Reply::Return(D3D_OK))
}
