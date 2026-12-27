//! 頂点と番号のバッファを作ること。
//!
//! 実機 (guest/d3d8init.golden・d3d8lock.golden): 0 か一つに足りない長さと、作れない使い道と置き場所は NULL を書いて INVALIDCALL。

use core::marker::PhantomData;

use sake_raster::fixed3d::fvf_stride;
use sake_winapi::args::{ComObject, D3dFormat, D3dPool, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::fixed::{Deviced, device};
use super::image::{POOL_MANAGED, POOL_SYSTEMMEM};
use super::resource::Resourcing;
use super::texture::USAGE_DYNAMIC;
use super::words::write_words;
use crate::common::{D3D_OK, INVALIDCALL};

#[cfg(test)]
mod tests;

/// D3DFMT_INDEX16。
const INDEX16: u32 = 101;
/// D3DFMT_INDEX32。
const INDEX32: u32 = 102;
/// バッファの受ける使い道 (D3DUSAGE_WRITEONLY から D3DUSAGE_DYNAMIC まで)。
const USAGES: u32 = 0x3F8;

/// 使い道と置き場所の組のバッファを作れるか。
///
/// # 契約
/// - 後: 知られた使い道で、置き場所が SYSTEMMEM までで、動的なら MANAGED でなければ真 @kani(d3d8_buffer_usages)
#[must_use]
pub const fn placeable(Asked { usage, pool, .. }: Asked) -> bool {
    usage & !USAGES == 0 && pool <= POOL_SYSTEMMEM && !(pool == POOL_MANAGED && usage & USAGE_DYNAMIC != 0)
}

/// 頼むバッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Asked {
    /// 使い道 (D3DUSAGE_*)。
    pub usage: u32,
    /// 置き場所 (D3DPOOL)。
    pub pool: u32,
    /// バイト数。
    pub length: u32,
    /// 頂点の形か番号の形式。
    pub form: u32,
}

/// `owner` の装置のバッファを、中身の 0 の領域と一緒に作り、番地を返す頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NewBuffer {
    /// 装置。
    pub owner: u32,
    /// 形。
    pub asked: Asked,
    /// 番号のバッファか。
    pub indices: bool,
}

impl Ask for NewBuffer {
    type Reply = u32;
}

/// 装置の頼むバッファの作り始め。`least` は受ける最も小さいバイト数 (無い形式なら `None`)。
///
/// # 契約
/// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
/// - 後: 作れる形なら作る頼み、他は NULL を書いて INVALIDCALL @test(tests::only_a_long_enough_buffer_is_asked_for)
fn start<K: Deviced>(state: Resourcing<'_, K>, request: NewBuffer, least: Option<u32>, out: Va) -> Result<Step<NewBuffer, Va>, Halt> {
    let Resourcing { objects, mut guest } = state;
    device(objects, ComObject(request.owner))?;
    let length = request.asked.length;
    if least.is_none_or(|least| length < least.max(1)) || !placeable(request.asked) {
        write_words(&mut guest, out, &[0])?;
        return Ok(Step::Done(Answer::new(INVALIDCALL)));
    }
    Ok(Step::Ask(request, out))
}

/// 作ったバッファの番地を書く。
///
/// # 契約
/// - 拒む: 書けなければ止まる
/// - 後: 番地を書いて D3D_OK @test(tests::only_a_long_enough_buffer_is_asked_for)
fn finish<K>(state: Resourcing<'_, K>, out: Va, made: u32) -> Result<Step<NewBuffer, Va>, Halt> {
    let Resourcing { mut guest, .. } = state;
    write_words(&mut guest, out, &[made])?;
    Ok(Step::Done(Answer::new(D3D_OK)))
}

/// バッファの作り方の引数の組。
pub trait Requested {
    /// 引数の組。
    type Args: PortableArgs;

    /// 作る頼み、受ける最も小さいバイト数、出力先。
    fn split(args: Self::Args) -> (NewBuffer, Option<u32>, Va);
}

/// IDirect3DDevice8::CreateVertexBuffer の引数。
pub struct Vertices;

impl Requested for Vertices {
    type Args = (ComObject, DataLength, Flags, Flags, D3dPool, Va);

    fn split((this, length, usage, fvf, pool, out): Self::Args) -> (NewBuffer, Option<u32>, Va) {
        let asked = Asked { usage: usage.0, pool: pool.0, length: length.0, form: fvf.0 };
        (NewBuffer { owner: this.0, asked, indices: false }, Some(fvf_stride(fvf.0)), out)
    }
}

/// IDirect3DDevice8::CreateIndexBuffer の引数。
pub struct Indices;

impl Requested for Indices {
    type Args = (ComObject, DataLength, Flags, D3dFormat, D3dPool, Va);

    fn split((this, length, usage, format, pool, out): Self::Args) -> (NewBuffer, Option<u32>, Va) {
        let least = match format.0 {
            INDEX16 => Some(2),
            INDEX32 => Some(4),
            _ => None,
        };
        let asked = Asked { usage: usage.0, pool: pool.0, length: length.0, form: format.0 };
        (NewBuffer { owner: this.0, asked, indices: true }, least, out)
    }
}

/// IDirect3DDevice8::CreateVertexBuffer・CreateIndexBuffer。
pub struct CreateBuffer<K, R>(PhantomData<(K, R)>);

impl<K: Deviced + 'static, R: Requested + 'static> Operation for CreateBuffer<K, R> {
    type Args = R::Args;
    type State<'a> = Resourcing<'a, K>;
    type Ask = NewBuffer;
    type Next = Va;

    /// IDirect3DDevice8::CreateVertexBuffer・CreateIndexBuffer。
    ///
    /// # 契約
    /// - 拒む: IDirect3DDevice8 でないか、書けない出力先なら止まる
    /// - 後: 作れる形なら作る頼み。頂点の形の一つか番号の形式の一つが入る長さでないか、作れない使い道と置き場所は NULL を書いて INVALIDCALL @test(tests::only_a_long_enough_buffer_is_asked_for) @test(tests::an_unknown_index_format_is_invalid)
    fn start(state: Resourcing<'_, K>, args: R::Args) -> Result<Step<NewBuffer, Va>, Halt> {
        let (request, least, out) = R::split(args);
        start(state, request, least, out)
    }

    fn resume(state: Resourcing<'_, K>, out: Va, made: u32) -> Result<Step<NewBuffer, Va>, Halt> {
        finish(state, out, made)
    }
}
