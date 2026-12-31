//! EnumSurfaces の条件と、面が条件に合うかの判定。

use crate::codes::{DDERR_INVALIDCAPS, E_INVALIDARG};
use crate::creation::{
    DDSD_BACKBUFFERCOUNT, DDSD_CAPS, DDSD_CKSRCBLT, DDSD_HEIGHT, DDSD_LPSURFACE, DDSD_MIPMAPCOUNT, DDSD_PIXELFORMAT, DDSD_WIDTH, KNOWN_CAPS3, half_sized,
};
use crate::wire::SurfaceDesc;

const DDSD_CKDESTOVERLAY: u32 = 0x2000;
const DDSD_CKDESTBLT: u32 = 0x4000;
const DDSD_CKSRCOVERLAY: u32 = 0x8000;
const DDSD_KEYS: u32 = DDSD_CKDESTOVERLAY | DDSD_CKDESTBLT | DDSD_CKSRCOVERLAY | DDSD_CKSRCBLT;
/// dwCaps2 の、列挙でも断られるビット (dwCaps2 のほかの使えないビットは、列挙では合う面が無いだけになる)。
const DDSCAPS2_RESERVED: u32 = 0x1;
/// 実行バッファと、頂点バッファ・命令バッファの性質。
const BUFFERS: u32 = 0x380_0000;

/// EnumSurfaces の旗の求める列挙。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Search {
    /// 作った面の全て (DDENUMSURFACES_ALL | DOESEXIST)。
    All,
    /// 記述に合う、作った面 (MATCH | DOESEXIST)。
    Match,
    /// 記述に合わない、作った面 (NOMATCH | DOESEXIST)。
    Other,
    /// 記述のように作れる面 (MATCH | CANBECREATED)。
    Creatable,
}

impl Search {
    /// 旗 `flags` の求める列挙。四つの組のほかの旗なら `None`。
    #[must_use]
    pub const fn of_flags(flags: u32) -> Option<Self> {
        match flags {
            0x11 => Some(Self::All),
            0x12 => Some(Self::Match),
            0x14 => Some(Self::Other),
            0x0a => Some(Self::Creatable),
            _ => None,
        }
    }

    /// 記述 `desc` を読めるか。DDSD_LPSURFACE は E_INVALIDARG、次に dwCaps4 と、使えない dwCaps3 と dwCaps2 の 0x1 は DDERR_INVALIDCAPS (DDSD_CAPS が無くても)、
    /// 次に幅と高さの片方だけとバッファの性質は E_INVALIDARG、作れる面の列挙ではキーも E_INVALIDARG。
    ///
    /// # Errors
    ///
    /// 呼んだプログラムに返す値。
    pub const fn accepts(self, desc: &SurfaceDesc) -> Result<(), u32> {
        if desc.flags & DDSD_LPSURFACE != 0 {
            return Err(E_INVALIDARG);
        }
        if desc.caps.caps4 != 0 || desc.caps.caps3 & !KNOWN_CAPS3 != 0 || desc.caps.caps2 & DDSCAPS2_RESERVED != 0 {
            return Err(DDERR_INVALIDCAPS);
        }
        let one_side = half_sized(desc.flags);
        if one_side || desc.caps.caps & BUFFERS != 0 || matches!(self, Self::Creatable) && desc.flags & DDSD_KEYS != 0 { Err(E_INVALIDARG) } else { Ok(()) }
    }
}

/// 記述 `asked` に、作った面の記述 `made` が合うか。`asked` の旗のある性質 (三つの語)・高さ・幅・形式 (大きさの欄も)・裏の面の数・段の数・
/// 転送元のキーが全て同じなら真。転送先のキーは 0 だけに合い、オーバレイのキーには合わない。ほかの旗は見ない。
pub(super) fn answers(asked: &SurfaceDesc, made: &SurfaceDesc) -> bool {
    let free = |flag: u32| asked.flags & flag == 0;
    (free(DDSD_CAPS) || asked.caps == made.caps)
        && (free(DDSD_HEIGHT) || asked.height == made.height)
        && (free(DDSD_WIDTH) || asked.width == made.width)
        && (free(DDSD_PIXELFORMAT) || asked.format == made.format)
        && (free(DDSD_BACKBUFFERCOUNT) || asked.back_buffers == made.back_buffers)
        && (free(DDSD_MIPMAPCOUNT) || asked.mipmaps == made.mipmaps)
        && (free(DDSD_CKSRCBLT) || asked.src_blt == made.src_blt)
        && (free(DDSD_CKDESTBLT) || asked.dest_blt == made.dest_blt)
        && free(DDSD_CKDESTOVERLAY | DDSD_CKSRCOVERLAY)
}
