//! 命令の並びのバイトを命令に読む。

use super::{Branch, Making, Op, Process, Refusal, Status};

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
const TEXTURE_LOAD: u8 = 10;
const EXIT: u8 = 11;
const BRANCH_FORWARD: u8 = 12;
const SET_STATUS: u8 = 14;
/// 三角形の三辺を全て描く (D3DTRIFLAG_EDGEENABLETRIANGLE)。
const ALL_EDGES: u16 = 0x700;
/// PROCESSVERTICES の dwFlags の「範囲も更新する」(D3DPROCESSVERTICES_UPDATEEXTENTS)。
const UPDATE_EXTENTS: u32 = 8;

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
        TRIANGLE | MATRIX_LOAD | TEXTURE_LOAD | STATE_TRANSFORM | STATE_LIGHT | STATE_RENDER => Ok(8),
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
        TEXTURE_LOAD => Op::TextureLoads(records.pairs()?),
        STATE_TRANSFORM => Op::Transforms(records.pairs()?),
        STATE_LIGHT => Op::Lights(records.pairs()?),
        STATE_RENDER => Op::States(records.pairs()?),
        PROCESS_VERTICES => Op::Process(records.each(process)?),
        BRANCH_FORWARD => Op::Branch(records.only(branch)?),
        _ => Op::Status(records.only(status)?),
    };
    Ok((op, first.saturating_add(usize::from(size).saturating_mul(usize::from(count)))))
}
