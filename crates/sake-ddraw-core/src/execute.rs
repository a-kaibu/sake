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

/// 命令の番号 (D3DOPCODE)。
const POINT: u8 = 1;
const LINE: u8 = 2;
const TRIANGLE: u8 = 3;
const MATRIX_LOAD: u8 = 4;
const MATRIX_MULTIPLY: u8 = 5;
const STATE_TRANSFORM: u8 = 6;
const STATE_LIGHT: u8 = 7;
const STATE_RENDER: u8 = 8;
const PROCESS_VERTICES: u8 = 9;
const EXIT: u8 = 11;
const BRANCH_FORWARD: u8 = 12;
const SET_STATUS: u8 = 14;
/// 三角形の三辺を全て描く (D3DTRIFLAG_EDGEENABLETRIANGLE)。
const ALL_EDGES: u16 = 0x700;
/// PROCESSVERTICES の dwFlags の「範囲も更新する」(D3DPROCESSVERTICES_UPDATEEXTENTS)。
const UPDATE_EXTENTS: u32 = 8;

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

fn byte(bytes: &[u8], at: usize) -> Result<u8, Refusal> {
    bytes.get(at).copied().ok_or(Refusal::Truncated)
}

fn half(bytes: &[u8], at: usize) -> Result<u16, Refusal> {
    bytes.get(at..).and_then(|rest| rest.first_chunk()).map(|chunk| u16::from_le_bytes(*chunk)).ok_or(Refusal::Truncated)
}

fn word(bytes: &[u8], at: usize) -> Result<u32, Refusal> {
    bytes.get(at..).and_then(|rest| rest.first_chunk()).map(|chunk| u32::from_le_bytes(*chunk)).ok_or(Refusal::Truncated)
}

/// 扱う命令の記録の大きさ。
const fn record_size(opcode: u8) -> Result<u8, Refusal> {
    match opcode {
        POINT | LINE => Ok(4),
        TRIANGLE | MATRIX_LOAD | STATE_TRANSFORM | STATE_LIGHT | STATE_RENDER => Ok(8),
        MATRIX_MULTIPLY => Ok(12),
        PROCESS_VERTICES | BRANCH_FORWARD => Ok(16),
        SET_STATUS => Ok(24),
        other => Err(Refusal::Opcode(other)),
    }
}

/// 記録の並び。`at` は一つ目の記録の位置。
#[derive(Clone, Copy)]
struct Records<'a> {
    stream: &'a [u8],
    at: usize,
    size: usize,
    count: u16,
}

impl Records<'_> {
    /// 記録ごとに、先頭の位置を `read` に渡して集める。
    fn each<T>(self, mut read: impl FnMut(&[u8], usize) -> Result<T, Refusal>) -> Result<Vec<T>, Refusal> {
        let mut out = Vec::new();
        for index in 0..usize::from(self.count) {
            out.push(read(self.stream, self.at.saturating_add(index.saturating_mul(self.size)))?);
        }
        Ok(out)
    }

    /// 記録が一つだけの命令。複数の記録の答えは測っていない。
    fn only<T>(self, read: impl FnOnce(&[u8], usize) -> Result<T, Refusal>) -> Result<T, Refusal> {
        if self.count == 1 { read(self.stream, self.at) } else { Err(Refusal::Form) }
    }

    /// 二語の記録の列。
    fn pairs(self) -> Result<Vec<(u32, u32)>, Refusal> {
        self.each(|stream, at| Ok((word(stream, at)?, word(stream, at.saturating_add(4))?)))
    }
}

fn drawing(opcode: u8, records: Records<'_>) -> Result<Op, Refusal> {
    let mut partial = false;
    let lists = records.each(|stream, at| {
        let field = |offset: usize| half(stream, at.saturating_add(offset));
        Ok(match opcode {
            POINT => {
                let (number, first) = (field(0)?, field(2)?);
                (0..number).map(|offset| first.saturating_add(offset)).collect()
            }
            LINE => vec![field(0)?, field(2)?],
            _ => {
                partial |= field(6)? != ALL_EDGES;
                vec![field(0)?, field(2)?, field(4)?]
            }
        })
    })?;
    let kind = match opcode {
        POINT => 1,
        LINE => 2,
        _ => 4,
    };
    Ok(Op::Draw { kind, indices: lists.into_iter().flatten().collect::<Vec<u16>>(), partial })
}

fn process(stream: &[u8], at: usize) -> Result<Process, Refusal> {
    let making = match word(stream, at)? {
        2 => Making::Copy,
        flags => match flags & !UPDATE_EXTENTS {
            0 => Making::TransformLight,
            1 => Making::Transform,
            _ => return Err(Refusal::Form),
        },
    };
    Ok(Process { making, start: half(stream, at.saturating_add(4))?, dest: half(stream, at.saturating_add(6))?, count: word(stream, at.saturating_add(8))? })
}

fn status(stream: &[u8], at: usize) -> Result<Status, Refusal> {
    let field = |offset: usize| word(stream, at.saturating_add(offset));
    let extent = [field(8)?, field(12)?, field(16)?, field(20)?].map(u32::cast_signed);
    Ok(Status { flags: field(0)?, status: field(4)?, extent })
}

fn branch(stream: &[u8], at: usize) -> Result<Branch, Refusal> {
    let field = |offset: usize| word(stream, at.saturating_add(offset));
    Ok(Branch { mask: field(0)?, value: field(4)?, negate: field(8)? != 0, offset: field(12)? })
}

/// 命令の並び `stream` の `at` から始まる命令一つと、次の命令の位置。
///
/// # Errors
///
/// バイトが尽きるか、扱わない命令や形なら [`Refusal`]。
pub fn decode(stream: &[u8], at: usize) -> Result<(Op, usize), Refusal> {
    let opcode = byte(stream, at)?;
    let size = byte(stream, at.saturating_add(1))?;
    let count = half(stream, at.saturating_add(2))?;
    let first = at.saturating_add(4);
    if opcode == EXIT {
        return Ok((Op::Exit, first));
    }
    if size != record_size(opcode)? {
        return Err(Refusal::Form);
    }
    let records = Records { stream, at: first, size: usize::from(size), count };
    let op = match opcode {
        POINT | LINE | TRIANGLE => drawing(opcode, records)?,
        MATRIX_LOAD => records.only(|stream, at| Ok(Op::Load(word(stream, at)?, word(stream, at.saturating_add(4))?)))?,
        MATRIX_MULTIPLY => records.only(|stream, at| Ok(Op::Multiply(word(stream, at)?, word(stream, at.saturating_add(4))?, word(stream, at.saturating_add(8))?)))?,
        STATE_TRANSFORM => Op::Transforms(records.pairs()?),
        STATE_LIGHT => Op::Lights(records.pairs()?),
        STATE_RENDER => Op::States(records.pairs()?),
        PROCESS_VERTICES => Op::Process(records.each(process)?),
        BRANCH_FORWARD => Op::Branch(records.only(branch)?),
        _ => Op::Status(records.only(status)?),
    };
    Ok((op, first.saturating_add(usize::from(size).saturating_mul(usize::from(count)))))
}

pub mod calls;
pub mod slots;
#[cfg(test)]
mod tests;
