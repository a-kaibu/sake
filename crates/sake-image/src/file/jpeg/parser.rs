//! JPEG の見出しの読み方。

use super::blocks::Quants;
use super::huffman::Table;
use super::source::Source;
use super::{Choice, Conditions, Fault, Frame, ORDER, Part, Scan, Stop};

/// ファイルの見出しから集めたもの。
pub(super) struct Parser<'a> {
    pub(super) source: Source<'a>,
    pub(super) frame: Option<Frame>,
    pub(super) quants: [Option<Quants>; 4],
    pub(super) levels: [Option<Table>; 4],
    pub(super) waves: [Option<Table>; 4],
    pub(super) conditions: Conditions,
    /// 区切りの単位の数。
    pub(super) interval: u16,
    /// JFIF の解像度の単位と、横と縦の値。
    pub(super) density: Option<(u8, u16, u16)>,
    /// Adobe の色の変え方。
    pub(super) transform: Option<u8>,
    /// 走査の数。
    pub(super) scans: u32,
}

impl<'a> Parser<'a> {
    /// 初めの印の後から読む。
    ///
    /// # 契約
    /// - 後: 表と見出しの無い読み手 @test(jpegs_match_the_reference)
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも
    #[flux_rs::spec(fn(&[u8]) -> Self)]
    pub(super) const fn new(data: &'a [u8]) -> Parser<'a> {
        let mut source = Source::new(data);
        // 名乗りは確かめてある。
        source.skip(2);
        Parser {
            source,
            frame: None,
            quants: [None; 4],
            levels: [const { None }; 4],
            waves: [const { None }; 4],
            conditions: Conditions { dc: [(0, 1); 16], ac: [5; 16] },
            interval: 0,
            density: None,
            transform: None,
            scans: 0,
        }
    }

    /// 次の走査の見出しか絵の終わりまで、印を読む。
    ///
    /// # 契約
    /// - 拒む: 壊れた印は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 表と見出しは後のものが残る @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<Stop, Fault>)]
    pub(super) fn markers(&mut self) -> Result<Stop, Fault> {
        loop {
            let marker = match self.source.marker.take() {
                Some(marker) => marker,
                None => self.source.next_marker(),
            };
            self.source.marker = None;
            match marker {
                0xc0..=0xc3 | 0xc9..=0xcb => self.frame(marker)?,
                0xc4 => self.huffman()?,
                0xcc => self.conditions()?,
                0xd0..=0xd7 | 0x01 => {}
                0xd9 => return Ok(Stop::End),
                0xda => return self.scan().map(Stop::Scan),
                0xdb => self.quants()?,
                0xdd => {
                    if self.source.word() != 4 {
                        return Err(Fault::Pixels);
                    }
                    self.interval = self.source.word();
                }
                0xdc | 0xfe | 0xe0..=0xef => self.note(marker),
                _ => return Err(Fault::Pixels),
            }
        }
    }

    /// 長さの後の中身のバイト数。
    ///
    /// # 契約
    /// - 後: 長さの語から 2 を引いた数。負になりうる @test(broken_jpegs_answer_as_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 長さはどの値でも
    #[flux_rs::spec(fn(&mut Self) -> i32)]
    fn length(&mut self) -> i32 {
        i32::from(self.source.word()).wrapping_sub(2)
    }

    /// 画素に関わらない塊を読み飛ばす。JFIF と Adobe の見出しは覚える。
    ///
    /// # 契約
    /// - 後: 中身の後の位置 @test(jpegs_match_the_reference)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 印はどの値でも
    #[flux_rs::spec(fn(&mut Self, u8))]
    fn note(&mut self, marker: u8) {
        let length = usize::from(self.source.word().saturating_sub(2));
        let mut peek = self.source;
        self.source.skip(length);
        let mut head = [0_u8; 14];
        for to in head.iter_mut().take(length) {
            *to = peek.byte();
        }
        match (marker, head) {
            (0xe0, [b'J', b'F', b'I', b'F', 0, _, _, unit, x1, x0, y1, y0, _, _]) if length >= 14 => {
                self.density = Some((unit, u16::from_be_bytes([x1, x0]), u16::from_be_bytes([y1, y0])));
            }
            (0xee, [b'A', b'd', b'o', b'b', b'e', _, _, _, _, _, _, transform, _, _]) if length >= 12 => {
                self.transform = Some(transform);
            }
            _ => {}
        }
    }

    /// 絵の見出しを読む。
    ///
    /// # 契約
    /// - 拒む: 二つ目の見出し、0 の辺や部品の数、合わない長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 部品の並び @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: 印は絵の見出しの印
    #[flux_rs::spec(fn(&mut Self, u8) -> Result<(), Fault>)]
    fn frame(&mut self, marker: u8) -> Result<(), Fault> {
        // 走査の後にも見出しが来れば、二つ目になる。
        if self.frame.is_some() || self.scans > 0 {
            return Err(Fault::Pixels);
        }
        let length = self.source.word();
        let precision = self.source.byte();
        let height = self.source.word();
        let width = self.source.word();
        let count = self.source.byte();
        if width == 0 || height == 0 || count == 0 || length != u16::from(count).wrapping_mul(3).wrapping_add(8) {
            return Err(Fault::Pixels);
        }
        let mut parts = Vec::new();
        for _ in 0..count {
            let id = self.source.byte();
            let shape = self.source.byte();
            let quant = self.source.byte();
            parts.push(Part {
                id,
                across: usize::from(shape >> 4),
                down: usize::from(shape & 15),
                quant,
                tables: Choice::default(),
                quants: None,
                wide: 0,
                high: 0,
                side: 8,
                known: [None; 64],
                before: [None; 10],
            });
        }
        self.frame = Some(Frame {
            width,
            height,
            precision,
            progressive: marker & 3 == 2,
            lossless: marker & 3 == 3,
            arithmetic: marker > 0xc8,
            parts,
            unit: 8,
        });
        Ok(())
    }

    /// 走査の見出しを読む。
    ///
    /// # 契約
    /// - 拒む: 絵の見出しが無い、合わない長さ、無い部品や二度目の部品、絵の見出しの並びより前に戻る部品は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 部品が使う表を覚える @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<Scan, Fault>)]
    fn scan(&mut self) -> Result<Scan, Fault> {
        let Some(frame) = &mut self.frame else { return Err(Fault::Pixels) };
        let length = self.source.word();
        let count = self.source.byte();
        if length != u16::from(count).wrapping_mul(2).wrapping_add(6) || !(1..=4).contains(&count) {
            return Err(Fault::Pixels);
        }
        let mut chosen: Vec<usize> = Vec::new();
        for place in 0..usize::from(count) {
            let id = self.source.byte();
            let tables = self.source.byte();
            let found = frame.parts.iter_mut().enumerate().take(4).skip(place).find(|(_, part)| part.id == id);
            let Some((at, part)) = found.filter(|(at, _)| !chosen.contains(at)) else { return Err(Fault::Pixels) };
            part.tables = Choice { level: tables >> 4, wave: tables & 15 };
            chosen.push(at);
        }
        let start = self.source.byte();
        let end = self.source.byte();
        let bits = self.source.byte();
        self.scans = self.scans.saturating_add(1);
        Ok(Scan { parts: chosen, start, end, high: bits >> 4, low: bits & 15 })
    }

    /// 量子化の表を読む。
    ///
    /// # 契約
    /// - 拒む: 4 以上の番目と、合わない長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 後の表が残る @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn quants(&mut self) -> Result<(), Fault> {
        let mut left = self.length();
        while left > 0 {
            let head = self.source.byte();
            let wide = head >> 4 != 0;
            let mut table = [0_u16; 64];
            let slot = self.quants.get_mut(usize::from(head & 15)).ok_or(Fault::Pixels)?;
            for &at in ORDER.iter().take(64) {
                let value = if wide { self.source.word() } else { u16::from(self.source.byte()) };
                if let Some(to) = table.get_mut(at) {
                    *to = value;
                }
            }
            *slot = Some(table);
            left = left.wrapping_sub(if wide { 129 } else { 65 });
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }

    /// ハフマン符号の表を読む。
    ///
    /// # 契約
    /// - 拒む: 4 以上の番目、256 個か中身の長さを超える数、合わない長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 後の表が残る @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn huffman(&mut self) -> Result<(), Fault> {
        let mut left = self.length();
        while left > 16 {
            let head = self.source.byte();
            let counts: [u8; 16] = std::array::from_fn(|_| self.source.byte());
            let count = counts.iter().copied().map(i32::from).fold(0, i32::wrapping_add);
            left = left.wrapping_sub(17);
            if count > 256 || count > left {
                return Err(Fault::Pixels);
            }
            let values = (0..count).map(|_| self.source.byte()).collect();
            left = left.wrapping_sub(count);
            let tables = if head & 16 == 0 { &mut self.levels } else { &mut self.waves };
            *tables.get_mut(usize::from(head & !16)).ok_or(Fault::Pixels)? = Some(Table { counts, values });
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }

    /// 算術符号の条件を読む。
    ///
    /// # 契約
    /// - 拒む: 32 以上の番目、逆さの境、奇数の長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 後の条件が残る @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn conditions(&mut self) -> Result<(), Fault> {
        let mut left = self.length();
        while left > 0 {
            let at = usize::from(self.source.byte());
            let value = self.source.byte();
            left = left.wrapping_sub(2);
            if let Some(slot) = self.conditions.dc.get_mut(at) {
                *slot = (value & 15, value >> 4);
                if slot.0 > slot.1 {
                    return Err(Fault::Pixels);
                }
            } else {
                *at.checked_sub(16).and_then(|at| self.conditions.ac.get_mut(at)).ok_or(Fault::Pixels)? = value;
            }
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }
}
