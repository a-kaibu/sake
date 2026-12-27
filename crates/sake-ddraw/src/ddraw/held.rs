//! 装置と頂点バッファが持つ状態。

use super::*;

/// Direct3D 6 までの装置だけが持つ状態。
#[derive(Debug, Save)]
pub(crate) struct Early {
    /// 作った版。
    pub(crate) edition: Edition,
    /// 作ったときに渡したものの他の、渡したインターフェイス。
    pub(crate) faces: Known<DeviceFace>,
    /// SetLightState の値 (種類 1 から 8。0 は使わない)。
    pub(crate) light_states: [u32; 9],
    /// SetRenderState で置いた、Direct3D 7 から在る番号 ([`sake_ddraw_core::legacy::LATER`] から) の値。
    pub(crate) later: [u32; 120],
    /// 付けたビューポート (付けた順)。参照を一つずつ持つ。
    pub(crate) viewports: Vec<u32>,
    /// 選んだビューポート。参照を一つ持つ。
    pub(crate) current: Option<u32>,
    /// 描く前に写した光 (装置の `lights` と同じ並び) の記述が D3DLIGHT2 か。
    pub(crate) seconds: Vec<bool>,
    /// Begin から End の間に渡された頂点。
    pub(crate) batch: Option<d3d::early_draw::Batch>,
    /// 描くときに効く段 0 の状態。
    pub(crate) texels: sake_ddraw_core::texels::Texels,
    /// IDirect3DDevice2 の D3DSTATS が数えるもの。
    pub(crate) counts: sake_ddraw_core::tracking::Counts,
    /// 今の描画がクリップの状態の (外側の符号, 範囲) を書き換えるか (DONOTCLIP と DONOTUPDATEEXTENTS)。
    pub(crate) tracked: (bool, bool),
    /// IDirect3DDevice の行列。
    pub(crate) matrices: sake_ddraw_core::matrices::Matrices,
    /// Execute が覚える範囲。
    pub(crate) executed: sake_ddraw_core::tracking::Executed,
    /// 最後の Pick が当てた三角形 (GetPickRecords が返す)。
    pub(crate) picked: Vec<sake_ddraw_core::pick::Hit>,
}

/// IDirect3DDevice7 の状態。
#[derive(Debug, Save)]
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
    /// Direct3D 6 までの装置の、版だけの状態。Direct3D 7 の装置には無い。
    pub(crate) early: Option<Early>,

}

/// IDirect3DVertexBuffer7 の状態。頂点の並びはゲストのメモリにあり、Lock はその番地を返す。
#[derive(Debug, Save)]
pub(crate) struct VertexBuffer7 {
    /// 作った DirectDraw。
    pub(crate) owner: Owner,
    /// 頂点の形 (FVF)。実機は 0 でも作れる (d3d7vb.golden の cvb-fvf0)。
    pub(crate) fvf: u32,
    /// 頂点の数。
    pub(crate) numverts: u32,
    /// 頂点の並びのゲストのメモリの番地。
    pub(crate) memory: u32,
    /// 作るときに渡された dwCaps。GetVertexBufferDesc が返す。
    pub(crate) caps: u32,
    /// どの版の頂点バッファか。
    pub(crate) version: VertexBufferVersion,
    /// Optimize の後は Lock できない。
    pub(crate) optimized: bool,
}

/// 頂点バッファのインターフェイスの版。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Save)]
pub(crate) enum VertexBufferVersion {
    /// IDirect3DVertexBuffer (Direct3D 6)。
    First,
    /// IDirect3DVertexBuffer7。
    Seventh,
}

/// DirectDraw の状態。
#[derive(Debug, Save)]
pub(crate) struct Device {
    /// SetCooperativeLevel (DDSCL_NORMAL) で決めたウィンドウ。
    pub(crate) level: Option<Hwnd>,
    /// 排他の協調レベルか (DDSCL_EXCLUSIVE | DDSCL_FULLSCREEN)。
    pub(crate) exclusive: bool,
    /// 主面。
    pub(crate) primary: Option<u32>,
    /// IDirect3D の版ごとのインターフェイス。
    pub(crate) d3d: Known<Direct3dVersion>,
    /// インターフェイス。
    pub(crate) faces: Faces<DrawVersion>,
    /// 作った関数。
    pub(crate) maker: Maker,
    /// GetSurfaceFromDC の渡す画面の DC。初めて求められたときに作る。
    pub(crate) screen_dc: Option<u32>,
    /// 表示モードと、表示の層が持つ参照。
    pub(crate) display: screen::Display,
    /// CoCreateInstance で作って、Initialize をまだ呼んでいないか。
    pub(crate) pending: bool,
}

impl Device {
    /// 作ったばかりの DirectDraw。
    ///
    /// # 契約
    /// - 後: 協調レベルも面も無く、表示モードは参照機の既定 (2560×1440・32 ビット) @test(sake::guests ddcaps::the_default_host_matches_windows)
    pub(crate) const fn new(version: DrawVersion, maker: Maker) -> Self {
        Self { level: None, exclusive: false, primary: None, d3d: Known::new(), faces: Faces::new(version), maker, screen_dc: None, display: screen::Display::UNSET, pending: false }
    }
}

/// 面の画素のメモリ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(crate) struct Backing {
    /// 画素の先頭の番地。
    pub(crate) pixels: u32,
    /// 確保した長さ。
    pub(crate) reserved: u32,
}
