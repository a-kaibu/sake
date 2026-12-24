//! JPEG の見出しの読み方。

use super::source::Source;
use super::{Fault, Frame, Part};

/// ファイルの見出しから集めたもの。
pub(super) struct Parser<'a> {
    pub(super) source: Source<'a>,
    pub(super) frame: Option<Frame>,
    /// JFIF の解像度の単位と、横と縦の値。
    pub(super) density: Option<(u8, u16, u16)>,
    /// Adobe の色の変え方。
    pub(super) transform: Option<u8>,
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
            density: None,
            transform: None,
        }
    }

    /// 初めの走査の見出しまで、印を読む。
    ///
    /// # 契約
    /// - 拒む: 壊れた印と、走査の無い絵は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 絵の見出しと解像度と色の印を覚える @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    pub(super) fn markers(&mut self) -> Result<(), Fault> {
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
                0xda => return self.scan(),
                0xdb => self.quants()?,
                0xdd => {
                    if self.source.word() != 4 {
                        return Err(Fault::Pixels);
                    }
                    self.source.word();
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
        if self.frame.is_some() {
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
            // 量子化の表の番号は、走査の解読が使う。
            self.source.byte();
            parts.push(Part { id, across: usize::from(shape >> 4), down: usize::from(shape & 15), side: 8 });
        }
        self.frame = Some(Frame {
            width,
            height,
            precision,
            lossless: marker & 3 == 3,
            parts,
            unit: 8,
        });
        Ok(())
    }

    /// 走査の見出しを読む。
    ///
    /// # 契約
    /// - 拒む: 絵の見出しが無い、合わない長さ、無い部品や二度目の部品、絵の見出しの並びより前に戻る部品は `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 走査の見出しを読み終える @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn scan(&mut self) -> Result<(), Fault> {
        let Some(frame) = &self.frame else { return Err(Fault::Pixels) };
        let length = self.source.word();
        let count = self.source.byte();
        if length != u16::from(count).wrapping_mul(2).wrapping_add(6) || !(1..=4).contains(&count) {
            return Err(Fault::Pixels);
        }
        let mut chosen: Vec<usize> = Vec::new();
        for place in 0..usize::from(count) {
            let id = self.source.byte();
            self.source.byte();
            let found = frame.parts.iter().enumerate().take(4).skip(place).find(|(_, part)| part.id == id);
            let Some((at, _)) = found.filter(|(at, _)| !chosen.contains(at)) else { return Err(Fault::Pixels) };
            chosen.push(at);
        }
        // 走査の係数の範囲は、走査の解読が確かめる。
        self.source.skip(3);
        Ok(())
    }

    /// 量子化の表を読む。
    ///
    /// # 契約
    /// - 拒む: 4 以上の番目と、合わない長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 表を読み越える @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn quants(&mut self) -> Result<(), Fault> {
        let mut left = self.length();
        while left > 0 {
            let head = self.source.byte();
            let size = if head >> 4 == 0 { 64 } else { 128 };
            if head & 15 >= 4 {
                return Err(Fault::Pixels);
            }
            self.source.skip(size);
            left = left.wrapping_sub(if head >> 4 == 0 { 65 } else { 129 });
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }

    /// ハフマン符号の表を読む。
    ///
    /// # 契約
    /// - 拒む: 4 以上の番目、256 個か中身の長さを超える数、合わない長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 表を読み越える @test(jpegs_match_the_reference)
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
            if count > 256 || count > left || head & !16 >= 4 {
                return Err(Fault::Pixels);
            }
            self.source.skip(usize::try_from(count).map_err(|_| Fault::Pixels)?);
            left = left.wrapping_sub(count);
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }

    /// 算術符号の条件を読む。
    ///
    /// # 契約
    /// - 拒む: 32 以上の番目、逆さの境、奇数の長さは `Pixels` @test(broken_jpegs_answer_as_windows)
    /// - 後: 条件を読み越える @test(jpegs_match_the_reference)
    /// - 変える: self
    /// - 失敗: 変えうる self — 誤りの手前まで読んだ位置と表。絵の答えは誤りになり、読み手は捨てる
    ///
    /// 篩型で絞らない: ファイルはどのバイト列でも (拒む)
    #[flux_rs::spec(fn(&mut Self) -> Result<(), Fault>)]
    fn conditions(&mut self) -> Result<(), Fault> {
        let mut left = self.length();
        while left > 0 {
            let at = self.source.byte();
            let value = self.source.byte();
            left = left.wrapping_sub(2);
            if at >= 32 || (at < 16 && value & 15 > value >> 4) {
                return Err(Fault::Pixels);
            }
        }
        if left == 0 { Ok(()) } else { Err(Fault::Pixels) }
    }
}
