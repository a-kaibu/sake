//! Direct3D のビューポート・材料・光・実行バッファ・背景が持つ状態。

use sake_save::Save;

use crate::faces::{Known, SurfaceVersion};
use crate::objects::{Kind, Table};
use crate::planes::Owner;
use crate::view::{MaterialVersion, Window};

/// ビューポートの状態。
#[derive(Debug, Save)]
pub struct Viewport {
    /// 作った DirectDraw。
    pub owner: Owner,
    /// 付いている装置。
    pub device: Option<u32>,
    /// 視野。決めるまでは無い。
    pub window: Option<Window>,
    /// 背景の材料の番号。
    pub background: Option<u32>,
    /// 照らす光 (付けた順)。参照を一つずつ持つ。
    pub lights: Vec<u32>,
    /// 背景の深度面。
    pub depth: Option<Backdrop>,
}

/// 材料の状態。
#[derive(Debug, Save)]
pub struct Material {
    /// 作った DirectDraw。
    pub owner: Owner,
    /// D3DMATERIAL の 20 語。先頭は大きさ。
    pub words: [u32; 20],
    /// 本体の番地の版。
    pub version: MaterialVersion,
    /// 本体でない版のインターフェイス。
    pub faces: Known<MaterialVersion>,
}

/// 光の状態。
#[derive(Debug, Save)]
pub struct Light {
    /// 作った DirectDraw。
    pub owner: Owner,
    /// 渡された D3DLIGHT か D3DLIGHT2 の語。先頭は大きさ。決めるまでは空。
    pub words: Vec<u32>,
    /// 照らすビューポート。
    pub viewport: Option<u32>,
}

/// 実行バッファの状態。
#[derive(Debug, Save)]
pub struct ExecuteBuffer {
    /// 中身のあるゲストのメモリの番地。
    pub memory: u32,
    /// 大きさ。
    pub size: u32,
    /// Lock から Unlock の間か。
    pub locked: bool,
    /// SetExecuteData の D3DEXECUTEDATA。実行すると dsStatus を書き換える。
    pub data: [u32; 12],
}

/// Begin から End の間に渡された頂点。
#[derive(Debug, Save)]
pub struct Batch {
    /// 図形の種類。
    pub kind: u32,
    /// 頂点の形。
    pub fvf: u32,
    /// 頂点の数。
    pub count: u32,
    /// 頂点の並び。
    pub bytes: Vec<u8>,
    /// 始めたときの旗。
    pub flags: u32,
    /// BeginIndexed で始めた組の索引。Begin の組には無い。
    pub picks: Option<Vec<u16>>,
}

/// ビューポートの背景の深度面。置き換えるときに `face` の参照を一つ手放す。SetBackgroundDepth は渡されたインターフェイスを参照を増やさず覚え、
/// SetBackgroundDepth2 は IDirectDrawSurface を参照を一つ増やして覚える (guest/d3d6part.golden の swaps)。
#[derive(Clone, Copy, Debug, Save)]
pub struct Backdrop {
    /// 覚えたインターフェイスの番地。
    pub face: u32,
}

impl Backdrop {
    /// Clear がこの面を写せるか。実機は、覚えたのが IDirectDrawSurface4 や 7 なら E_INVALIDARG を返す
    /// (guest/d3d6part.golden の v3 の 1set の後の clear)。
    ///
    /// # 契約
    /// - 後: 覚えた番地の面が IDirectDrawSurface4 か 7 なら偽 @test(ddraw_backdrops_read_older_faces)
    #[must_use]
    pub fn readable(self, ddraw: &Table) -> bool {
        !matches!(version_of(ddraw, self.face), Some(SurfaceVersion::Fourth | SurfaceVersion::Seventh))
    }
}

/// インターフェイス `face` の面の版。面でなければ `None`。
fn version_of(ddraw: &Table, face: u32) -> Option<SurfaceVersion> {
    match ddraw.objects.get(&face).map(|object| &object.kind) {
        Some(Kind::SurfaceFace { core: _, version }) => Some(*version),
        Some(Kind::Surface(made)) => Some(made.faces.made()),
        Some(_) | None => None,
    }
}

#[cfg(test)]
mod tests;

pub mod calls;
pub mod backdrop;
pub mod viewports;
