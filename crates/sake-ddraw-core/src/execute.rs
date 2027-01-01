//! IDirect3DDevice の実行バッファ (guest/d3d1exec.golden)。
//!
//! バッファの中の命令の並びを一つずつ読む ([`decode`])。実行の順と装置の状態の変化は呼び手 (`draw::execute`) が持つ。
//! 測っていない命令と形は、呼び手が [`Refusal`] で実行を止める。

use sake_num::Clamped;

/// D3DTLVERTEX の大きさ。
pub const VERTEX: usize = 32;

/// SetExecuteData の欄のうち、描く仕事の読むもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Data {
    /// 源の頂点の始まるバイト。
    pub vertex_offset: u32,
    /// 作る頂点の数。
    pub vertex_count: u32,
    /// 命令の始まるバイト。
    pub instruction_offset: u32,
    /// 命令のバイト数。
    pub instruction_length: u32,
}

/// 実行バッファの中の、[`run`] の読む部分。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts<'bytes> {
    /// 命令の並び。
    pub stream: &'bytes [u8],
    /// 源の頂点から後の全部。
    pub source: &'bytes [u8],
    /// 作る頂点の数。
    pub count: u16,
}

impl Data {
    /// バッファ `bytes` の中の部分。
    ///
    /// # 契約
    /// - 拒む: 命令か源の頂点の始まりがバッファの外か、頂点の数が 65535 を超えれば `None` @test(sake_ddraw_core::execute::tests::parts_stay_inside)
    /// - 後: 命令の並びは指定のバイト数 @test(sake_ddraw_core::execute::tests::parts_stay_inside)
    #[must_use]
    pub fn parts(self, bytes: &[u8]) -> Option<Parts<'_>> {
        let at = usize::clamped(self.instruction_offset);
        let stream = bytes.get(at..at.saturating_add(usize::clamped(self.instruction_length)))?;
        let source = bytes.get(usize::clamped(self.vertex_offset)..)?;
        let count = u16::try_from(self.vertex_count).ok()?;
        Some(Parts { stream, source, count })
    }
}

/// D3DTLVERTEX の並び `bytes` の頂点の数。
///
/// # 契約
/// - 後: 余りのバイトは数えない @test(sake_ddraw_core::execute::tests::vertices_are_counted_whole)
#[must_use]
pub fn vertex_count(bytes: &[u8]) -> u32 {
    u32::clamped(bytes.len() / VERTEX)
}

/// 読めないか、実機の答えを測っていない実行バッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// EXIT の前にバイトが尽きた。
    Truncated,
    /// 扱わない命令の番号。
    Opcode(u8),
    /// 命令の大きさや旗が、測った形と違う。
    Form,
    /// 頂点の範囲の外か、作っていない頂点を指した。
    Vertex,
}

/// PROCESSVERTICES が頂点を作る方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Making {
    /// 源の D3DTLVERTEX をそのまま写す (D3DPROCESSVERTICES_COPY)。
    Copy,
    /// 源の D3DLVERTEX を変換する (D3DPROCESSVERTICES_TRANSFORM)。
    Transform,
    /// 源の D3DVERTEX を変換して光を当てる (D3DPROCESSVERTICES_TRANSFORMLIGHT)。
    TransformLight,
}

/// PROCESSVERTICES の記録一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Process {
    /// 作り方。
    pub making: Making,
    /// 源の何番目の頂点から読むか。
    pub start: u16,
    /// 何番目の頂点へ作るか。
    pub dest: u16,
    /// 作る数。
    pub count: u32,
}

/// SETSTATUS の記録 (D3DSTATUS)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    /// 置くもの (D3DSETSTATUS_STATUS 1、D3DSETSTATUS_EXTENTS 2)。
    pub flags: u32,
    /// dwStatus。
    pub status: u32,
    /// drExtent の x1・y1・x2・y2。
    pub extent: [i32; 4],
}

/// BRANCHFORWARD の記録 (D3DBRANCH)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch {
    /// 状態の語の見るビット。
    pub mask: u32,
    /// 比べる値。
    pub value: u32,
    /// 比べた結果を裏返す。
    pub negate: bool,
    /// 飛び先の、命令の始まりからのバイト数。0 は実行の終わり。
    pub offset: u32,
}

impl Branch {
    /// 状態の語 `status` で飛ぶか (guest/d3d1xf.golden の branch)。
    ///
    /// # 契約
    /// - 後: 見るビットが値と同じかを、`negate` で裏返した答え @test(sake_ddraw_core::execute::tests::a_branch_compares_the_masked_status)
    #[must_use]
    pub const fn taken(self, status: u32) -> bool {
        (status & self.mask == self.value) != self.negate
    }
}

/// 命令一つ。
#[derive(Debug, PartialEq, Eq)]
pub enum Op {
    /// 頂点を並べて描く。`kind` は D3DPRIMITIVETYPE (点の列 1・線の列 2・三角形の列 4)。
    Draw {
        /// 図形の種類。
        kind: u32,
        /// 描く順の頂点の番号。
        indices: Vec<u16>,
        /// 三辺の全てを描く旗でない三角形がある。塗りの画素は旗に依らない (guest/d3d1tri.golden)。
        partial: bool,
    },
    /// MATRIXLOAD の (行き先, 源)。
    Load(u32, u32),
    /// MATRIXMULTIPLY の (行き先, 左, 右)。行ベクトルの順で、左を先に掛ける。
    Multiply(u32, u32, u32),
    /// TEXTURELOAD の (行き先のテクスチャの番号, 源のテクスチャの番号) の列。
    TextureLoads(Vec<(u32, u32)>),
    /// STATETRANSFORM の (D3DTRANSFORMSTATETYPE, 行列の番号) の列。
    Transforms(Vec<(u32, u32)>),
    /// STATELIGHT の (D3DLIGHTSTATETYPE, 値) の列。
    Lights(Vec<(u32, u32)>),
    /// 描画の状態を置く (番号, 値) の列。
    States(Vec<(u32, u32)>),
    /// PROCESSVERTICES の列。
    Process(Vec<Process>),
    /// SETSTATUS。
    Status(Status),
    /// BRANCHFORWARD。
    Branch(Branch),
    /// EXIT。
    Exit,
}

pub use reading::decode;

pub mod calls;
mod reading;
pub mod slots;
#[cfg(test)]
mod tests;
