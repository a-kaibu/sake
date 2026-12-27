//! 頂点と番号のバッファの作り方。

use sake_raster::fixed3d::fvf_stride;
use sake_winapi::args::{ComObject, D3dFormat, D3dPool, DataLength, Flags};
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use super::{Made, Requested, Verdict};
use crate::d3d8::held::Queried;
use crate::d3d8::image::{POOL_MANAGED, POOL_SYSTEMMEM};
use crate::d3d8::texture::USAGE_DYNAMIC;

/// D3DFMT_INDEX16。
const INDEX16: u32 = 101;
/// D3DFMT_INDEX32。
const INDEX32: u32 = 102;
/// バッファの受ける使い道 (D3DUSAGE_WRITEONLY から D3DUSAGE_DYNAMIC まで)。
const USAGES: u32 = 0x3F8;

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
    /// 番号のバッファか。
    pub indices: bool,
}

/// 使い道と置き場所の組のバッファを作れるか。
///
/// # 契約
/// - 後: 知られた使い道で、置き場所が SYSTEMMEM までで、動的なら MANAGED でなければ真 @kani(d3d8_buffer_usages)
#[must_use]
pub const fn placeable(Asked { usage, pool, .. }: Asked) -> bool {
    usage & !USAGES == 0 && pool <= POOL_SYSTEMMEM && !(pool == POOL_MANAGED && usage & USAGE_DYNAMIC != 0)
}

/// `least` (無い形式なら `None`) が入る長さで、作れる使い道と置き場所なら作る。
///
/// # 契約
/// - 後: 作るか NULL を書いて拒む @test(super::tests::only_a_makeable_thing_is_asked_for)
fn verdict(asked: Asked, least: Option<u32>) -> Verdict {
    if least.is_none_or(|least| asked.length < least.max(1)) || !placeable(asked) {
        return Verdict::Refuse;
    }
    Verdict::Make(Made::Buffer(asked))
}

/// IDirect3DDevice8::CreateVertexBuffer。
pub struct Vertices;

impl Requested for Vertices {
    type Args = (ComObject, DataLength, Flags, Flags, D3dPool, Va);

    fn judge<K>(_: &Queried<'_, K>, (this, length, usage, fvf, pool, out): Self::Args) -> Result<(ComObject, Va, Verdict), Halt> {
        let asked = Asked { usage: usage.0, pool: pool.0, length: length.0, form: fvf.0, indices: false };
        Ok((this, out, verdict(asked, Some(fvf_stride(fvf.0)))))
    }
}

/// IDirect3DDevice8::CreateIndexBuffer。
pub struct Indices;

impl Requested for Indices {
    type Args = (ComObject, DataLength, Flags, D3dFormat, D3dPool, Va);

    fn judge<K>(_: &Queried<'_, K>, (this, length, usage, format, pool, out): Self::Args) -> Result<(ComObject, Va, Verdict), Halt> {
        let least = match format.0 {
            INDEX16 => Some(2),
            INDEX32 => Some(4),
            _ => None,
        };
        let asked = Asked { usage: usage.0, pool: pool.0, length: length.0, form: format.0, indices: true };
        Ok((this, out, verdict(asked, least)))
    }
}
