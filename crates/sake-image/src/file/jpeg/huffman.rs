//! JPEG のハフマン符号。

use super::source::Source;
use super::{Block, Pass, put};
use crate::file::Fault;

/// 表を引くビット数。
const LOOK: u32 = 9;
/// 最も長い符号のビット数。
const LONGEST: u8 = 16;

/// 見出しの符号の表。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Table {
    /// 長さ 1 から 16 の符号の数。
    pub(super) counts: [u8; 16],
    /// 符号の順の値。
    pub(super) values: Vec<u8>,
}

/// 読むための表。
#[derive(Clone, Debug)]
struct Codes {
    /// 始まりの [`LOOK`] ビットの、符号の長さと値。長い符号は長さ 0。
    look: Vec<(u8, u8)>,
    /// 長さごとの、左に詰めた 16 ビットの終わり (その長さの最後の符号の次) と、最初の符号と、その値の番目。
    ends: [(u32, u32, usize); 16],
    values: Vec<u8>,
}

impl Codes {
    /// 見出しの表から作る。
    ///
    /// # 契約
    /// - 拒む: 長さに収まらない数の符号、全て 1 の符号、`largest` を超える値は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 長さの順に続く符号の表 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 表はどの値でも (拒む)
    #[flux_rs::spec(fn(&Table, u8) -> Result<Self, Fault>)]
    fn new(table: &Table, largest: u8) -> Result<Codes, Fault> {
        let mut look = vec![(0, 0); 1 << LOOK];
        let mut ends = [(0, 0, 0); 16];
        let (mut code, mut index) = (0_u32, 0_usize);
        let mut started = false;
        for ((length, &count), end) in (1..=LONGEST).zip(&table.counts).zip(&mut ends) {
            let first = code;
            let room = 1_u32.wrapping_shl(u32::from(length));
            for value in table.values.iter().skip(index).take(usize::from(count)) {
                if *value > largest {
                    return Err(Fault::Pixels);
                }
                if let Some(free) = LOOK.checked_sub(u32::from(length)) {
                    let start = usize::try_from(code.wrapping_shl(free)).map_err(|_| Fault::Pixels)?;
                    for slot in look.iter_mut().skip(start).take(1_usize.wrapping_shl(free)) {
                        *slot = (length, *value);
                    }
                }
                code = code.saturating_add(1);
            }
            started |= count > 0;
            if started && code >= room {
                return Err(Fault::Pixels);
            }
            *end = (code.wrapping_shl(u32::from(LONGEST.saturating_sub(length))), first, index);
            index = index.saturating_add(usize::from(count));
            code = code.wrapping_shl(1);
        }
        Ok(Codes { look, ends, values: table.values.clone() })
    }

    /// 符号の長さと値。`bits` は続くビットを左に詰めたもの。
    ///
    /// # 契約
    /// - 後: 表に無い符号は長さ 17 と値 0 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: ビットはどの値でも
    #[flux_rs::spec(fn(&Self, u64) -> (u32, u8))]
    fn find(&self, bits: u64) -> (u32, u8) {
        let [first, second, ..] = bits.to_be_bytes();
        let top = u16::from_be_bytes([first, second]);
        if let Some(&(length @ 1.., value)) = self.look.get(usize::from(top.wrapping_shr(u32::from(LONGEST).wrapping_sub(LOOK)))) {
            return (u32::from(length), value);
        }
        let top = u32::from(top);
        for (length, &(end, first, index)) in (1_u32..).zip(&self.ends) {
            if top < end {
                let code = top >> u32::from(LONGEST).wrapping_sub(length);
                let [low, high, ..] = code.wrapping_sub(first).to_le_bytes();
                let ahead = usize::from(u16::from_le_bytes([low, high]));
                return (length, self.values.get(index.saturating_add(ahead)).copied().unwrap_or(0));
            }
        }
        (17, 0)
    }
}

/// ハフマン符号の走査の読み手。
#[derive(Clone, Debug)]
pub(super) struct Huffman {
    /// 走査の部品ごとの直流と交流の表。
    tables: Vec<(Option<Codes>, Option<Codes>)>,
    /// 走査の部品ごとの、前の直流。
    last: Vec<i32>,
    /// 続けて空の区画の数。
    empty: u32,
    /// 残りのビット。左に詰め、足りないところは 0。
    bits: u64,
    count: u32,
    /// 区切りの中のデータが足りなくなった。
    pub(super) dry: bool,
}

impl Huffman {
    /// 走査の部品ごとの表から作る。
    ///
    /// # 契約
    /// - 拒む: 壊れた表は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 前の直流が 0 の、走査の初めの読み手 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: 表はどの値でも (拒む)
    #[flux_rs::spec(fn(&[(Option<&Table>, Option<&Table>)]) -> Result<Self, Fault>)]
    pub(super) fn new(parts: &[(Option<&Table>, Option<&Table>)]) -> Result<Huffman, Fault> {
        let mut tables = Vec::new();
        for (dc, ac) in parts {
            let dc = match dc {
                Some(table) => Some(Codes::new(table, 15)?),
                None => None,
            };
            let ac = match ac {
                Some(table) => Some(Codes::new(table, u8::MAX)?),
                None => None,
            };
            tables.push((dc, ac));
        }
        Ok(Huffman { last: vec![0; tables.len()], tables, empty: 0, bits: 0, count: 0, dry: false })
    }

    /// 区切りの後の初めの状態に戻す。
    ///
    /// # 契約
    /// - 後: 残りのビットと前の直流は無い。印に当たっていなければ、データが足りる @test(lost_restarts_are_found_again)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどれでも
    #[flux_rs::spec(fn(&mut Self, &Source))]
    pub(super) fn restart(&mut self, source: &Source<'_>) {
        self.last.fill(0);
        self.empty = 0;
        self.bits = 0;
        self.count = 0;
        if source.marker.is_none() {
            self.dry = false;
        }
    }

    /// 印に当たるまで、ビットを足す。
    ///
    /// # 契約
    /// - 後: 57 ビット以上か、印までの全て @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 残りはどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut Source))]
    fn fill(&mut self, source: &mut Source<'_>) {
        while self.count <= 56 {
            let Some(byte) = source.coded() else { return };
            self.bits |= u64::from(byte).wrapping_shl(56_u32.wrapping_sub(self.count));
            self.count = self.count.wrapping_add(8);
        }
    }

    /// 初めの `count` ビット (17 まで) を捨てる。
    ///
    /// # 契約
    /// - 後: 足りなければ 0 のビットを足し、足りなくなったと覚える @test(cut_jpegs_end_with_the_end_marker)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(&mut Self, u32))]
    const fn drop_bits(&mut self, count: u32) {
        if count > self.count {
            self.dry = true;
            self.count = 64;
        }
        self.bits = self.bits.wrapping_shl(count);
        self.count = self.count.wrapping_sub(count);
    }

    /// 次の `count` ビット (16 まで) の数。
    ///
    /// # 契約
    /// - 後: 大きい桁から読んだ数。0 ビットなら 0 @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut Source, u32) -> i32)]
    fn number(&mut self, source: &mut Source<'_>, count: u32) -> i32 {
        if count == 0 {
            return 0;
        }
        if self.count < count {
            self.fill(source);
        }
        let [low, high, ..] = self.bits.wrapping_shr(64_u32.wrapping_sub(count)).to_le_bytes();
        self.drop_bits(count);
        i32::from(u16::from_le_bytes([low, high]))
    }

    /// 次の `count` ビットの、符号のある値。
    ///
    /// # 契約
    /// - 後: 初めのビットが 0 なら負の値 @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 数はどの値でも
    #[flux_rs::spec(fn(&mut Self, &mut Source, u32) -> i32)]
    fn signed(&mut self, source: &mut Source<'_>, count: u32) -> i32 {
        let value = self.number(source, count);
        let whole = 1_i32.wrapping_shl(count);
        if count > 0 && value < whole >> 1 { value.wrapping_sub(whole).wrapping_add(1) } else { value }
    }

    /// 部品 `part` の次の符号の値。
    ///
    /// # 契約
    /// - 後: 表に無い符号は 0 @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 部品はどの番目でも (無ければ 0)
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, bool) -> u8)]
    fn code(&mut self, source: &mut Source<'_>, part: usize, dc: bool) -> u8 {
        if self.count < 17 {
            self.fill(source);
        }
        let table = self.tables.get(part).and_then(|(first, rest)| if dc { first.as_ref() } else { rest.as_ref() });
        let Some((length, value)) = table.map(|table| table.find(self.bits)) else { return 0 };
        self.drop_bits(length);
        value
    }

    /// 次の直流の値。
    ///
    /// # 契約
    /// - 後: 部品の前の値に、読んだ差を足した値 @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 部品はどの番目でも
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize) -> i32)]
    fn level(&mut self, source: &mut Source<'_>, part: usize) -> i32 {
        let size = self.code(source, part, true);
        let step = self.signed(source, u32::from(size));
        let Some(last) = self.last.get_mut(part) else { return step };
        *last = last.wrapping_add(step);
        *last
    }

    /// 一つの区画を読む。
    ///
    /// # 契約
    /// - 後: 段 `pass` の係数が区画に入る @test(jpegs_match_the_reference)
    /// - 変える: self, source, block
    ///
    /// 篩型で絞らない: 段の範囲は走査の見出しで確かめてある
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, Pass, &mut Block))]
    pub(super) fn block(&mut self, source: &mut Source<'_>, part: usize, pass: Pass, block: &mut Block) {
        match pass {
            Pass::Whole => {
                let level = self.level(source, part);
                put(block, 0, level);
                self.band(source, part, (1, 63, 0), block);
            }
            Pass::First { start: 0, low, .. } => {
                let level = self.level(source, part);
                put(block, 0, level.wrapping_shl(low));
            }
            Pass::First { start, end, low } => {
                if self.empty > 0 {
                    self.empty = self.empty.wrapping_sub(1);
                } else if let Some(run) = self.band(source, part, (start, end, low), block) {
                    self.empty = self.run(source, run).wrapping_sub(1);
                }
            }
            Pass::More { start: 0, low, .. } => {
                if self.number(source, 1) == 1
                    && let Some(level) = block.first_mut()
                {
                    *level |= 1_i16.wrapping_shl(low);
                }
            }
            Pass::More { start, end, low } => self.refine(source, part, (start, end, low), block),
        }
    }

    /// `start` から `end` までの交流の係数を読む。
    ///
    /// # 契約
    /// - 拒む: 終わりの符号の前に `end` まで読み終えれば `None` @test(jpegs_match_the_reference)
    /// - 後: 終わりの符号で終われば、その上の 4 ビット @test(jpegs_match_the_reference)
    /// - 変える: self, source, block
    ///
    /// 篩型で絞らない: 範囲は走査の見出しで確かめてある
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, (usize, usize, u32), &mut Block) -> Option<u8>)]
    fn band(&mut self, source: &mut Source<'_>, part: usize, (start, end, low): (usize, usize, u32), block: &mut Block) -> Option<u8> {
        let mut at = start;
        while at <= end {
            let code = self.code(source, part, false);
            let (run, size) = (code >> 4, code & 15);
            if size != 0 {
                at = at.saturating_add(usize::from(run));
                let value = self.signed(source, u32::from(size));
                put(block, at, value.wrapping_shl(low));
            } else if run == 15 {
                at = at.saturating_add(15);
            } else {
                return Some(run);
            }
            at = at.saturating_add(1);
        }
        None
    }

    /// 終わりの符号 `run` の、空の区画の数。
    ///
    /// # 契約
    /// - 後: 2 の `run` 乗に、続く `run` ビットを足した数 @test(jpegs_match_the_reference)
    /// - 変える: self, source
    ///
    /// 篩型で絞らない: 符号は 0 から 14
    #[flux_rs::spec(fn(&mut Self, &mut Source, u8) -> u32)]
    fn run(&mut self, source: &mut Source<'_>, run: u8) -> u32 {
        let more = self.number(source, u32::from(run));
        1_u32.wrapping_shl(u32::from(run)).wrapping_add(more.unsigned_abs())
    }

    /// `start` から `end` までの交流の係数に、次のビットを足す。
    ///
    /// # 契約
    /// - 後: 0 でない係数は読んだビットだけ大きくなり、新しい係数は 1 ビットの値になる @test(jpegs_match_the_reference)
    /// - 変える: self, source, block
    ///
    /// 篩型で絞らない: 範囲は走査の見出しで確かめてある
    #[flux_rs::spec(fn(&mut Self, &mut Source, usize, (usize, usize, u32), &mut Block))]
    fn refine(&mut self, source: &mut Source<'_>, part: usize, (start, end, low): (usize, usize, u32), block: &mut Block) {
        let unit = 1_i32.wrapping_shl(low);
        let mut at = start;
        while self.empty == 0 && at <= end {
            let code = self.code(source, part, false);
            let (run, size) = (code >> 4, code & 15);
            if size == 0 && run != 15 {
                self.empty = self.run(source, run);
                break;
            }
            let fresh = match size {
                0 => 0,
                _ if self.number(source, 1) == 1 => unit,
                _ => unit.wrapping_neg(),
            };
            at = self.sharpen(source, (at, end, unit), Some(run), block);
            if fresh != 0 {
                put(block, at, fresh);
            }
            at = at.saturating_add(1);
        }
        if self.empty > 0 {
            self.sharpen(source, (at, end, unit), None, block);
            self.empty = self.empty.wrapping_sub(1);
        }
    }

    /// 0 でない係数に次のビットを足しながら、0 の係数を `zeros` 個越える。
    ///
    /// # 契約
    /// - 後: 越えた次の 0 の係数の番目か、`end` の次。`zeros` が無ければ終わりまで @test(jpegs_match_the_reference)
    /// - 変える: self, source, block
    ///
    /// 篩型で絞らない: 範囲は走査の見出しで確かめてある
    #[flux_rs::spec(fn(&mut Self, &mut Source, (usize, usize, i32), Option<u8>, &mut Block) -> usize)]
    fn sharpen(&mut self, source: &mut Source<'_>, (start, end, unit): (usize, usize, i32), zeros: Option<u8>, block: &mut Block) -> usize {
        let mut left = zeros;
        let mut at = start;
        while at <= end {
            let value = super::at(block, at);
            if value != 0 {
                if self.number(source, 1) == 1 && value & unit == 0 {
                    put(block, at, if value >= 0 { value.wrapping_add(unit) } else { value.wrapping_sub(unit) });
                }
            } else if let Some(zeros) = left {
                if zeros == 0 {
                    break;
                }
                left = Some(zeros.wrapping_sub(1));
            }
            at = at.saturating_add(1);
        }
        at
    }
}
