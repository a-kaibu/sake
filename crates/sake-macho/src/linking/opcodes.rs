//! 古い形の書き換えの表 (`LC_DYLD_INFO`): 番地を進めながら書き換える所を述べる命令の列。形は `<mach-o/loader.h>`。
//!
//! 遅い束縛 (`lazy_bind`) の所も、始める前に全て書く。dyld が後で書くのと同じ値で、libSystem の名前は必ずある。

use sake_ordered::BTreeMap;

use super::{Fixup, Import, Segment, Source, Unlinkable, Value, piece, source, text};
use crate::bytes::{long, word};

/// 命令の上の四ビットと下の四ビット。
const OPCODE: u8 = 0xF0;
const IMMEDIATE: u8 = 0x0F;
/// 書き換えは 8 バイトの番地だけ (`REBASE_TYPE_POINTER`・`BIND_TYPE_POINTER`)。
const POINTER: u8 = 1;
/// 番地の大きさ。
const WORD: u64 = 8;

/// 命令の列の読み口。
struct Stream<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Stream<'a> {
    fn byte(&mut self) -> Option<u8> {
        let byte = *self.bytes.get(self.at)?;
        self.at = self.at.checked_add(1)?;
        Some(byte)
    }

    /// 符号の無い LEB128。64 ビットに収まらなければ `None`。
    fn uleb(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        let mut shift = 0_u32;
        loop {
            let byte = self.byte()?;
            let low = u64::from(byte & 0x7F);
            let placed = low.checked_shl(shift)?;
            if placed.checked_shr(shift)? != low {
                return None;
            }
            value |= placed;
            if byte < 0x80 {
                return Some(value);
            }
            shift = shift.checked_add(7)?;
        }
    }

    /// 符号の有る LEB128 (2^64 で回る値として返す)。
    fn sleb(&mut self) -> Option<u64> {
        let mut value = 0_u64;
        let mut shift = 0_u32;
        loop {
            let byte = self.byte()?;
            value |= u64::from(byte & 0x7F).checked_shl(shift)?;
            shift = shift.checked_add(7)?;
            if byte < 0x80 {
                // 一番上の四ビット目が立てば負
                if byte & 0x40 != 0 && shift < 64 {
                    value |= u64::MAX.checked_shl(shift)?;
                }
                return Some(value);
            }
        }
    }

    /// 0 で終わる名前。
    fn name(&mut self) -> Option<&'a [u8]> {
        let name = text(self.bytes, self.at)?;
        self.at = self.at.checked_add(name.len())?.checked_add(1)?;
        Some(name)
    }
}

/// 書く所: セグメントと、その始まりからの位置。
#[derive(Clone, Copy, Default)]
struct Cursor {
    segment: usize,
    offset: u64,
}

/// 読みながら集めたもの。
struct Reading<'a, 's> {
    program: &'a [u8],
    segments: &'s [Segment],
    /// 書き換えの数の上限 (壊れた表が終わらないのを止める)。
    most: usize,
    imports: Vec<Import<'a>>,
    known: BTreeMap<(&'a [u8], u64, bool), usize>,
    fixups: Vec<Fixup>,
}

impl<'a> Reading<'a, '_> {
    /// `cursor` の 8 バイトの番地 (ずらす前) と、そのセグメント。
    fn place(&self, cursor: Cursor) -> Option<(u64, Segment)> {
        let segment = *self.segments.get(cursor.segment)?;
        if cursor.offset.checked_add(WORD)? > segment.size {
            return None;
        }
        Some((segment.address.checked_add(cursor.offset)?, segment))
    }

    fn push(&mut self, at: u64, value: Value) -> Option<()> {
        if self.fixups.len() >= self.most {
            return None;
        }
        self.fixups.push(Fixup { at, value });
        Some(())
    }

    /// 番地を書き直す: ファイルに書かれた値を、置いた所へずらす。
    fn rebase(&mut self, cursor: Cursor) -> Option<()> {
        let (at, segment) = self.place(cursor)?;
        let bytes = piece(self.program, segment.offset, segment.bytes)?;
        let written = usize::try_from(cursor.offset).ok().and_then(|at| long(bytes, at))?;
        self.push(at, Value::Rebase(written))
    }

    fn bind(&mut self, cursor: Cursor, import: Import<'a>, ordinal: u64, addend: u64) -> Option<()> {
        let (at, _) = self.place(cursor)?;
        let number = self.imports.len();
        let number = *self.known.entry((import.name, ordinal, import.weak)).or_insert(number);
        if number == self.imports.len() {
            self.imports.push(import);
        }
        self.push(at, Value::Bind { import: number, addend })
    }

    /// 番地を直す表を読む。
    fn rebases(&mut self, stream: &mut Stream<'_>) -> Option<()> {
        let mut cursor = Cursor::default();
        while let Some(byte) = stream.byte() {
            let immediate = byte & IMMEDIATE;
            let (times, skip) = match byte & OPCODE {
                0x00 => return Some(()),
                0x10 if immediate == POINTER => continue,
                0x20 => {
                    cursor = Cursor { segment: usize::from(immediate), offset: stream.uleb()? };
                    continue;
                }
                0x30 => {
                    cursor.offset = cursor.offset.wrapping_add(stream.uleb()?);
                    continue;
                }
                0x40 => {
                    cursor.offset = cursor.offset.wrapping_add(u64::from(immediate).wrapping_mul(WORD));
                    continue;
                }
                0x50 => (u64::from(immediate), 0),
                0x60 => (stream.uleb()?, 0),
                0x70 => (1, stream.uleb()?),
                0x80 => (stream.uleb()?, stream.uleb()?),
                _ => return None,
            };
            for _ in 0..times {
                self.rebase(cursor)?;
                cursor.offset = cursor.offset.wrapping_add(WORD).wrapping_add(skip);
            }
        }
        Some(())
    }

    /// 名前を束ねる表を読む。遅い束縛の表は、一件ごとに「終わり」の命令で区切られるので、`lazy` ならそこで終わらない。
    fn binds(&mut self, mut stream: Stream<'a>, libraries: usize, lazy: bool) -> Option<()> {
        let mut cursor = Cursor::default();
        let (mut ordinal, mut name, mut weak, mut addend) = (0_u64, None, false, 0_u64);
        let mut from = source(0, 8, libraries)?;
        while let Some(byte) = stream.byte() {
            let immediate = byte & IMMEDIATE;
            let (times, skip) = match byte & OPCODE {
                0x00 if lazy => continue,
                0x00 => return Some(()),
                operation @ (0x10 | 0x20) => {
                    ordinal = if operation == 0x10 { u64::from(immediate) } else { stream.uleb()? };
                    from = match usize::try_from(ordinal).ok()? {
                        0 => Source::Itself,
                        number => Source::Library(number.checked_sub(1).filter(|at| *at < libraries)?),
                    };
                    continue;
                }
                0x30 => {
                    // 0 は自身、他は負の番号 (-1 は実行ファイル、-2 は全部、-3 は弱い定義)
                    (ordinal, from) = match immediate {
                        0 => (0, Source::Itself),
                        0xF => (u64::MAX, Source::Executable),
                        0xE => (u64::MAX - 1, Source::Flat),
                        0xD => (u64::MAX - 2, Source::Weak),
                        _ => return None,
                    };
                    continue;
                }
                0x40 => {
                    weak = immediate & 1 != 0;
                    name = Some(stream.name()?);
                    continue;
                }
                0x50 if immediate == POINTER => continue,
                0x60 => {
                    addend = stream.sleb()?;
                    continue;
                }
                0x70 => {
                    cursor = Cursor { segment: usize::from(immediate), offset: stream.uleb()? };
                    continue;
                }
                0x80 => {
                    cursor.offset = cursor.offset.wrapping_add(stream.uleb()?);
                    continue;
                }
                0x90 => (1, 0),
                0xA0 => (1, stream.uleb()?),
                0xB0 => (1, u64::from(immediate).wrapping_mul(WORD)),
                0xC0 => (stream.uleb()?, stream.uleb()?),
                _ => return None,
            };
            for _ in 0..times {
                self.bind(cursor, Import { source: from, weak, name: name? }, ordinal, addend)?;
                cursor.offset = cursor.offset.wrapping_add(WORD).wrapping_add(skip);
            }
        }
        Some(())
    }
}

/// 取り込む名前と、書き換える所。
pub(super) type Read<'a> = (Vec<Import<'a>>, Vec<Fixup>);

/// `LC_DYLD_INFO` の中身 `command` の指す表を読む。番地を直す所が先で、名前を束ねる所が後 (同じ所なら後が勝つ)。
pub(super) fn read<'a>(program: &'a [u8], command: &[u8], segments: &[Segment], libraries: usize) -> Result<Read<'a>, Unlinkable> {
    // 表の位置と大きさの組の、番地を直す・束ねる・弱い束縛・遅い束縛
    let table = |number: usize| {
        let at = number.checked_mul(8)?;
        let (start, size) = (word(command, at)?, word(command, at.checked_add(4)?)?);
        if size == 0 { Some(&[][..]) } else { piece(program, u64::from(start), u64::from(size)) }
    };
    let mut reading = Reading { program, segments, most: program.len() / 4, imports: Vec::new(), known: BTreeMap::new(), fixups: Vec::new() };
    let mut all = || {
        reading.rebases(&mut Stream { bytes: table(0)?, at: 0 })?;
        for (number, lazy) in [(1, false), (2, false), (3, true)] {
            reading.binds(Stream { bytes: table(number)?, at: 0 }, libraries, lazy)?;
        }
        Some(())
    };
    all().ok_or(Unlinkable::Chain)?;
    Ok((reading.imports, reading.fixups))
}

#[cfg(test)]
mod tests;
