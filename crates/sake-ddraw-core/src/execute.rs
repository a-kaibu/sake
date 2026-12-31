//! IDirect3DDevice の実行バッファ (guest/d3d1exec.golden)。
//!
//! バッファの中の命令の並びを読み、描く順の仕事に直す。画面の座標の頂点 (D3DTLVERTEX) を写す PROCESSVERTICES と、三角形・線・点と、
//! 描画の状態を扱う。ほかの命令と形は実機の答えを測っていないので、呼び手は [`Refusal`] で実行を止める。

use sake_num::{Absent, OrAbsent as _};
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
const STATE_RENDER: u8 = 8;
const PROCESS_VERTICES: u8 = 9;
const EXIT: u8 = 11;
/// 頂点を作り直さずに写す (D3DPROCESSVERTICES_COPY)。
const COPY: u32 = 2;
/// 三角形の三辺を全て描く (D3DTRIFLAG_EDGEENABLETRIANGLE)。
const ALL_EDGES: u16 = 0x700;
/// D3DRENDERSTATE_FILLMODE。
const FILL_MODE: u32 = 8;

/// 読めないか、実機の答えを測っていない実行バッファ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// EXIT の前にバイトが尽きた。
    Truncated,
    /// 扱わない命令の番号。
    Opcode(u8),
    /// 命令の大きさや旗が、測った形と違う。
    Form,
    /// 頂点の範囲の外か、写していない頂点を指した。
    Vertex,
}

/// 命令の並びを描く順に直した仕事。
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// 描画の状態を置く (番号, 値)。
    State(u32, u32),
    /// 頂点を並べて描く。`kind` は D3DPRIMITIVETYPE (点の列 1・線の列 2・三角形の列 4)。
    Draw {
        /// 図形の種類。
        kind: u32,
        /// 命令の並びの始めからの、最初の記録の位置。
        offset: u32,
        /// 描く順に並べた D3DTLVERTEX。
        bytes: Vec<u8>,
        /// 三辺の全てを描く旗でない三角形がある。塗りの画素は旗に依らない (guest/d3d1tri.golden)。
        partial: bool,
    },
}

/// 実行した結果。
#[derive(Debug, PartialEq, Eq)]
pub struct Run {
    /// 描く順の仕事。
    pub steps: Vec<Step>,
    /// PROCESSVERTICES で作った頂点の画面の位置 (x, y の float のビット)。
    pub made: Vec<[u32; 2]>,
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

/// 作った頂点の列。
struct Made<'a> {
    source: &'a [u8],
    slots: Vec<Option<[u8; VERTEX]>>,
    places: Vec<[u32; 2]>,
}

impl Made<'_> {
    /// 源の `start` 番目から `count` 個を `dest` 番目へ写す。
    fn copy(&mut self, start: u16, dest: u16, count: u32) -> Result<(), Refusal> {
        let mut from = usize::from(start);
        let mut to = usize::from(dest);
        for _ in 0..count {
            let at = from.checked_mul(VERTEX).ok_or(Refusal::Vertex)?;
            let chunk: [u8; VERTEX] = self.source.get(at..).and_then(|rest| rest.first_chunk()).copied().ok_or(Refusal::Vertex)?;
            *self.slots.get_mut(to).ok_or(Refusal::Vertex)? = Some(chunk);
            self.places.push([word(&chunk, 0)?, word(&chunk, 4)?]);
            from = from.saturating_add(1);
            to = to.saturating_add(1);
        }
        Ok(())
    }

    /// 頂点 `index` を描く並び `bytes` に足す。
    fn put(&self, index: usize, bytes: &mut Vec<u8>) -> Result<(), Refusal> {
        let chunk = self.slots.get(index).and_then(Option::as_ref).ok_or(Refusal::Vertex)?;
        bytes.extend_from_slice(chunk);
        Ok(())
    }
}

/// `at` から始まる記録一つを読む。描く命令の頂点は `drawn` に、状態は `steps` に足す。
fn record(made: &mut Made<'_>, (opcode, stream): (u8, &[u8]), at: usize, (steps, drawn, partial): (&mut Vec<Step>, &mut Vec<u8>, &mut bool)) -> Result<(), Refusal> {
    let field = |offset: usize| half(stream, at.saturating_add(offset));
    match opcode {
        POINT => {
            let number = field(0)?;
            let first = usize::from(field(2)?);
            for offset in 0..usize::from(number) {
                made.put(first.saturating_add(offset), drawn)?;
            }
            Ok(())
        }
        LINE => {
            made.put(usize::from(field(0)?), drawn)?;
            made.put(usize::from(field(2)?), drawn)
        }
        TRIANGLE => {
            *partial |= field(6)? != ALL_EDGES;
            made.put(usize::from(field(0)?), drawn)?;
            made.put(usize::from(field(2)?), drawn)?;
            made.put(usize::from(field(4)?), drawn)
        }
        STATE_RENDER => {
            steps.push(Step::State(word(stream, at)?, word(stream, at.saturating_add(4))?));
            Ok(())
        }
        _ => {
            if word(stream, at)? != COPY {
                return Err(Refusal::Form);
            }
            made.copy(field(4)?, field(6)?, word(stream, at.saturating_add(8))?)
        }
    }
}

/// 扱う命令の記録の大きさ。
const fn record_size(opcode: u8) -> Result<u8, Refusal> {
    match opcode {
        POINT | LINE => Ok(4),
        TRIANGLE | STATE_RENDER => Ok(8),
        PROCESS_VERTICES => Ok(16),
        other => Err(Refusal::Opcode(other)),
    }
}

/// 命令の並び `stream` を、源の頂点 `source` (D3DTLVERTEX の並び) と作る頂点の数 `count` で読む。
/// # Errors
///
/// EXIT の前に尽きる、扱わない命令や形、頂点の範囲の外を指すとき [`Refusal`]。
pub fn run(stream: &[u8], source: &[u8], count: u16) -> Result<Run, Refusal> {
    let mut made = Made { source, slots: vec![None; usize::from(count)], places: Vec::new() };
    let mut steps = Vec::new();
    let mut at = 0usize;
    // 最初に頂点を作った時の、仕事の数。
    let mut built = None;
    loop {
        let opcode = byte(stream, at)?;
        let size = byte(stream, at.saturating_add(1))?;
        let records = half(stream, at.saturating_add(2))?;
        at = at.saturating_add(4);
        if opcode == EXIT {
            break;
        }
        if size != record_size(opcode)? {
            return Err(Refusal::Form);
        }
        if opcode == PROCESS_VERTICES {
            built.get_or_insert(steps.len());
        }
        let mut drawn = Vec::new();
        let mut partial = false;
        let first = u32::clamped(at);
        for _ in 0..records {
            record(&mut made, (opcode, stream), at, (&mut steps, &mut drawn, &mut partial))?;
            at = at.saturating_add(usize::from(size));
        }
        if !drawn.is_empty() {
            let kind = match opcode {
                POINT => 1,
                LINE => 2,
                _ => 4,
            };
            steps.push(Step::Draw { kind, offset: first, bytes: drawn, partial });
        }
    }
    Ok(Run { steps: deferred(steps, built.absent(Absent::Unset, 0)), made: made.places })
}

/// 頂点を作る命令より前 (`built` 番目より前) の塗り方は、この実行の描画には効かず、次の実行から効く (guest/d3d1tri.golden の order)。
/// 後で塗り方を置き直していれば、そちらが残る。
fn deferred(mut steps: Vec<Step>, built: usize) -> Vec<Step> {
    let fill = |step: &Step| matches!(step, Step::State(FILL_MODE, _));
    let replaced = steps.iter().skip(built).any(fill);
    let mut kept = None;
    let mut at = 0usize;
    let mut left = built;
    while at < left {
        if steps.get(at).is_some_and(fill) {
            kept = Some(steps.remove(at));
            left = left.saturating_sub(1);
        } else {
            at = at.saturating_add(1);
        }
    }
    steps.extend(kept.filter(|_| !replaced));
    steps
}

pub mod calls;
#[cfg(test)]
mod tests;
