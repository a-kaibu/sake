//! IDirect3DDevice の実行バッファ (guest/d3d1exec.golden)。
//!
//! バッファの中の命令の並びを読み、描く順の仕事に直す。画面の座標の頂点 (D3DTLVERTEX) を写す PROCESSVERTICES と、三角形・線・点と、
//! 描画の状態を扱う。ほかの命令と形は実機の答えを測っていないので、呼び手は [`Refusal`] で実行を止める。

/// D3DTLVERTEX の大きさ。
pub const VERTEX: usize = 32;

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
        /// 描く順に並べた D3DTLVERTEX。
        bytes: Vec<u8>,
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

/// 命令の並び `stream` を、源の頂点 `source` (D3DTLVERTEX の並び) と作る頂点の数 `count` で読む。
/// # Errors
///
/// EXIT の前に尽きる、扱わない命令や形、頂点の範囲の外を指すとき [`Refusal`]。
pub fn run(stream: &[u8], source: &[u8], count: u16) -> Result<Run, Refusal> {
    let mut made = Made { source, slots: vec![None; usize::from(count)], places: Vec::new() };
    let mut steps = Vec::new();
    let mut at = 0usize;
    loop {
        let [opcode, size] = half(stream, at)?.to_le_bytes();
        let records = half(stream, at.saturating_add(2))?;
        at = at.saturating_add(4);
        let expected = match opcode {
            POINT | LINE => 4,
            TRIANGLE | STATE_RENDER => 8,
            PROCESS_VERTICES => 16,
            EXIT => return Ok(Run { steps, made: made.places }),
            other => return Err(Refusal::Opcode(other)),
        };
        if size != expected {
            return Err(Refusal::Form);
        }
        let mut drawn = Vec::new();
        for _ in 0..records {
            match opcode {
                POINT => {
                    let number = half(stream, at)?;
                    let first = usize::from(half(stream, at.saturating_add(2))?);
                    for offset in 0..usize::from(number) {
                        made.put(first.saturating_add(offset), &mut drawn)?;
                    }
                }
                LINE => {
                    for offset in [0, 2] {
                        made.put(usize::from(half(stream, at.saturating_add(offset))?), &mut drawn)?;
                    }
                }
                TRIANGLE => {
                    if half(stream, at.saturating_add(6))? != ALL_EDGES {
                        return Err(Refusal::Form);
                    }
                    for offset in [0, 2, 4] {
                        made.put(usize::from(half(stream, at.saturating_add(offset))?), &mut drawn)?;
                    }
                }
                STATE_RENDER => steps.push(Step::State(word(stream, at)?, word(stream, at.saturating_add(4))?)),
                _ => {
                    if word(stream, at)? != COPY {
                        return Err(Refusal::Form);
                    }
                    made.copy(half(stream, at.saturating_add(4))?, half(stream, at.saturating_add(6))?, word(stream, at.saturating_add(8))?)?;
                }
            }
            at = at.saturating_add(usize::from(size));
        }
        let kind = match opcode {
            POINT => 1,
            LINE => 2,
            TRIANGLE => 4,
            _ => continue,
        };
        if !drawn.is_empty() {
            steps.push(Step::Draw { kind, bytes: drawn });
        }
    }
}

#[cfg(test)]
mod tests;
