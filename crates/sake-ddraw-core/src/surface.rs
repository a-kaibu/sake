//! 面が持つ状態と、その記述。

use sake_gdi32_core::dc::Lent;
use sake_num::{Absent, OrAbsent as _};
use sake_raster::surface::plane::{Cell, Format, Plane};
use sake_save::Save;

use crate::attach::{Links, Role};
use crate::creation::{DDSCAPS_EXECUTEBUFFER, DDSCAPS_TEXTURE, DDSCAPS_VIDEOMEMORY, DDSCAPS_ZBUFFER, DDSD_BACKBUFFERCOUNT, DDSD_CAPS, DDSD_CKSRCBLT, DDSD_HEIGHT, DDSD_LINEARSIZE, DDSD_MIPMAPCOUNT, DDSD_PITCH, DDSD_PIXELFORMAT, DDSD_TEXTURESTAGE, DDSD_WIDTH, DDSD_ZBUFFERBITDEPTH};
use crate::faces::{DescForm, Faces, Known, SurfaceVersion, TextureVersion};
use crate::gamma::Gamma;
use crate::planes::{Backing, Chain, Held, Owner};
use crate::wire::{Caps2, ColorKey, PixelFormat, SurfaceDesc};

/// 面を作るときに決まる性質。
#[derive(Debug, Clone, Copy)]
pub struct Traits {
    /// 性質 (DDSCAPS2)。
    pub caps: Caps2,
    /// 画素の形式。
    pub described: PixelFormat,
    /// ミップマップの段の数。
    pub mipmaps: Option<u32>,
    /// 転送元の色のキー。
    pub key: Option<u32>,
    /// テクスチャの段。
    pub stage: Option<u32>,
    /// 記述にそのまま残る旗。
    pub kept: u32,
}

/// 面の状態。
#[derive(Debug, Save)]
pub struct Surface {
    /// 作った DirectDraw。
    pub owner: Owner,
    /// 一意さの数 (GetUniquenessValue) — 1 から始め、中身を変える操作のたびに [`Surface::rewritten`] で増やす。
    pub uniqueness: u32,
    /// 貼り付けたユーザーのデータ (SetPrivateData) — GUID のバイト列を鍵に。
    pub private_data: sake_ordered::BTreeMap<[u8; 16], Vec<u8>>,
    /// 性質 (DDSCAPS2)。作るときに決まり、変わらない。
    pub caps: Caps2,
    /// GetPixelFormat と記述が返す形式。
    pub described: PixelFormat,
    /// ミップマップの段の数 (DDSCAPS_MIPMAP の面だけ)。
    pub mipmaps: Option<u32>,
    /// テクスチャの段 (DDSD_TEXTURESTAGE を指定して作った面だけ)。
    pub stage: Option<u32>,
    /// 記述にそのまま残る旗。
    pub kept: u32,
    /// 画素のメモリ。排他でない主面は持たない。
    pub backing: Option<Backing>,
    /// 画素の並び。
    pub plane: Plane,
    /// Lock している矩形 (NULL で Lock した全体も面いっぱいの矩形に直して入れる)。
    pub locks: Vec<Held>,
    /// 転送元の色のキー (DDCKEY_SRCBLT)。渡されたままの値で、画素のビットに絞るのは転送のとき ([`sake_raster::surface::tint::Key`])。
    pub key: Option<u32>,
    /// 付けた色表。
    pub palette: Option<u32>,
    /// 付けたクリッパ。
    pub clipper: Option<u32>,
    /// Flip の連鎖の中の位置。
    pub chain: Chain,
    /// GetDC が返した DC (開いていれば)。
    pub dc: Option<Lent>,
    /// 参照を一つ持つ IDirect3D7。DirectDrawCreateEx の DirectDraw から作ったテクスチャの面だけが持つ (guest/ddowner.golden)。
    pub d3d7: Option<u32>,
    /// AddAttachedSurface で付いた面。
    pub links: Links,
    /// 画素の確保を持つか。DuplicateSurface の写しは元の面に借りるので外さない。
    pub owns_backing: bool,
    /// インターフェイス。
    pub faces: Faces<SurfaceVersion>,
    /// 版ごとの Direct3D のテクスチャのインターフェイス。
    pub textures: Known<TextureVersion>,
    /// IDirectDrawGammaControl と、それで決めた表。
    pub gamma: Gamma,
    /// 面の QueryInterface で作った Direct3D 2 の装置。面が消えると消える。
    pub device: Option<u32>,
}

impl Surface {
    /// 同じ画素の番地を見る写し (DuplicateSurface)。`face` の DirectDraw の `version` の面で、DirectDraw と IDirect3D7 の参照も、画素の確保も持たない
    /// (実機: 画素を最後まで持つ面が元の分を持つ。guest/ddrefs.golden の copied・one)。
    ///
    /// # 契約
    /// - 後: 性質・形式・並び・一意さの数の同じ、キー・データ・Lock・連鎖・DC・付いた物・ほかのインターフェイスの無い面 @test(sake::guests ddkept::the_default_host_matches_windows) @test(sake::guests ddcopies::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows) @test(ddraw_copies_of_surfaces_borrow)
    #[must_use]
    pub fn duplicate(&self, face: u32, version: SurfaceVersion) -> Surface {
        Surface {
            owner: Owner::borrowed(face),
            caps: self.caps,
            described: self.described,
            // 実機: 段の数の欄は、あるまま 0 になる。
            mipmaps: self.mipmaps.map(|_| 0),
            key: None,
            stage: self.stage,
            kept: self.kept,
            plane: self.plane,
            backing: self.backing,
            faces: Faces::new(version),
            uniqueness: self.uniqueness,
            private_data: sake_ordered::BTreeMap::new(),
            locks: Vec::new(),
            palette: None,
            clipper: None,
            chain: Chain::None,
            dc: None,
            d3d7: None,
            links: Links::new(),
            owns_backing: false,
            textures: Known::new(),
            gamma: Gamma::NONE,
            device: None,
        }
    }

    /// 性質 `traits` の根の面。まだ連鎖にも組にも入っていない。
    ///
    /// # 契約
    /// - 後: 渡した性質・形式・キーと、並びと画素を持ち、Lock・色表・クリッパ・DC・深度の面の無い面 @test(ddraw_new_surfaces_hold_nothing) @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
    #[must_use]
    pub const fn new(owner: Owner, traits: Traits, plane: Plane, backing: Option<Backing>, version: SurfaceVersion) -> Surface {
        let Traits { caps, described, mipmaps, key, stage, kept } = traits;
        Surface {
            owner, caps, described, mipmaps, key, stage, kept, plane, backing,
            faces: Faces::new(version),
            uniqueness: 1,
            private_data: sake_ordered::BTreeMap::new(),
            locks: Vec::new(),
            palette: None,
            clipper: None,
            chain: Chain::None,
            dc: None,
            d3d7: None,
            links: Links::new(),
            owns_backing: true,
            textures: Known::new(),
            gamma: Gamma::NONE,
            device: None,
        }
    }

    /// 付いている深度の面。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 最後に付けた、違う種類の深度の面のインターフェイス @test(sake::guests dddepth::the_default_host_matches_windows)
    #[must_use]
    pub fn zbuf(&self) -> Option<u32> {
        self.links.latest(Role::Depth).map(|link| link.to)
    }

    /// 面の中身を変えうる操作 (書ける Lock の Unlock、Blt・BltFast、ReleaseDC、SetPalette、ChangeUniquenessValue) の印を残す。
    ///
    /// # 契約
    /// - 後: 一意さの数がひとつ増える @test(sake::guests ddunique::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    pub const fn rewritten(&mut self) {
        self.uniqueness = self.uniqueness.wrapping_add(1);
    }

    /// 性質の最初の語に `bits` のどれかがあるか。
    #[must_use]
    pub const fn is(&self, bits: u32) -> bool {
        self.caps.caps & bits != 0
    }

    /// 画素の形式。
    #[must_use]
    pub const fn format(&self) -> Format {
        self.plane.format()
    }
}

/// 面の記述。
///
/// # 契約
/// - 後: 面の大きさ・行の幅・形式・性質と、画素の番地 `pointer` を持つ、`form` の記述。旗は、値のある欄だけに立つ。DXT の面の行の幅の欄は全体のバイト数で (ビデオメモリのテクスチャだけは一行)、
///   DDSURFACEDESC の深度の面は形式の旗の代わりに深さを持つ。実行バッファは幅と行の幅だけを持つ。DDSURFACEDESC は DDSURFACEDESC2 の先頭と同じ並び @test(sake::guests ddfaces::the_default_host_matches_windows) @test(sake::guests ddmany::the_default_host_matches_windows) @test(ddraw_descriptions_flag_what_they_hold)
#[must_use]
pub fn describe(surface: &Surface, pointer: u32, form: DescForm) -> SurfaceDesc {
    let plane = surface.plane;
    let commands = surface.is(DDSCAPS_EXECUTEBUFFER);
    let blocks = matches!(plane.format(), Format::Raw(Cell::Block8 | Cell::Block16));
    let depth = (surface.is(DDSCAPS_ZBUFFER) && form == DescForm::First).then_some(surface.described.bits);
    // 実機: 連鎖の先頭は裏の面の数を報告する (裏の面は持たない)。
    let backs = match surface.chain {
        Chain::Front { backs, .. } => Some(backs),
        Chain::Back { .. } | Chain::None | Chain::Whole { .. } | Chain::Part { .. } => None,
    };
    let sized = if commands { DDSD_WIDTH } else { DDSD_HEIGHT | DDSD_WIDTH };
    let format = if commands || depth.is_some() { 0 } else { DDSD_PIXELFORMAT };
    let row = if blocks { DDSD_LINEARSIZE } else { DDSD_PITCH };
    let mut flags = DDSD_CAPS | sized | format | row | surface.kept;
    for (given, flag) in [(backs, DDSD_BACKBUFFERCOUNT), (surface.mipmaps, DDSD_MIPMAPCOUNT), (depth, DDSD_ZBUFFERBITDEPTH), (surface.key, DDSD_CKSRCBLT), (surface.stage, DDSD_TEXTURESTAGE)] {
        if given.is_some() {
            flags |= flag;
        }
    }
    let packed = blocks && !(surface.is(DDSCAPS_TEXTURE) && surface.is(DDSCAPS_VIDEOMEMORY));
    let key = surface.key.absent(Absent::Unset, 0);
    SurfaceDesc {
        size: form.size(),
        flags,
        height: if commands { 0 } else { plane.height() },
        width: plane.width(),
        pitch: if packed { plane.bytes() } else { plane.pitch() },
        back_buffers: backs.absent(Absent::Unset, 0),
        mipmaps: surface.mipmaps.or(depth).absent(Absent::Unset, 0),
        surface: pointer,
        src_blt: ColorKey { low: key, high: key },
        format: surface.described,
        caps: surface.caps,
        texture_stage: surface.stage.absent(Absent::Unset, 0),
        ..SurfaceDesc::default()
    }
}

pub mod calls;
pub mod overlay;
#[cfg(test)]
mod tests;
