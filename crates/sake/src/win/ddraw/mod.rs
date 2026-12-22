//! DirectDraw 7: ddraw.dll の `DirectDrawCreateEx` と、IDirectDraw7・IDirectDraw・
//! IDirectDrawSurface7・IDirectDrawPalette・IDirectDrawClipper の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`super::ole32::com`]) で、その番地から状態を引く。面の画素は
//! ゲストのメモリに置き、Lock はその番地を返す。主面への転送は、クリッパのウィンドウの面へ書いて
//! ホストへ見せる。返す値は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

pub mod cases;
pub mod api;
mod ask;
pub(crate) mod faces;
mod memory;
mod needs;
pub mod d3d;
pub mod blit;
mod desc;
pub(crate) mod query;
#[cfg(kani)]
mod proofs;
mod raster;
mod refs;
mod tables;
mod surface;
mod tex;
mod transfer;
pub mod vtables;

use std::collections::BTreeMap;

use self::blit::{Format, Plane, Rect};
use self::faces::{DrawVersion, Faces, Maker, SurfaceVersion};

use super::user32::Hwnd;

/// 一つのオブジェクト。
#[derive(Debug)]
pub(crate) struct Object {
    /// 参照の数。
    pub(crate) refs: u32,
    /// 種類と状態。
    pub(crate) kind: Kind,
    /// プロセスで作った順の番号 (同じ番地に後から作ったオブジェクトと見分ける。[`query::Listed`])。
    pub(crate) serial: u64,
}

/// オブジェクトの種類。
#[derive(Debug)]
pub(crate) enum Kind {
    /// DirectDraw の本体。番地は作った版のインターフェイスである。
    Device(Device),
    /// DirectDraw の、作った版でないインターフェイス。
    DrawFace {
        /// 本体。
        core: u32,
        /// 版。
        version: DrawVersion,
    },
    /// 面の本体。番地は作った版のインターフェイスである。
    Surface(Surface),
    /// 面の、作った版でないインターフェイス。
    SurfaceFace {
        /// 本体。
        core: u32,
        /// 版。
        version: SurfaceVersion,
    },
    /// IDirectDrawPalette。
    Palette(Palette),
    /// IDirectDrawClipper。
    Clipper(Clipper),
    /// IDirect3D7。参照は自ら数えず、`owner` の参照として数える (guest/ddhold.golden)。DirectDraw の本体がある間は消えない。
    D3d7 {
        /// 初めに問い合わせた DirectDraw のインターフェイス。
        owner: u32,
    },
    /// IDirect3DDevice7。Direct3D の描画の装置。
    Device7(Box<Device7>),
    /// IDirect3DVertexBuffer7。Direct3D の頂点バッファ。
    VertexBuffer7(VertexBuffer7),
}

/// 作った DirectDraw への参照。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Owner {
    /// 作った DirectDraw のインターフェイス。
    pub(crate) face: u32,
    /// `face` に持つ参照の数。
    pub(crate) refs: u32,
}

/// 状態ブロックの中身 — (種類, (ステート, 値) の列)。種類 0 は begin/end の録画。
#[derive(Debug)]
pub(crate) struct StateBlock(pub(crate) u32, pub(crate) Vec<(u32, u32)>);

/// 装置の描く仕組み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rasterizer {
    /// RGB Emulation (ソフトウェア)。
    Rgb,
    /// MMX Emulation (ソフトウェア)。
    Mmx,
    /// Direct3D HAL。
    Hal,
    /// Direct3D T&L HAL。
    Tnl,
}

impl Rasterizer {
    /// 装置が IDirect3D7 の持ち主の DirectDraw のインターフェイスに持つ参照の数。
    ///
    /// # 契約
    /// - 後: ソフトウェアの装置は 6、HAL の装置は 7 @test(sake::guests ddhold::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(Self) -> u32)]
    pub(crate) const fn holds(self) -> u32 {
        match self {
            Self::Rgb | Self::Mmx => 6,
            Self::Hal | Self::Tnl => 7,
        }
    }
}

/// IDirect3DDevice7 の状態。
#[derive(Debug)]
pub(crate) struct Device7 {
    /// 描く仕組み (装置を作った GUID)。
    pub(crate) rasterizer: Rasterizer,
    /// 作った DirectDraw。
    pub(crate) owner: Owner,
    /// この装置を作った IDirect3D7 のオブジェクト (GetDirect3D が返す)。
    pub(crate) d3d: u32,
    /// 描画先の面 (参照を一つ持つ)。
    pub(crate) surface: u32,
    /// 描画時に直接使う変換済み頂点バッファ。装置が参照を一つ持つ。
    pub(crate) vertex_buffer: Option<u32>,
    /// レンダーステート (0 から 255。無効なステートの値は読まない)。
    pub(crate) states: [u32; 256],
    /// BeginScene と EndScene の間か。
    pub(crate) in_scene: bool,
    /// ビューポート (x・y・幅・高さ・minz・maxz のビット)。既定は描画先いっぱいで z は 0 から 1。
    pub(crate) viewport: [u32; 6],
    /// 変換の行列 (種類 1 から 6 のそれぞれ 16 個のビット。既定は単位)。
    pub(crate) transforms: [[u32; 16]; 7],
    /// SetTexture で据えたテクスチャの面 (段, 面の本体)。装置が段ごとに参照を一つ持つ。
    pub(crate) textures: Vec<(u32, u32)>,
    /// SetTextureStageState で書いた値 (段, ステート, 値)。実機は検査しないので段 99 も
    /// ステート 99 も DD_OK (d3d7tss.golden)。読みは既定に倒す。
    pub(crate) texstates: Vec<(u32, u32, u32)>,
    /// SetMaterial で据えた材料 (17 個のビット — diffuse・ambient・specular・emissive の
    /// r,g,b,a と power)。既定は全部 0。
    pub(crate) material: [u32; 17],
    /// SetLight で据えた光 (番号, 26 個のビット, 灯いているか)。D3DLIGHT7 は type・
    /// diffuse・specular・ambient・position・direction・range から phi まで。
    pub(crate) lights: Vec<(u32, [u32; 26], bool)>,
    /// BeginStateBlock から EndStateBlock の間に録っている (ステート, 値) の列。
    /// 録画の間は SetRenderState が装置でなくここに書く (実機: d3d7sb.golden の sb-mid)。
    pub(crate) recording: Option<Vec<(u32, u32)>>,
    /// 状態ブロック (トークンは番号 + 1)。消されたものは `None` — apply すると
    /// 何もせず DD_OK、もう一度消すと 0x88760834 (d3d7sb.golden)。
    pub(crate) state_blocks: Vec<Option<StateBlock>>,
    /// クリップの状態 — (status, x/y の extents のビット)。実機の既定は status 0x01fff000、
    /// minx/miny が 2048.0・maxx/maxy が 0 (d3d7clip.golden の cs0)。z の extents は EXTENTS2 では書かない。
    pub(crate) clip_status: (u32, [u32; 4]),
    /// ユーザー定義のクリップ面 — index ごとの 4 つの float。
    pub(crate) clip_planes: Vec<(u32, [u32; 4])>,

}

/// IDirect3DVertexBuffer7 の状態。頂点の並びはゲストのメモリにあり、Lock はその番地を返す。
#[derive(Debug)]
pub(crate) struct VertexBuffer7 {
    /// 作った DirectDraw。
    pub(crate) owner: Owner,
    /// 頂点の形 (FVF)。実機は 0 でも作れる (d3d7vb.golden の cvb-fvf0)。
    pub(crate) fvf: u32,
    /// 頂点の数。
    pub(crate) numverts: u32,
    /// 頂点の並びのゲストのメモリの番地。
    pub(crate) memory: u32,
}

/// テクスチャのステージのステートの既定 (実機: d3d7tss.golden)。COLOROP (1) は段 0 が
/// MODULATE (4) で他は DISABLE (1)、ALPHAOP (4) は段 0 が SELECTARG1 (2) で他は DISABLE、
/// COLORARG1 (2) は TEXTURE (2)、COLORARG2 (3) は CURRENT (1)、ALPHAARG1 (5)・ALPHAARG2 (6) も
/// 同じ形、アドレッシング (12 から 14) は WRAP (1)、フィルタ (16 から 18) は POINT (1)。
///
/// # 契約
/// - 拒む: 失敗しない
/// - 後: 段とステートの既定の値
/// - 変える: なし
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
#[flux_rs::spec(fn(u32, u32) -> u32)]
pub(crate) const fn texstate_default(stage: u32, state: u32) -> u32 {
    match state {
        1 | 4 => {
            if stage == 0 {
                if state == 1 { 4 } else { 2 }
            } else {
                1
            }
        }
        2 | 5 => 2,
        3 | 6 | 12..=14 | 16..=18 => 1,
        _ => 0,
    }
}

/// DirectDraw の状態。
#[derive(Debug)]
pub(crate) struct Device {
    /// SetCooperativeLevel (DDSCL_NORMAL) で決めたウィンドウ。
    pub(crate) level: Option<Hwnd>,
    /// 排他の協調レベルか (DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)。
    pub(crate) exclusive: bool,
    /// 主面。
    pub(crate) primary: Option<u32>,
    /// IDirect3D7 のオブジェクト。
    pub(crate) d3d: Option<u32>,
    /// インターフェイス。
    pub(crate) faces: Faces<DrawVersion>,
    /// 作った関数。
    pub(crate) maker: Maker,
    /// GetSurfaceFromDC の渡す画面の DC。初めて求められたときに作る。
    pub(crate) screen_dc: Option<u32>,
    /// 表示モード (幅・高さ・深さ)。参照機の既定は 2560×1440・32 (ddcaps.golden)。
    pub(crate) mode: (u32, u32, u32),
}

impl Device {
    /// 作ったばかりの DirectDraw。
    ///
    /// # 契約
    /// - 後: 協調レベルも面も無く、表示モードは参照機の既定 (2560×1440・32 ビット) @test(sake::guests ddcaps::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を置くだけ
    #[flux_rs::spec(fn(DrawVersion, Maker) -> Device)]
    pub(crate) const fn new(version: DrawVersion, maker: Maker) -> Self {
        Self { level: None, exclusive: false, primary: None, d3d: None, faces: Faces::new(version), maker, screen_dc: None, mode: (2560, 1440, 32) }
    }
}

/// 面の役目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Role {
    /// 主面 (画面)。画素のメモリを持たない。
    Primary,
    /// 連鎖の主面。排他レベルの連鎖は画素のメモリを持ち、Flip で前の面の画素を見せる。
    PrimaryChain {
        /// 画素の先頭の番地。
        pixels: u32,
        /// 確保した長さ。
        reserved: u32,
    },
    /// オフスクリーン面。画素はゲストのメモリにある。
    Offscreen {
        /// 画素の先頭の番地。
        pixels: u32,
        /// 確保した長さ。
        reserved: u32,
        /// 画素のメモリの場所。
        memory: memory::Memory,
        /// 面の種類。
        shape: memory::Shape,
    },
}

/// Flip の連鎖の中の位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Chain {
    /// 連鎖でない面。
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
}

/// 面の状態。
#[derive(Clone, Debug)]
pub(crate) struct Surface {
    /// 作った DirectDraw。
    pub(crate) owner: Owner,
    /// 一意さの数 (GetUniquenessValue) — 1 から始めて ChangeUniquenessValue で増やす。
    pub(crate) uniqueness: u32,
    /// 貼り付けたユーザーのデータ (SetPrivateData) — GUID のバイト列を鍵に。
    pub(crate) private_data: std::collections::BTreeMap<[u8; 16], Vec<u8>>,
    /// 役目。
    pub(crate) role: Role,
    /// 画素の並び。
    pub(crate) plane: Plane,
    /// Lock している矩形 (NULL で Lock した全体も面いっぱいの矩形に直して入れる)。
    pub(crate) locks: Vec<Rect>,
    /// 転送元の色のキー (DDCKEY_SRCBLT)。
    pub(crate) key: Option<u32>,
    /// 付けた色表。
    pub(crate) palette: Option<u32>,
    /// 付けたクリッパ。
    pub(crate) clipper: Option<u32>,
    /// Flip の連鎖の中の位置。
    pub(crate) chain: Chain,
    /// GetDC が返した DC (開いていれば)。
    pub(crate) dc: Option<u32>,
    /// 参照を一つ持つ IDirect3D7。DirectDrawCreateEx の DirectDraw から作ったテクスチャの面だけが持つ (guest/ddowner.golden)。
    pub(crate) d3d7: Option<u32>,
    /// DDSCAPS_3DDEVICE を指定して作った面か。
    pub(crate) d3d: bool,
    /// 深度の面として作られたか (DDSCAPS_ZBUFFER)。
    pub(crate) zbuffer: bool,
    /// 貼り付けられた深度の面 (AddAttachedSurface)。
    pub(crate) zbuf: Option<u32>,
    /// 画素の確保を持つか。DuplicateSurface の写しは元の面に借りるので外さない。
    pub(crate) owns_backing: bool,
    /// インターフェイス。
    pub(crate) faces: Faces<SurfaceVersion>,
}

impl Surface {
    /// 作ったばかりの面。連鎖でも深度の面でも描画先でもない。
    ///
    /// # 契約
    /// - 後: 役目と並びを持ち、Lock・キー・色表・クリッパ・DC・深度の面の無い面 @test(sake::ddraw ddraw::the_ddraw_scenario_matches_windows)
    ///
    /// 篩型で絞らない: 装置の番号と並びはどの値でも (置くだけ)
    #[flux_rs::spec(fn(Owner, Role, Plane, SurfaceVersion) -> Surface)]
    pub(crate) const fn new(owner: Owner, role: Role, plane: Plane, version: SurfaceVersion) -> Surface {
        Surface {
            owner, role, plane,
            faces: Faces::new(version),
            uniqueness: 1,
            private_data: std::collections::BTreeMap::new(),
            locks: Vec::new(),
            key: None,
            palette: None,
            clipper: None,
            chain: Chain::None,
            dc: None,
            d3d7: None,
            d3d: false,
            zbuffer: false,
            zbuf: None,
            owns_backing: true,
        }
    }

    /// 画素の番地と確保した長さ (連鎖の主面かオフスクリーン面)。画素を持たない主面は `None`。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 面の画素の番地と確保した長さ (画素を持たなければ `None`)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> Option<(u32, u32)>)]
    pub(crate) const fn backing(&self) -> Option<(u32, u32)> {
        match self.role {
            Role::Primary => None,
            Role::PrimaryChain { pixels, reserved } | Role::Offscreen { pixels, reserved, .. } => Some((pixels, reserved)),
        }
    }

    /// 画素の番地を連鎖の回転で取り換える。
    ///
    /// # 契約
    /// - 拒む: 失敗しない
    /// - 後: 画素の番地と確保した長さを `backing` にし、前の値を返す (画素を持たなければ `None`)
    /// - 変える: self.role
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&mut Self, Option<(u32, u32)>) -> Option<(u32, u32)>)]
    pub(crate) const fn take_backing(&mut self, backing: Option<(u32, u32)>) -> Option<(u32, u32)> {
        let old = self.backing();
        if let Some((pixels, reserved)) = backing {
            self.role = match self.role {
                Role::Primary => Role::Primary,
                Role::PrimaryChain { .. } => Role::PrimaryChain { pixels, reserved },
                Role::Offscreen { memory, shape, .. } => Role::Offscreen { pixels, reserved, memory, shape },
            };
        }
        old
    }
}

impl Surface {
    /// DDSCAPS_TEXTURE を指定して作った面か。
    ///
    /// # 契約
    /// - 後: テクスチャの面なら真 @test(sake::guests d3d7hal::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
    #[flux_rs::spec(fn(&Self) -> bool)]
    pub(crate) const fn is_texture(&self) -> bool {
        matches!(self.role, Role::Offscreen { shape: memory::Shape::Texture, .. })
    }

    /// DDSCAPS の値 (実機: 主面 0x1000C200、システムメモリ 0x840、ビデオメモリ 0x10004040。
    /// 連鎖の面は COMPLEX・FLIP と、先頭は FRONTBUFFER、裏は BACKBUFFER を持つ)。
    ///
    /// # 契約
    /// - 後: 面の役割と連鎖の位置の DDSCAPS (実機の値)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(crate) const fn caps(&self) -> u32 {
        let base = match self.role {
            Role::Primary | Role::PrimaryChain { .. } => DDSCAPS_LOCALVIDMEM | DDSCAPS_VISIBLE | DDSCAPS_VIDEOMEMORY | DDSCAPS_PRIMARYSURFACE,
            Role::Offscreen { memory, shape, .. } => memory.caps() | shape.caps(),
        };
        let chained = match self.chain {
            Chain::None => base,
            Chain::Front { .. } => base | DDSCAPS_COMPLEX | DDSCAPS_FLIP | DDSCAPS_FRONTBUFFER,
            Chain::Back { .. } => base | DDSCAPS_COMPLEX | DDSCAPS_FLIP | DDSCAPS_BACKBUFFER,
        };
        let with_d3d = if self.d3d { chained | DDSCAPS_3DDEVICE } else { chained };
        if self.zbuffer { with_d3d | DDSCAPS_ZBUFFER } else { with_d3d }
    }

    /// 画素の形式。
    ///
    /// # 契約
    /// - 後: 面の画素の形式
    pub(crate) const fn format(&self) -> Format {
        self.plane.format()
    }
}

/// 色表の項目。
#[derive(Debug)]
pub(crate) enum Entries {
    /// PALETTEENTRY (赤・緑・青・フラグ)。
    Colors(Vec<[u8; 4]>),
    /// DDPCAPS_8BITENTRIES の色表の、項目ごとの 1 バイト (実機: 作成・SetEntries・GetEntries が項目の数だけのバイトを渡す — kikizake ddpal の entries8)。
    Indices(Vec<u8>),
}

/// 色表の状態。
#[derive(Debug)]
pub(crate) struct Palette {
    /// 作った DirectDraw。
    pub(crate) owner: Owner,
    /// 作ったときの DDPCAPS_* (GetCaps はこれを返す)。
    pub(crate) caps: u32,
    /// 深さに応じた数 (1 ビットなら 2、2 ビットなら 4、4 ビットなら 16、8 ビットなら 256) の項目。
    pub(crate) entries: Entries,
}

impl Palette {
    /// SetEntries が項目 `index` を書き換えるか。
    ///
    /// # 契約
    /// - 前: `caps` は作った色表の DDPCAPS_*
    /// - 後: 8 ビットで ALLOW256 の無い色表の最初と最後の項目 (黒と白) だけ偽 @kani(ddraw_palette_keeps_black_and_white)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, u32) -> bool)]
    pub(crate) const fn writes(caps: u32, index: u32) -> bool {
        caps & 0x44 != 0x4 || (index != 0 && index != 255)
    }

    /// 面に付けられるか。
    ///
    /// # 契約
    /// - 前: `caps` は作った色表の DDPCAPS_*
    /// - 後: 8 ビットの色表の番号の面と、256 色の色表の組だけ真 @kani(ddraw_palettes_fit_indexed_surfaces)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32, Format) -> bool)]
    pub(crate) const fn fits(caps: u32, format: Format) -> bool {
        matches!(format, Format::Indexed8) && Palette::colors(caps) == 256
    }

    /// 深さのフラグに応じた色数。
    ///
    /// # 契約
    /// - 前: `caps` は深さのフラグを 1 つだけ持つ
    /// - 拒む: 失敗しない
    /// - 後: 色数 (1 ビットなら 2、2 ビットなら 4、4 ビットなら 16、8 ビットなら 256)
    ///
    /// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
    #[flux_rs::spec(fn(u32) -> u32)]
    pub(crate) const fn colors(caps: u32) -> u32 {
        if caps & 0x100 != 0 { 2 } else if caps & 0x200 != 0 { 4 } else if caps & 0x1 != 0 { 16 } else { 256 }
    }

    /// 色数 `colors` の色表の、`first` から `count` 個の項目の範囲。
    ///
    /// # 契約
    /// - 拒む: 空か、色数を超える範囲なら `None` @kani(ddraw_palette_spans_stay_inside)
    /// - 後: 色数に収まる `count` 個の範囲 @kani(ddraw_palette_spans_stay_inside)
    ///
    /// 篩型で絞らない: 番号と数はどの値でも (全関数)
    #[flux_rs::spec(fn(u32, u32, u32) -> Option<core::ops::Range<u32>>)]
    pub(crate) fn span(colors: u32, first: u32, count: u32) -> Option<core::ops::Range<u32>> {
        let end = first.checked_add(count)?;
        (first < end && end <= colors).then_some(first..end)
    }
}

/// SetClipList の RGNDATA。
#[derive(Clone, Debug)]
pub(crate) struct ClipList {
    /// rcBound。渡されたまま持つ (実機: GetClipList が同じ値を返す — kikizake ddclip の list)。
    pub(crate) bound: Rect,
    /// 矩形。渡された並びのまま持つ。
    pub(crate) rects: Vec<Rect>,
}

/// クリッパの状態。
#[derive(Debug)]
pub(crate) struct Clipper {
    /// 作った DirectDraw。DirectDrawCreateClipper で作ったものはどの本体の子でもない (`None`)。
    pub(crate) owner: Option<Owner>,
    /// SetHWnd のウィンドウ。
    pub(crate) hwnd: Option<Hwnd>,
    /// SetClipList のリスト (決めていなければ `None`)。
    pub(crate) list: Option<ClipList>,
}

/// プロセスの DirectDraw のオブジェクト: ゲストの番地から状態へ。
#[derive(Debug, Default)]
pub struct Ddraw {
    pub(crate) objects: BTreeMap<u32, Object>,
    /// 作ったオブジェクトの数 (次のオブジェクトの [`Object::serial`])。
    pub(crate) made: u64,
}

pub(crate) const DDSCAPS_BACKBUFFER: u32 = 0x4;
pub(crate) const DDSCAPS_ZBUFFER: u32 = 0x2_0000;
pub(crate) const DDSCAPS_COMPLEX: u32 = 0x8;
pub(crate) const DDSCAPS_FLIP: u32 = 0x10;
pub(crate) const DDSCAPS_FRONTBUFFER: u32 = 0x20;
pub(crate) const DDSCAPS_OFFSCREENPLAIN: u32 = 0x40;
pub(crate) const DDSCAPS_PRIMARYSURFACE: u32 = 0x200;
pub(crate) const DDSCAPS_SYSTEMMEMORY: u32 = 0x800;
pub(crate) const DDSCAPS_TEXTURE: u32 = 0x1000;
pub(crate) const DDSCAPS_3DDEVICE: u32 = 0x2000;
pub(crate) const DDSCAPS_VIDEOMEMORY: u32 = 0x4000;
pub(crate) const DDSCAPS_VISIBLE: u32 = 0x8000;
pub(crate) const DDSCAPS_LOCALVIDMEM: u32 = 0x1000_0000;
pub(crate) const DDSCAPS_NONLOCALVIDMEM: u32 = 0x2000_0000;

impl crate::win::ctx::DllState for Ddraw {
    fn split(win: &mut crate::win::Windows) -> (&mut Self, &mut crate::win::Core) {
        (&mut win.ddraw, &mut win.core)
    }

    fn of(win: &crate::win::Windows) -> &Self {
        &win.ddraw
    }
}

/// この DLL の関数の表 ([`crate::win::api::Dll::Ddraw`] の [`crate::win::api::Dll::tables`])。win/ddraw/ の下の `static APIS` を全て並べる (sake-lint dll-layout)。
pub(in crate::win) static TABLES: [&[crate::win::api::Api]; 1] = [
    &api::APIS,
];

impl crate::win::ctx::SetsLastError for Ddraw {}
