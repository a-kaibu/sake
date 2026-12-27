//! 面・パレット・クリッパーが持つ状態。

use super::*;

/// 一度の CreateSurface で共に作った面の中の位置。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) enum Chain {
    /// 一つだけの面。
    None,
    /// 連鎖の先頭 (front buffer)。`next` は最初の裏の面。
    Front {
        /// 連鎖の次の面。
        next: u32,
        /// 裏の面の数 (GetSurfaceDesc の dwBackBufferCount)。
        backs: u32,
    },
    /// 連鎖の裏の面 (back buffer)。`next` は次の面 (最後は先頭)。
    Back {
        /// 連鎖の次の面。
        next: u32,
    },
    /// ミップマップやキューブマップの根の面。
    Whole {
        /// 付いている面。キューブマップなら面の旗の上から順に並び、最後が次の段。
        parts: Vec<u32>,
    },
    /// ミップマップの下の段か、キューブマップの根でない面。根の面と共に消える。
    Part {
        /// 付いている次の段 (最後の段なら空)。
        parts: Vec<u32>,
    },
}

impl Chain {
    /// ほかの面と共に消える面か。
    ///
    /// # 契約
    /// - 後: 連鎖の裏の面と、ミップマップやキューブマップの根でない面なら真 @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows)
    pub(crate) const fn is_part(&self) -> bool {
        match self {
            Chain::Back { .. } | Chain::Part { .. } => true,
            Chain::None | Chain::Front { .. } | Chain::Whole { .. } => false,
        }
    }
}

/// Lock している矩形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Held {
    /// 面の座標の矩形。
    pub(crate) area: Rect,
    /// 読むだけ (DDLOCK_READONLY) の Lock か。
    pub(crate) readonly: bool,
}

/// 面の状態。
#[derive(Debug, Save)]
pub(crate) struct Surface {
    /// 作った DirectDraw。
    pub(crate) owner: Owner,
    /// 一意さの数 (GetUniquenessValue) — 1 から始め、中身を変える操作のたびに [`Surface::rewritten`] で増やす。
    pub(crate) uniqueness: u32,
    /// 貼り付けたユーザーのデータ (SetPrivateData) — GUID のバイト列を鍵に。
    pub(crate) private_data: sake_ordered::BTreeMap<[u8; 16], Vec<u8>>,
    /// 性質 (DDSCAPS2)。作るときに決まり、変わらない。
    pub(crate) caps: Caps2,
    /// GetPixelFormat と記述が返す形式。
    pub(crate) described: PixelFormat,
    /// ミップマップの段の数 (DDSCAPS_MIPMAP の面だけ)。
    pub(crate) mipmaps: Option<u32>,
    /// テクスチャの段 (DDSD_TEXTURESTAGE を指定して作った面だけ)。
    pub(crate) stage: Option<u32>,
    /// 記述にそのまま残る旗。
    pub(crate) kept: u32,
    /// 画素のメモリ。排他でない主面は持たない。
    pub(crate) backing: Option<Backing>,
    /// 画素の並び。
    pub(crate) plane: Plane,
    /// Lock している矩形 (NULL で Lock した全体も面いっぱいの矩形に直して入れる)。
    pub(crate) locks: Vec<Held>,
    /// 転送元の色のキー (DDCKEY_SRCBLT)。渡されたままの値で、画素のビットに絞るのは転送のとき ([`sake_raster::surface::tint::Key`])。
    pub(crate) key: Option<u32>,
    /// 付けた色表。
    pub(crate) palette: Option<u32>,
    /// 付けたクリッパ。
    pub(crate) clipper: Option<u32>,
    /// Flip の連鎖の中の位置。
    pub(crate) chain: Chain,
    /// GetDC が返した DC (開いていれば)。
    pub(crate) dc: Option<sake_gdi32::Lent>,
    /// 参照を一つ持つ IDirect3D7。DirectDrawCreateEx の DirectDraw から作ったテクスチャの面だけが持つ (guest/ddowner.golden)。
    pub(crate) d3d7: Option<u32>,
    /// AddAttachedSurface で付いた面。
    pub(crate) links: Links,
    /// 画素の確保を持つか。DuplicateSurface の写しは元の面に借りるので外さない。
    pub(crate) owns_backing: bool,
    /// インターフェイス。
    pub(crate) faces: Faces<SurfaceVersion>,
    /// 版ごとの Direct3D のテクスチャのインターフェイス。
    pub(crate) textures: Known<TextureVersion>,
    /// IDirectDrawGammaControl と、それで決めた表。
    pub(crate) gamma: gamma::Gamma,
    /// 面の QueryInterface で作った Direct3D 2 の装置。面が消えると消える。
    pub(crate) device: Option<u32>,
}

impl Surface {
    /// 同じ画素の番地を見る写し (DuplicateSurface)。`face` の DirectDraw の `version` の面で、DirectDraw と IDirect3D7 の参照も、画素の確保も持たない
    /// (実機: 画素を最後まで持つ面が元の分を持つ。guest/ddrefs.golden の copied・one)。
    ///
    /// # 契約
    /// - 後: 性質・形式・並び・一意さの数の同じ、キー・データ・Lock・連鎖・DC・付いた物・ほかのインターフェイスの無い面 @test(sake::guests ddkept::the_default_host_matches_windows) @test(sake::guests ddcopies::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
    pub(crate) fn duplicate(&self, face: u32, version: SurfaceVersion) -> Surface {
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
            gamma: gamma::Gamma::NONE,
            device: None,
        }
    }

    /// 計画 `plan` の根の面。まだ連鎖にも組にも入っていない。
    ///
    /// # 契約
    /// - 後: 計画の性質・形式・キーと、並びと画素を持ち、Lock・色表・クリッパ・DC・深度の面の無い面 @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
    pub(crate) const fn new(owner: Owner, plan: &Plan, plane: Plane, backing: Option<Backing>, version: SurfaceVersion) -> Surface {
        let Plan { body: _, group: _, caps, described, mipmaps, key, stage, kept } = *plan;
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
            gamma: gamma::Gamma::NONE,
            device: None,
        }
    }

    /// 付いている深度の面。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 最後に付けた、違う種類の深度の面のインターフェイス @test(sake::guests dddepth::the_default_host_matches_windows)
    pub(crate) fn zbuf(&self) -> Option<u32> {
        self.links.latest(Role::Depth).map(|link| link.to)
    }

    /// 面の中身を変えうる操作 (書ける Lock の Unlock、Blt・BltFast、ReleaseDC、SetPalette、ChangeUniquenessValue) の印を残す。
    ///
    /// # 契約
    /// - 後: 一意さの数がひとつ増える @test(sake::guests ddunique::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self))]
    pub(crate) const fn rewritten(&mut self) {
        self.uniqueness = self.uniqueness.wrapping_add(1);
    }

    /// 性質の最初の語に `bits` のどれかがあるか。
    pub(crate) const fn is(&self, bits: u32) -> bool {
        self.caps.caps & bits != 0
    }

    /// 画素の形式。
    pub(crate) const fn format(&self) -> Format {
        self.plane.format()
    }
}

/// 色表の項目。
#[derive(Clone, Debug, Save)]
pub(crate) enum Entries {
    /// PALETTEENTRY (赤・緑・青・フラグ)。
    Colors(Vec<[u8; 4]>),
    /// DDPCAPS_8BITENTRIES の色表の、項目ごとの 1 バイト (実機: 作成・SetEntries・GetEntries が項目の数だけのバイトを渡す — kikizake ddpal の entries8)。
    Indices(Vec<u8>),
}

/// 色表の状態。
#[derive(Debug, Save)]
pub(crate) struct Palette {
    /// 作った DirectDraw。
    pub(crate) owner: Owner,
    /// 作ったときの DDPCAPS_* (GetCaps はこれを返す)。
    pub(crate) caps: u32,
    /// 深さに応じた数 (1 ビットなら 2、2 ビットなら 4、4 ビットなら 16、8 ビットなら 256) の項目。
    pub(crate) entries: Entries,
}

impl Palette {
    /// 面に付けられるか。
    ///
    /// # 契約
    /// - 前: `caps` は作った色表の DDPCAPS_*
    /// - 後: 8 ビットの色表の番号の面と、256 色の色表の組だけ真 @kani(ddraw_palettes_fit_indexed_surfaces)
    pub(crate) const fn fits(caps: u32, format: Format) -> bool {
        matches!(format, Format::Indexed8) && palette::colors(caps) == 256
    }
}

/// SetClipList の RGNDATA。
#[derive(Clone, Debug, Save)]
pub(crate) struct ClipList {
    /// rcBound。渡されたまま持つ (実機: GetClipList が同じ値を返す — kikizake ddclip の list)。
    pub(crate) bound: Rect,
    /// 矩形。渡された並びのまま持つ。
    pub(crate) rects: Vec<Rect>,
}

/// クリッパの状態。
#[derive(Debug, Save)]
pub(crate) struct Clipper {
    /// 作った DirectDraw。DirectDrawCreateClipper で作ったものはどの本体の子でもない (`None`)。
    pub(crate) owner: Option<Owner>,
    /// SetHWnd のウィンドウ。
    pub(crate) hwnd: Option<Hwnd>,
    /// SetClipList のリスト (決めていなければ `None`)。
    pub(crate) list: Option<ClipList>,
    /// CoCreateInstance で作って、Initialize をまだ呼んでいないか。
    pub(crate) pending: bool,
}
