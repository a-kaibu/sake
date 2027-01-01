//! 一つの像の巻き戻しの表。

use crate::compact::{self, Malformed};
use crate::dwarf::{Described, Section, Sought};
use crate::step::{Function, stepped};
use crate::Registers;

/// 符号の種類と、DWARF の種類の FDE の位置。
const MODE: u32 = 0x0F00_0000;
const DWARF: u32 = 0x0400_0000;
const OFFSET: u32 = 0x00FF_FFFF;

/// 関数や表の番地の指し方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Personality {
    /// その番地。
    At(u64),
    /// その番地の語の指す先 (GOT の枠)。
    Through(u64),
}

/// 一つの像の表。
#[derive(Clone, Copy, Debug)]
pub struct Tables<'a> {
    /// 像の始め (Mach-O の頭) の番地。
    pub base: u64,
    /// `__unwind_info` の中身。無ければ空。
    pub unwind_info: &'a [u8],
    /// `__eh_frame`。無ければ中身は空。
    pub eh_frame: Section<'a>,
}

/// 番地を含む関数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Frame {
    /// 関数の始まりの番地。
    pub start: u64,
    /// LSDA の番地。無ければ `None`。
    pub lsda: Option<Personality>,
    /// personality。無ければ `None`。
    pub personality: Option<Personality>,
    how: How,
}

/// 戻り方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum How {
    Compact(u32),
    Dwarf(Sought),
}

impl<'a> Tables<'a> {
    /// `pc` を含む関数。どの表にも無ければ `None`。
    ///
    /// # 契約
    /// - 拒む: 壊れた表は `Malformed`
    /// - 後: compact unwind の表を先に引き、DWARF の種類と表の外は `__eh_frame` を引く @test(frames_are_found_in_either_table)
    pub fn frame(&self, pc: u64) -> Result<Option<Frame>, Malformed> {
        let offset = pc.checked_sub(self.base).and_then(|offset| u32::try_from(offset).ok());
        let entry = match offset {
            Some(offset) if !self.unwind_info.is_empty() => compact::find(self.unwind_info, offset)?,
            _ => None,
        };
        let at = |offset: u32| self.base.wrapping_add(u64::from(offset));
        let Some(entry) = entry.filter(|entry| entry.encoding & MODE != 0) else {
            if self.eh_frame.data.is_empty() {
                return Ok(None);
            }
            return self.described(Sought::Address(pc));
        };
        if entry.encoding & MODE == DWARF {
            return self.described(Sought::Offset(entry.encoding & OFFSET));
        }
        let lsda = match entry.lsda {
            Some(lsda) => Some(Personality::At(at(lsda))),
            None => None,
        };
        let personality = match entry.personality {
            Some(slot) => Some(Personality::Through(at(slot))),
            None => None,
        };
        Ok(Some(Frame { start: at(entry.start), lsda, personality, how: How::Compact(entry.encoding) }))
    }

    fn described(&self, sought: Sought) -> Result<Option<Frame>, Malformed> {
        Ok(self.eh_frame.find(sought)?.map(|found: Described<'a>| Frame {
            start: found.start(),
            lsda: found.lsda(),
            personality: found.personality(),
            how: How::Dwarf(sought),
        }))
    }

    /// `frame` の中の番地 `pc` に居るレジスタ `registers` の、呼んだ側のレジスタ。
    ///
    /// # 契約
    /// - 拒む: 形に合わない表と読めない番地は `None`
    /// - 後: 呼んだ側のレジスタ。命令の番地が 0 なら積み重ねの始まり @test(frames_are_found_in_either_table)
    pub fn caller<R: FnMut(u64) -> Option<u64>>(&self, frame: &Frame, pc: u64, registers: &Registers, read: R) -> Option<Registers> {
        match frame.how {
            How::Compact(encoding) => stepped(Function { encoding, start: frame.start }, registers, read),
            How::Dwarf(sought) => self.eh_frame.find(sought).ok()??.stepped(pc, registers, read),
        }
    }
}

#[cfg(test)]
mod tests;
