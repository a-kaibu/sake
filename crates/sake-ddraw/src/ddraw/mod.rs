//! DirectDraw 7: ddraw.dll の `DirectDrawCreateEx` と、IDirectDraw7・IDirectDraw・
//! IDirectDrawSurface7・IDirectDrawPalette・IDirectDrawClipper の方法。
//!
//! オブジェクトはゲストのメモリの COM の区画 ([`sake::win::ole32::com`]) で、その番地から状態を引く。面の画素は
//! ゲストのメモリに置き、Lock はその番地を返す。主面への転送は、クリッパのウィンドウの面へ書いて
//! ホストへ見せる。返す値は Windows 実機の出力 (guest/ddraw.golden) で確かめる。

pub mod cases;
mod classes;
pub mod api;
mod ask;
mod attach;
mod between;
mod create;
pub(crate) mod drivers;
mod formats;
mod make;
pub(crate) mod faces;
mod gamma;
mod lineup;
pub(crate) mod modes;
mod needs;
pub mod d3d;
mod desc;
pub(crate) mod query;
#[cfg(kani)]
mod proofs;
mod refs;
pub(crate) mod search;
mod tables;
mod surface;
mod tex;
mod transfer;
pub mod vtables;

use sake_user32::desk::Desk;
use sake_ddraw_core::devices::{DeviceFace, Edition};
pub(crate) use sake_ddraw_core::devices::Rasterizer;
use sake_save::Save;
use sake_ordered::BTreeMap;

use self::attach::{Links, Role};
use sake_raster::surface::plane::{Format, Plane, Rect};
use self::create::Plan;
use self::desc::{Caps2, PixelFormat};
use self::faces::{Direct3dVersion, DrawVersion, Faces, Known, Maker, SurfaceVersion, TextureVersion};

use sake::win::leaf::Continues;
use sake::win::Reply;
use sake::win::ctx::Ctx;
use sake::end::End;
use sake::win::args::Hwnd;

/// 一つのオブジェクト。
#[derive(Debug, Save)]
pub(crate) struct Object {
    /// 参照の数。
    #[save(1)]
    pub(crate) refs: u32,
    /// 種類と状態。
    #[save(2)]
    pub(crate) kind: Kind,
    /// プロセスで作った順の番号 (同じ番地に後から作ったオブジェクトと見分ける。[`search::Listed`])。
    #[save(3)]
    pub(crate) serial: u64,
}

/// オブジェクトの種類。
#[derive(Debug, Save)]
pub(crate) enum Kind {
    /// DirectDraw の本体。番地は作った版のインターフェイスである。
    #[save(1)]
    Device(#[save(1)] Box<Device>),
    /// DirectDraw の、作った版でないインターフェイス。
    #[save(2)]
    DrawFace {
        /// 本体。
        #[save(1)]
        core: u32,
        /// 版。
        #[save(2)]
        version: DrawVersion,
    },
    /// 面の本体。番地は作った版のインターフェイスである。
    #[save(3)]
    Surface(#[save(1)] Box<Surface>),
    /// 面の、作った版でないインターフェイス。
    #[save(4)]
    SurfaceFace {
        /// 本体。
        #[save(1)]
        core: u32,
        /// 版。
        #[save(2)]
        version: SurfaceVersion,
    },
    /// IDirectDrawPalette。
    #[save(5)]
    Palette(#[save(1)] Palette),
    /// IDirectDrawClipper。
    #[save(6)]
    Clipper(#[save(1)] Clipper),
    /// IDirect3D の版ごとのインターフェイス。参照は自ら数えず、`owner` の参照として数える (guest/ddshare.golden)。DirectDraw の本体がある間は消えない。
    #[save(7)]
    Direct3d {
        /// 初めに問い合わせた DirectDraw のインターフェイス。
        #[save(1)]
        owner: u32,
        /// 版。
        #[save(2)]
        version: Direct3dVersion,
    },
    /// IDirect3DTexture と IDirect3DTexture2。参照は自ら数えず、面を作った版のインターフェイスの参照として数える (guest/ddfaces.golden)。
    #[save(8)]
    Texture {
        /// 面の本体。
        #[save(1)]
        core: u32,
    },
    /// IDirectDrawGammaControl。面のもう一つのインターフェイスで、参照を自ら数える (guest/ddgamma.golden)。
    #[save(9)]
    Gamma {
        /// 面の本体。
        #[save(1)]
        core: u32,
    },
    /// IDirect3DDevice7。Direct3D の描画の装置。
    #[save(10)]
    Device7(#[save(1)] Box<Device7>),
    /// IDirect3DVertexBuffer7。Direct3D の頂点バッファ。
    #[save(11)]
    VertexBuffer7(#[save(1)] VertexBuffer7),
    /// Direct3D 6 までの装置の、作ったときに渡したものの他のインターフェイス。参照は本体が数える。
    #[save(12)]
    DeviceFace {
        /// 装置の本体。
        #[save(1)]
        core: u32,
    },
    /// IDirect3DViewport・2・3。
    #[save(13)]
    Viewport(#[save(1)] Box<d3d::view::Viewport>),
    /// IDirect3DMaterial2・3。
    #[save(14)]
    Material(#[save(1)] Box<d3d::matter::Material>),
    /// IDirect3DExecuteBuffer。
    #[save(17)]
    ExecuteBuffer(#[save(1)] Box<d3d::execute::ExecuteBuffer>),
    /// IDirect3DLight。
    #[save(15)]
    Light(#[save(1)] d3d::matter::Light),
    /// 材料の、作った版でないインターフェイス。参照は本体が数える。
    #[save(16)]
    MaterialFace {
        /// 材料の本体。
        #[save(1)]
        core: u32,
    },
}

impl Kind {
    /// 版ごとのインターフェイスの指す本体。
    ///
    /// # 契約
    /// - 拒む: 本体そのものと、版を持たないオブジェクトは `None`
    /// - 後: インターフェイスの覚えた本体の番地 @kani(ddraw_faces_lead_to_their_core) @test(sake::guests ddfaces::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (返すだけ)
    pub(crate) const fn core(&self) -> Option<u32> {
        match self {
            Self::DrawFace { core, version: _ } | Self::SurfaceFace { core, version: _ } | Self::Texture { core } | Self::Gamma { core } | Self::DeviceFace { core } | Self::MaterialFace { core } => Some(*core),
            Self::Device(_) | Self::Surface(_) | Self::Palette(_) | Self::Clipper(_) | Self::Direct3d { .. } | Self::Device7(_) | Self::VertexBuffer7(_) | Self::Viewport(_) | Self::Material(_) | Self::Light(_) | Self::ExecuteBuffer(_) => None,
        }
    }
}

/// 作った DirectDraw への参照。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Owner {
    /// 作った DirectDraw のインターフェイス。
    #[save(1)]
    pub(crate) face: u32,
    /// `face` に持つ参照の数。
    #[save(2)]
    pub(crate) refs: u32,
}

impl Owner {
    /// 作った DirectDraw の参照を持たない面の持ち主 (DuplicateSurface の写し、ミップマップの段とキューブの面、試しに作る面)。
    ///
    /// # 契約
    /// - 後: `face` に持つ参照は 0 で、面が消えても本体の参照の数は変わらない @kani(ddraw_copies_hold_nothing) @test(sake::guests ddhold::any_working_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (持つだけ)
    pub(super) const fn borrowed(face: u32) -> Self {
        Self { face, refs: 0 }
    }
}

/// 状態ブロックの中身 — (種類, (ステート, 値) の列)。種類 0 は begin/end の録画。
#[derive(Debug, Save)]
pub(crate) struct StateBlock(#[save(1)] pub(crate) u32, #[save(2)] pub(crate) Vec<(u32, u32)>);

/// Direct3D 6 までの装置だけが持つ状態。
#[derive(Debug, Save)]
pub(crate) struct Early {
    /// 作った版。
    #[save(1)]
    pub(crate) edition: Edition,
    /// 作ったときに渡したものの他の、渡したインターフェイス。
    #[save(2)]
    pub(crate) faces: Known<DeviceFace>,
    /// SetLightState の値 (種類 1 から 8。0 は使わない)。
    #[save(3, absent = sake_ddraw_core::legacy::LIGHT_STATES)]
    pub(crate) light_states: [u32; 9],
    /// SetRenderState で置いた、Direct3D 7 から在る番号 ([`sake_ddraw_core::legacy::LATER`] から) の値。
    #[save(4, absent = [u32::MAX; 120])]
    pub(crate) later: [u32; 120],
    /// 付けたビューポート (付けた順)。参照を一つずつ持つ。
    #[save(5, absent = Vec::new())]
    pub(crate) viewports: Vec<u32>,
    /// 選んだビューポート。参照を一つ持つ。
    #[save(6, absent = None)]
    pub(crate) current: Option<u32>,
    /// 描く前に写した光 (装置の `lights` と同じ並び) の記述が D3DLIGHT2 か。
    #[save(7, absent = Vec::new())]
    pub(crate) seconds: Vec<bool>,
    /// Begin から End の間に渡された頂点。
    #[save(8, absent = None)]
    pub(crate) batch: Option<d3d::early_draw::Batch>,
    /// 描くときに効く段 0 の状態。
    #[save(9, absent = sake_ddraw_core::texels::Texels::default())]
    pub(crate) texels: sake_ddraw_core::texels::Texels,
    /// IDirect3DDevice2 の D3DSTATS が数えるもの。
    #[save(10, absent = sake_ddraw_core::tracking::Counts::default())]
    pub(crate) counts: sake_ddraw_core::tracking::Counts,
    /// 今の描画がクリップの状態の (外側の符号, 範囲) を書き換えるか (DONOTCLIP と DONOTUPDATEEXTENTS)。
    #[save(11, absent = (true, true))]
    pub(crate) tracked: (bool, bool),
    /// IDirect3DDevice の行列。
    #[save(12, absent = sake_ddraw_core::matrices::Matrices::default())]
    pub(crate) matrices: sake_ddraw_core::matrices::Matrices,
    /// Execute が覚える範囲。
    #[save(13, absent = sake_ddraw_core::tracking::Executed::default())]
    pub(crate) executed: sake_ddraw_core::tracking::Executed,
}

/// IDirect3DDevice7 の状態。
#[derive(Debug, Save)]
pub(crate) struct Device7 {
    /// 描く仕組み (装置を作った GUID)。
    #[save(1)]
    pub(crate) rasterizer: Rasterizer,
    /// 作った DirectDraw。
    #[save(2)]
    pub(crate) owner: Owner,
    /// この装置を作った IDirect3D7 のオブジェクト (GetDirect3D が返す)。
    #[save(3)]
    pub(crate) d3d: u32,
    /// 描画先の面 (参照を一つ持つ)。
    #[save(4)]
    pub(crate) surface: u32,
    /// 描画時に直接使う変換済み頂点バッファ。装置が参照を一つ持つ。
    #[save(5)]
    pub(crate) vertex_buffer: Option<u32>,
    /// レンダーステート (0 から 255。無効なステートの値は読まない)。
    #[save(6)]
    pub(crate) states: [u32; 256],
    /// BeginScene と EndScene の間か。
    #[save(7)]
    pub(crate) in_scene: bool,
    /// ビューポート (x・y・幅・高さ・minz・maxz のビット)。既定は描画先いっぱいで z は 0 から 1。
    #[save(8)]
    pub(crate) viewport: [u32; 6],
    /// 変換の行列 (種類 1 から 6 のそれぞれ 16 個のビット。既定は単位)。
    #[save(9)]
    pub(crate) transforms: [[u32; 16]; 7],
    /// SetTexture で据えたテクスチャの面 (段, 面の本体)。装置が段ごとに参照を一つ持つ。
    #[save(10)]
    pub(crate) textures: Vec<(u32, u32)>,
    /// SetTextureStageState で書いた値 (段, ステート, 値)。実機は検査しないので段 99 も
    /// ステート 99 も DD_OK (d3d7tss.golden)。読みは既定に倒す。
    #[save(11)]
    pub(crate) texstates: Vec<(u32, u32, u32)>,
    /// SetMaterial で据えた材料 (17 個のビット — diffuse・ambient・specular・emissive の
    /// r,g,b,a と power)。既定は全部 0。
    #[save(12)]
    pub(crate) material: [u32; 17],
    /// SetLight で据えた光 (番号, 26 個のビット, 灯いているか)。D3DLIGHT7 は type・
    /// diffuse・specular・ambient・position・direction・range から phi まで。
    #[save(13)]
    pub(crate) lights: Vec<(u32, [u32; 26], bool)>,
    /// BeginStateBlock から EndStateBlock の間に録っている (ステート, 値) の列。
    /// 録画の間は SetRenderState が装置でなくここに書く (実機: d3d7sb.golden の sb-mid)。
    #[save(14)]
    pub(crate) recording: Option<Vec<(u32, u32)>>,
    /// 状態ブロック (トークンは番号 + 1)。消されたものは `None` — apply すると
    /// 何もせず DD_OK、もう一度消すと 0x88760834 (d3d7sb.golden)。
    #[save(15)]
    pub(crate) state_blocks: Vec<Option<StateBlock>>,
    /// クリップの状態 — (status, x/y の extents のビット)。実機の既定は status 0x01fff000、
    /// minx/miny が 2048.0・maxx/maxy が 0 (d3d7clip.golden の cs0)。z の extents は EXTENTS2 では書かない。
    #[save(16)]
    pub(crate) clip_status: (u32, [u32; 4]),
    /// ユーザー定義のクリップ面 — index ごとの 4 つの float。
    #[save(17)]
    pub(crate) clip_planes: Vec<(u32, [u32; 4])>,
    /// Direct3D 6 までの装置の、版だけの状態。Direct3D 7 の装置には無い。
    #[save(18, absent = None)]
    pub(crate) early: Option<Early>,

}

/// IDirect3DVertexBuffer7 の状態。頂点の並びはゲストのメモリにあり、Lock はその番地を返す。
#[derive(Debug, Save)]
pub(crate) struct VertexBuffer7 {
    /// 作った DirectDraw。
    #[save(1)]
    pub(crate) owner: Owner,
    /// 頂点の形 (FVF)。実機は 0 でも作れる (d3d7vb.golden の cvb-fvf0)。
    #[save(2)]
    pub(crate) fvf: u32,
    /// 頂点の数。
    #[save(3)]
    pub(crate) numverts: u32,
    /// 頂点の並びのゲストのメモリの番地。
    #[save(4)]
    pub(crate) memory: u32,
    /// 作るときに渡された dwCaps。GetVertexBufferDesc が返す。
    #[save(5, absent = 0)]
    pub(crate) caps: u32,
    /// どの版の頂点バッファか。
    #[save(6, absent = VertexBufferVersion::Seventh)]
    pub(crate) version: VertexBufferVersion,
    /// Optimize の後は Lock できない。
    #[save(7, absent = false)]
    pub(crate) optimized: bool,
}

/// 頂点バッファのインターフェイスの版。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub(crate) enum VertexBufferVersion {
    /// IDirect3DVertexBuffer (Direct3D 6)。
    #[save(1)]
    First,
    /// IDirect3DVertexBuffer7。
    #[save(2)]
    Seventh,
}

/// DirectDraw の状態。
#[derive(Debug, Save)]
pub(crate) struct Device {
    /// SetCooperativeLevel (DDSCL_NORMAL) で決めたウィンドウ。
    #[save(1)]
    pub(crate) level: Option<Hwnd>,
    /// 排他の協調レベルか (DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)。
    #[save(2)]
    pub(crate) exclusive: bool,
    /// 主面。
    #[save(3)]
    pub(crate) primary: Option<u32>,
    /// IDirect3D の版ごとのインターフェイス。
    #[save(4)]
    pub(crate) d3d: Known<Direct3dVersion>,
    /// インターフェイス。
    #[save(5)]
    pub(crate) faces: Faces<DrawVersion>,
    /// 作った関数。
    #[save(6)]
    pub(crate) maker: Maker,
    /// GetSurfaceFromDC の渡す画面の DC。初めて求められたときに作る。
    #[save(7)]
    pub(crate) screen_dc: Option<u32>,
    /// 表示モード (幅・高さ・深さ)。参照機の既定は 2560×1440・32 (ddcaps.golden)。
    #[save(8)]
    pub(crate) mode: (u32, u32, u32),
    /// CoCreateInstance で作って、Initialize をまだ呼んでいないか。
    #[save(9, absent = false)]
    pub(crate) pending: bool,
}

impl Device {
    /// 作ったばかりの DirectDraw。
    ///
    /// # 契約
    /// - 後: 協調レベルも面も無く、表示モードは参照機の既定 (2560×1440・32 ビット) @test(sake::guests ddcaps::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を置くだけ
    pub(crate) const fn new(version: DrawVersion, maker: Maker) -> Self {
        Self { level: None, exclusive: false, primary: None, d3d: Known::new(), faces: Faces::new(version), maker, screen_dc: None, mode: (2560, 1440, 32), pending: false }
    }
}

/// 面の画素のメモリ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Backing {
    /// 画素の先頭の番地。
    #[save(1)]
    pub(crate) pixels: u32,
    /// 確保した長さ。
    #[save(2)]
    pub(crate) reserved: u32,
}

/// 一度の CreateSurface で共に作った面の中の位置。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(crate) enum Chain {
    /// 一つだけの面。
    #[save(1)]
    None,
    /// 連鎖の先頭 (front buffer)。`next` は最初の裏の面。
    #[save(2)]
    Front {
        /// 連鎖の次の面。
        #[save(1)]
        next: u32,
        /// 裏の面の数 (GetSurfaceDesc の dwBackBufferCount)。
        #[save(2)]
        backs: u32,
    },
    /// 連鎖の裏の面 (back buffer)。`next` は次の面 (最後は先頭)。
    #[save(3)]
    Back {
        /// 連鎖の次の面。
        #[save(1)]
        next: u32,
    },
    /// ミップマップやキューブマップの根の面。
    #[save(4)]
    Whole {
        /// 付いている面。キューブマップなら面の旗の上から順に並び、最後が次の段。
        #[save(1)]
        parts: Vec<u32>,
    },
    /// ミップマップの下の段か、キューブマップの根でない面。根の面と共に消える。
    #[save(5)]
    Part {
        /// 付いている次の段 (最後の段なら空)。
        #[save(1)]
        parts: Vec<u32>,
    },
}

impl Chain {
    /// ほかの面と共に消える面か。
    ///
    /// # 契約
    /// - 後: 連鎖の裏の面と、ミップマップやキューブマップの根でない面なら真 @test(sake::guests ddrefs::the_default_host_matches_windows) @test(sake::guests ddmips::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 列挙子を見るだけ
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
    #[save(1)]
    pub(crate) area: Rect,
    /// 読むだけ (DDLOCK_READONLY) の Lock か。
    #[save(2)]
    pub(crate) readonly: bool,
}

/// 面の状態。
#[derive(Debug, Save)]
pub(crate) struct Surface {
    /// 作った DirectDraw。
    #[save(1)]
    pub(crate) owner: Owner,
    /// 一意さの数 (GetUniquenessValue) — 1 から始め、中身を変える操作のたびに [`Surface::rewritten`] で増やす。
    #[save(2)]
    pub(crate) uniqueness: u32,
    /// 貼り付けたユーザーのデータ (SetPrivateData) — GUID のバイト列を鍵に。
    #[save(3)]
    pub(crate) private_data: sake_ordered::BTreeMap<[u8; 16], Vec<u8>>,
    /// 性質 (DDSCAPS2)。作るときに決まり、変わらない。
    #[save(4)]
    pub(crate) caps: Caps2,
    /// GetPixelFormat と記述が返す形式。
    #[save(5)]
    pub(crate) described: PixelFormat,
    /// ミップマップの段の数 (DDSCAPS_MIPMAP の面だけ)。
    #[save(6)]
    pub(crate) mipmaps: Option<u32>,
    /// テクスチャの段 (DDSD_TEXTURESTAGE を指定して作った面だけ)。
    #[save(7)]
    pub(crate) stage: Option<u32>,
    /// 記述にそのまま残る旗。
    #[save(8)]
    pub(crate) kept: u32,
    /// 画素のメモリ。排他でない主面は持たない。
    #[save(9)]
    pub(crate) backing: Option<Backing>,
    /// 画素の並び。
    #[save(10)]
    pub(crate) plane: Plane,
    /// Lock している矩形 (NULL で Lock した全体も面いっぱいの矩形に直して入れる)。
    #[save(11)]
    pub(crate) locks: Vec<Held>,
    /// 転送元の色のキー (DDCKEY_SRCBLT)。渡されたままの値で、画素のビットに絞るのは転送のとき ([`sake_raster::surface::tint::Key`])。
    #[save(12)]
    pub(crate) key: Option<u32>,
    /// 付けた色表。
    #[save(13)]
    pub(crate) palette: Option<u32>,
    /// 付けたクリッパ。
    #[save(14)]
    pub(crate) clipper: Option<u32>,
    /// Flip の連鎖の中の位置。
    #[save(15)]
    pub(crate) chain: Chain,
    /// GetDC が返した DC (開いていれば)。
    #[save(16)]
    pub(crate) dc: Option<sake_gdi32::Lent>,
    /// 参照を一つ持つ IDirect3D7。DirectDrawCreateEx の DirectDraw から作ったテクスチャの面だけが持つ (guest/ddowner.golden)。
    #[save(17)]
    pub(crate) d3d7: Option<u32>,
    /// AddAttachedSurface で付いた面。
    #[save(18)]
    links: Links,
    /// 画素の確保を持つか。DuplicateSurface の写しは元の面に借りるので外さない。
    #[save(19)]
    pub(crate) owns_backing: bool,
    /// インターフェイス。
    #[save(20)]
    pub(crate) faces: Faces<SurfaceVersion>,
    /// 版ごとの Direct3D のテクスチャのインターフェイス。
    #[save(21)]
    pub(crate) textures: Known<TextureVersion>,
    /// IDirectDrawGammaControl。
    #[save(22)]
    pub(crate) gamma: Option<u32>,
    /// 面の QueryInterface で作った Direct3D 2 の装置。面が消えると消える。
    #[save(23, absent = None)]
    pub(crate) device: Option<u32>,
}

impl Surface {
    /// 同じ画素の番地を見る写し (DuplicateSurface)。`face` の DirectDraw の `version` の面で、DirectDraw と IDirect3D7 の参照も、画素の確保も持たない
    /// (実機: 画素を最後まで持つ面が元の分を持つ。guest/ddrefs.golden の copied・one)。
    ///
    /// # 契約
    /// - 後: 性質・形式・並び・一意さの数の同じ、キー・データ・Lock・連鎖・DC・付いた物・ほかのインターフェイスの無い面 @test(sake::guests ddkept::the_default_host_matches_windows) @test(sake::guests ddcopies::the_default_host_matches_windows) @test(sake::guests ddrefs::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (置くだけ)
    pub(super) fn duplicate(&self, face: u32, version: SurfaceVersion) -> Surface {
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
            gamma: None,
            device: None,
        }
    }

    /// 計画 `plan` の根の面。まだ連鎖にも組にも入っていない。
    ///
    /// # 契約
    /// - 後: 計画の性質・形式・キーと、並びと画素を持ち、Lock・色表・クリッパ・DC・深度の面の無い面 @test(sake-ddraw::ddraw ddraw::the_ddraw_scenario_matches_windows)
    ///
    /// 篩型で絞らない: 装置の番号と並びはどの値でも (置くだけ)
    pub(super) const fn new(owner: Owner, plan: &Plan, plane: Plane, backing: Option<Backing>, version: SurfaceVersion) -> Surface {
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
            gamma: None,
            device: None,
        }
    }

    /// 付いている深度の面。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 最後に付けた、違う種類の深度の面のインターフェイス @test(sake::guests dddepth::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 状態を見るだけ
    pub(crate) fn zbuf(&self) -> Option<u32> {
        self.links.latest(Role::Depth).map(|link| link.to)
    }

    /// 面の中身を変えうる操作 (書ける Lock の Unlock、Blt・BltFast、ReleaseDC、SetPalette、ChangeUniquenessValue) の印を残す。
    ///
    /// # 契約
    /// - 後: 一意さの数がひとつ増える @test(sake::guests ddunique::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 数はどの値でも (上がりきれば 0 に戻る)
    #[flux_rs::spec(fn(&mut Self))]
    pub(super) const fn rewritten(&mut self) {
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
#[derive(Debug, Save)]
pub(crate) enum Entries {
    /// PALETTEENTRY (赤・緑・青・フラグ)。
    #[save(1)]
    Colors(#[save(1)] Vec<[u8; 4]>),
    /// DDPCAPS_8BITENTRIES の色表の、項目ごとの 1 バイト (実機: 作成・SetEntries・GetEntries が項目の数だけのバイトを渡す — kikizake ddpal の entries8)。
    #[save(2)]
    Indices(#[save(1)] Vec<u8>),
}

/// 色表の状態。
#[derive(Debug, Save)]
pub(crate) struct Palette {
    /// 作った DirectDraw。
    #[save(1)]
    pub(crate) owner: Owner,
    /// 作ったときの DDPCAPS_* (GetCaps はこれを返す)。
    #[save(2)]
    pub(crate) caps: u32,
    /// 深さに応じた数 (1 ビットなら 2、2 ビットなら 4、4 ビットなら 16、8 ビットなら 256) の項目。
    #[save(3)]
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
    pub(crate) const fn fits(caps: u32, format: Format) -> bool {
        matches!(format, Format::Indexed8) && Palette::colors(caps) == 256
    }

    /// 深さのフラグに応じた色数。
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
    pub(crate) fn span(colors: u32, first: u32, count: u32) -> Option<core::ops::Range<u32>> {
        let end = first.checked_add(count)?;
        (first < end && end <= colors).then_some(first..end)
    }
}

/// SetClipList の RGNDATA。
#[derive(Clone, Debug, Save)]
pub(crate) struct ClipList {
    /// rcBound。渡されたまま持つ (実機: GetClipList が同じ値を返す — kikizake ddclip の list)。
    #[save(1)]
    pub(crate) bound: Rect,
    /// 矩形。渡された並びのまま持つ。
    #[save(2)]
    pub(crate) rects: Vec<Rect>,
}

/// クリッパの状態。
#[derive(Debug, Save)]
pub(crate) struct Clipper {
    /// 作った DirectDraw。DirectDrawCreateClipper で作ったものはどの本体の子でもない (`None`)。
    #[save(1)]
    pub(crate) owner: Option<Owner>,
    /// SetHWnd のウィンドウ。
    #[save(2)]
    pub(crate) hwnd: Option<Hwnd>,
    /// SetClipList のリスト (決めていなければ `None`)。
    #[save(3)]
    pub(crate) list: Option<ClipList>,
    /// CoCreateInstance で作って、Initialize をまだ呼んでいないか。
    #[save(4, absent = false)]
    pub(crate) pending: bool,
}

/// プロセスの DirectDraw のオブジェクト: ゲストの番地から状態へ。
#[derive(Debug, Default, Save)]
pub struct Ddraw {
    #[save(1)]
    pub(crate) objects: BTreeMap<u32, Object>,
    /// 作ったオブジェクトの数 (次のオブジェクトの [`Object::serial`])。
    #[save(2)]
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

sake::win::leaf::leaf!(Ddraw, Ddraw, continues search::Walk, over Desk, interfaces &vtables::INTERFACES, classes &classes::CLASSES);

impl Continues for Ddraw {
    fn returned(ctx: &mut Ctx<'_, '_, Ddraw>, next: search::Walk, result: u32, _contents: &[Vec<u8>]) -> Result<Reply, End> {
        search::enum_surfaces_returned(ctx, next, result)
    }
}

/// この DLL の関数の表。win/ddraw/ の下の `static APIS` を全て並べる。
static TABLES: &[&[sake::win::api::Api]] = &[
    &api::APIS,
    &drivers::APIS,
];

impl sake::win::ctx::SetsLastError for Ddraw {}
