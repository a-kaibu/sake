//! 映像の復号 (ISO/IEC 11172-2): 要素ストリームから、見せる順に絵を出す。
//!
//! 絵の種類の並びは型で表す: 参照する絵は [`References`] が持ち、P と B は参照の無いまま復号できない。

mod times;

use std::rc::Rc;

use crate::Broken;
use crate::bits::Bits;
use crate::block::{Block, Matrices};
use crate::codes::{LONG_JUMP, STUFFING, Tables};
use crate::frame::{Frame, Part, Size};
use crate::motion::{Reach, Vector};
use crate::system::{Payload, Ticks};
use self::times::Marks;

pub use self::times::last_shown;

/// 開始符号の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    Picture,
    Slice(u8),
    Sequence,
    Group,
    End,
    /// 利用者のデータ・拡張など、読み飛ばす部分。
    Other,
}

impl Start {
    /// 開始符号の最後のバイトの種類。
    ///
    /// # 契約
    /// - 後: 表 (2.4.2.1 節) の種類 @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(u8) -> Start)]
    const fn of(code: u8) -> Start {
        match code {
            0x00 => Start::Picture,
            0x01..=0xaf => Start::Slice(code),
            0xb3 => Start::Sequence,
            0xb7 => Start::End,
            0xb8 => Start::Group,
            _ => Start::Other,
        }
    }
}

/// `data` の `from` 以後の最初の開始符号: 種類と、符号の後の位置。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 00 00 01 の後の 1 バイトの種類と、その次の位置 @test(a_stream_decodes_to_the_measured_pictures)
///
/// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
#[flux_rs::spec(fn(&[u8], usize) -> Option<(Start, usize)>)]
fn next_start(data: &[u8], from: usize) -> Option<(Start, usize)> {
    let rest = data.get(from..)?;
    let at = rest.windows(4).position(|four| matches!(four, [0, 0, 1, _]))?;
    let code = rest.get(at.saturating_add(3))?;
    Some((Start::of(*code), from.saturating_add(at).saturating_add(4)))
}

/// 絵の種類と、その種類の動きの届く範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Coding {
    Intra,
    Forward(Reach),
    Both(Reach, Reach),
}

/// 復号した絵と、その組に書かれた見せる時刻。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Picture {
    /// 画素。
    pub frame: Rc<Frame>,
    /// 見せる時刻。この絵が、時刻のある組で始まる最初の絵でなければ `None`。
    pub start: Option<Ticks>,
}

/// 見終えた参照の絵。
#[derive(Clone, Debug, Default)]
struct References {
    /// 前の参照の絵。
    past: Option<Picture>,
    /// 後の参照の絵。まだ見せていない。
    future: Option<Picture>,
}

impl References {
    /// 前と後の参照の絵の画素。
    ///
    /// # 契約
    /// - 後: 無い側は `None` @test(a_stream_decodes_to_the_measured_pictures)
    fn frames(&self) -> (Option<&Frame>, Option<&Frame>) {
        (self.past.as_ref().map(|picture| &*picture.frame), self.future.as_ref().map(|picture| &*picture.frame))
    }
}

/// 1 秒に見せる絵の数: `seconds` 秒に `frames` 枚。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rate {
    /// 絵の数。
    pub frames: u32,
    /// 秒の数。
    pub seconds: u32,
}

/// 並びの頭 (シーケンスヘッダ) の内容。
#[derive(Clone, Debug)]
pub struct Sequence {
    /// 絵の大きさ。
    pub size: Size,
    /// 絵の速さ。
    pub rate: Rate,
    /// 絵の速さの符号 (1〜8)。
    pub rate_code: u32,
    /// 画素の縦と横の比の符号。1 は正方形。
    pub shape: u32,
    /// 1 秒のビット数 (400 ビットを 1 とする)。
    pub bit_rate: u32,
    /// 開始符号を含む、ヘッダのバイトの並び。
    pub header: Vec<u8>,
    matrices: Matrices,
}

/// 映像の復号器。
#[derive(Clone, Debug)]
pub struct Video {
    stream: Vec<u8>,
    /// 次に見る開始符号の位置。
    at: usize,
    /// `stream` の初めの、要素ストリームの中の位置。
    base: u64,
    marks: Marks,
    sequence: Sequence,
    tables: Tables,
    references: References,
}

/// 絵の速さの符号 (2.4.3.2 節の表) の速さ。
const RATES: [Rate; 8] = [
    Rate { frames: 24000, seconds: 1001 },
    Rate { frames: 24, seconds: 1 },
    Rate { frames: 25, seconds: 1 },
    Rate { frames: 30000, seconds: 1001 },
    Rate { frames: 30, seconds: 1 },
    Rate { frames: 50, seconds: 1 },
    Rate { frames: 60000, seconds: 1001 },
    Rate { frames: 60, seconds: 1 },
];

impl Sequence {
    /// シーケンスヘッダ (開始符号の後から) を読む。
    ///
    /// # 契約
    /// - 拒む: 途中で終われば [`Broken::Cut`]、大きさ・速さの符号・量子化の行列が仕様の外なら [`Broken::Header`]
    /// - 後: 大きさ・速さ・量子化の行列 @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(&[u8]) -> Result<Sequence, Broken>)]
    fn read(data: &[u8]) -> Result<Sequence, Broken> {
        let mut bits = Bits::new(data);
        let width = bits.take(12)?;
        let height = bits.take(12)?;
        let shape = bits.take(4)?;
        let code = bits.take(4)?;
        let bit_rate = bits.take(18)?;
        // 印・仮の入れ物の大きさ・制約の印。
        bits.skip(12)?;
        let size = Size::of(width, height).ok_or(Broken::Header)?;
        let rate = usize::try_from(code).ok().and_then(|code| RATES.get(code.checked_sub(1)?)).ok_or(Broken::Header)?;
        let matrices = Matrices::read(&mut bits)?;
        // ヘッダはバイトの境で終わる (印を含めて 64 ビットと、書かれた行列の 512 ビットずつ)。
        let read = data.len().checked_sub(bits.whole_bytes_left()).ok_or(Broken::Cut)?;
        let header = [&[0, 0, 1, 0xb3], data.get(..read).ok_or(Broken::Cut)?].concat();
        Ok(Sequence { size, rate: *rate, rate_code: code, shape, bit_rate, header, matrices })
    }
}

impl Video {
    /// 要素ストリーム `stream` の復号器。
    ///
    /// # 契約
    /// - 拒む: シーケンスヘッダで始まらないか、ヘッダが壊れていれば [`Broken`]。ヘッダの終わりまでがまだ無ければ [`Broken::Cut`]
    /// - 後: まだ一つも絵を出していない復号器 @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(Vec<u8>) -> Result<Video, Broken>)]
    pub fn open(stream: Vec<u8>) -> Result<Video, Broken> {
        let (start, at) = next_start(&stream, 0).ok_or(Broken::Cut)?;
        if start != Start::Sequence {
            return Err(Broken::Header);
        }
        let sequence = Sequence::read(stream.get(at..).ok_or(Broken::Cut)?)?;
        Ok(Video { stream, at, base: 0, marks: Marks::default(), sequence, tables: Tables::new(), references: References::default() })
    }

    /// 組 `payloads` で始まる要素ストリームの復号器。
    ///
    /// # 契約
    /// - 拒む: [`Video::open`] と同じ
    /// - 後: 組の時刻を覚えた [`Video::open`] の復号器 @test(pictures_carry_the_times_of_their_packets)
    pub fn timed(payloads: &[Payload]) -> Result<Video, Broken> {
        let mut video = Video::open(payloads.iter().flat_map(|payload| payload.data.iter().copied()).collect())?;
        let mut at = 0_u64;
        for payload in payloads {
            video.marks.put(at, payload.start);
            at = at.saturating_add(u64::try_from(payload.data.len()).map_err(|_| Broken::Cut)?);
        }
        Ok(video)
    }

    /// 次に見る絵の組 (GOP) の頭の時刻の符号 (25 ビット)。
    ///
    /// # 契約
    /// - 拒む: 渡された分にまだ無ければ `None`
    /// - 後: 次の組の頭の、開始符号の後の 25 ビット @test(pictures_carry_the_times_of_their_packets)
    #[must_use]
    pub fn group_time(&self) -> Option<u32> {
        let mut from = self.at;
        loop {
            let (start, at) = next_start(&self.stream, from)?;
            if start == Start::Group {
                return Bits::new(self.stream.get(at..)?).take(25).ok();
            }
            from = at;
        }
    }

    /// シーケンスヘッダの内容。
    ///
    /// # 契約
    /// - 後: 開いたときに読んだ内容 @test(a_stream_decodes_to_the_measured_pictures)
    #[must_use]
    pub const fn sequence(&self) -> &Sequence {
        &self.sequence
    }

    /// 要素ストリームの続きの組を渡す。使い終えた中身は捨てる。
    ///
    /// # 契約
    /// - 後: [`Video::next_picture`] が続きを読む @test(pieces_decode_to_the_same_pictures)
    /// - 変える: self
    pub fn feed(&mut self, payload: &Payload) {
        let used = self.at.min(self.stream.len());
        self.base = self.position(used);
        self.stream.drain(..used);
        self.at = 0;
        self.marks.put(self.position(self.stream.len()), payload.start);
        self.stream.extend_from_slice(&payload.data);
    }

    /// `stream` の中の位置 `at` の、要素ストリームの中の位置。
    ///
    /// # 契約
    /// - 後: 捨てた長さと `at` の和 @test(pictures_carry_the_times_of_their_packets)
    fn position(&self, at: usize) -> u64 {
        self.base.saturating_add(u64::try_from(at).unwrap_or(u64::MAX))
    }

    /// 渡されて、まだ読んでいないバイト数。
    ///
    /// # 契約
    /// - 後: 次に見る開始符号の位置の後の長さ @test(pieces_decode_to_the_same_pictures)
    #[must_use]
    pub fn unread(&self) -> usize {
        self.stream.len().saturating_sub(self.at)
    }

    /// 次に見せる絵。渡された分に終わりまで揃った絵が無ければ `None` で、続きを渡せば続ける。
    ///
    /// 見せる番が次の参照の絵を待つ絵は、並びの終わりの符号で見せる。その符号の無いまま終わるストリームでは、Windows の
    /// 復号器 (quartz の MPEG Video Decoder) は、待っている絵も最後の絵 (次の開始符号が無いので終わりが決まらない) も
    /// 出さない (guest/mpegdec.golden、docs/measured/mpeg1.md)。
    ///
    /// # 契約
    /// - 拒む: 絵が仕様の外なら [`Broken`]
    /// - 後: 復号した絵を見せる順に一つ @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた絵の手前まで進む @test(broken_streams_are_refused_without_panicking)
    pub fn next_frame(&mut self) -> Result<Option<Rc<Frame>>, Broken> {
        Ok(self.next_picture()?.map(|picture| picture.frame))
    }

    /// 復号の途中で残った絵があるか: 待っている参照の絵か、終わりの決まらない絵。
    ///
    /// # 契約
    /// - 後: [`Video::next_picture`] が `None` を返した後、まだ見せていない絵が残っていれば真 @test(pictures_carry_the_times_of_their_packets)
    #[must_use]
    pub const fn leaves_pictures(&self) -> bool {
        self.references.future.is_some()
    }

    /// 次に見せる絵と、組に書かれた見せる時刻。他は [`Video::next_frame`] と同じ。
    ///
    /// # 契約
    /// - 拒む: 絵が仕様の外なら [`Broken`]
    /// - 後: 復号した絵を見せる順に一つ @test(pictures_carry_the_times_of_their_packets)
    /// - 変える: self
    /// - 失敗: 変えうる self — 壊れた絵の手前まで進む @test(broken_streams_are_refused_without_panicking)
    pub fn next_picture(&mut self) -> Result<Option<Picture>, Broken> {
        loop {
            let Some((start, at)) = next_start(&self.stream, self.at) else { return Ok(None) };
            match start {
                Start::Picture => {
                    let Some(end) = self.picture_end(at) else { return Ok(None) };
                    let shown = self.picture(at, end)?;
                    self.at = end;
                    if shown.is_some() {
                        return Ok(shown);
                    }
                    continue;
                }
                Start::Sequence => {
                    // ヘッダの終わりは次の開始符号で分かる。
                    if next_start(&self.stream, at).is_none() {
                        return Ok(None);
                    }
                    let next = Sequence::read(self.stream.get(at..).ok_or(Broken::Cut)?)?;
                    if next.size != self.sequence.size {
                        return Err(Broken::Header);
                    }
                    self.sequence = next;
                }
                Start::Slice(_) => return Err(Broken::Order),
                Start::End => {
                    self.at = at;
                    if let Some(last) = std::mem::take(&mut self.references).future {
                        return Ok(Some(last));
                    }
                }
                Start::Group | Start::Other => {}
            }
            self.at = at;
        }
    }

    /// `from` からの絵の終わり (スライスでも絵の中の部分でもない次の開始符号の頭)。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 次の絵・並び・組・終わりの開始符号の頭 @test(a_stream_decodes_to_the_measured_pictures)
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(&Self, usize) -> Option<usize>)]
    fn picture_end(&self, from: usize) -> Option<usize> {
        let mut from = from;
        loop {
            let (start, at) = next_start(&self.stream, from)?;
            match start {
                Start::Slice(_) | Start::Other => from = at,
                Start::Picture | Start::Sequence | Start::Group | Start::End => return at.checked_sub(4),
            }
        }
    }

    /// `at` から `end` の絵を復号し、見せる番になった絵を返す。
    ///
    /// # 契約
    /// - 拒む: 絵が仕様の外なら [`Broken`]
    /// - 後: B の絵はそのまま、I と P の絵は一つ前の参照の絵が見せる番になる @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(&mut Self, usize, usize) -> Result<Option<Picture>, Broken>)]
    fn picture(&mut self, at: usize, end: usize) -> Result<Option<Picture>, Broken> {
        let data = self.stream.get(at..end).ok_or(Broken::Cut)?;
        let coding = read_coding(&mut Bits::new(data))?;
        let (past, future) = self.references.frames();
        let (forward, backward) = match coding {
            Coding::Intra => (None, None),
            Coding::Forward(reach) => (Some((future.ok_or(Broken::Order)?, reach)), None),
            Coding::Both(front, back) => (Some((past.ok_or(Broken::Order)?, front)), Some((future.ok_or(Broken::Order)?, back))),
        };
        let types = match coding {
            Coding::Intra => &self.tables.type_i,
            Coding::Forward(_) => &self.tables.type_p,
            Coding::Both(..) => &self.tables.type_b,
        };
        let mut painter = Painter {
            tables: &self.tables,
            types,
            matrices: &self.sequence.matrices,
            forward,
            backward,
            frame: Frame::blank(self.sequence.size),
            next: 0,
        };
        let mut from = 0;
        while let Some((start, at)) = next_start(data, from) {
            if let Start::Slice(row) = start {
                painter.slice(row, data.get(at..).ok_or(Broken::Cut)?)?;
            }
            from = at;
        }
        let frame = Rc::new(painter.finish()?);
        let start = self.marks.take(self.position(at.saturating_sub(4)));
        let picture = Picture { frame, start };
        Ok(match coding {
            Coding::Both(..) => Some(picture),
            Coding::Intra | Coding::Forward(_) => {
                self.references.past = self.references.future.replace(picture);
                self.references.past.clone()
            }
        })
    }
}

/// 絵のヘッダ (開始符号の後から) の種類と動きの届く範囲を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、D の絵・予約の種類・届く範囲の符号 0 は [`Broken::Header`]
/// - 後: 絵の種類と、その種類の動きの届く範囲 @test(a_stream_decodes_to_the_measured_pictures)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
fn read_coding(bits: &mut Bits<'_>) -> Result<Coding, Broken> {
    bits.skip(10)?;
    let kind = bits.take(3)?;
    bits.skip(16)?;
    match kind {
        1 => Ok(Coding::Intra),
        2 => Ok(Coding::Forward(Reach::read(bits)?)),
        3 => Ok(Coding::Both(Reach::read(bits)?, Reach::read(bits)?)),
        _ => Err(Broken::Header),
    }
}

/// 一枚の絵を描いている途中の状態。
struct Painter<'a> {
    tables: &'a Tables,
    types: &'a crate::codes::Table,
    matrices: &'a Matrices,
    forward: Option<(&'a Frame, Reach)>,
    backward: Option<(&'a Frame, Reach)>,
    frame: Frame,
    /// 次に描くマクロブロックの番地。前から順に全てを一度ずつ描く。
    next: u32,
}

/// スライスの中で前のマクロブロックから引き継ぐもの。
#[derive(Clone, Copy, Debug)]
struct Carried {
    /// 量子化の段 (1〜31)。
    scale: i16,
    /// 直流の予測 (Y・Cb・Cr)。
    dc: [i16; 3],
    forward: Vector,
    backward: Vector,
    /// 前のマクロブロックが使った向き (B の飛ばしたマクロブロックが引き継ぐ)。
    used: (bool, bool),
}

/// マクロブロックの中のブロックの順。
const PARTS: [Part; 6] = [
    Part::Luma { right: false, down: false },
    Part::Luma { right: true, down: false },
    Part::Luma { right: false, down: true },
    Part::Luma { right: true, down: true },
    Part::Blue,
    Part::Red,
];

/// 直流の予測の初めの値。
const DC_START: [i16; 3] = [128; 3];

impl Painter<'_> {
    /// `row` 行 (1 から) のスライスを描く。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外か、マクロブロックが順に続かなければ [`Broken`]
    /// - 後: スライスの全てのマクロブロックを描く @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(&mut Self, u8, &[u8]) -> Result<(), Broken>)]
    fn slice(&mut self, row: u8, data: &[u8]) -> Result<(), Broken> {
        let mut bits = Bits::new(data);
        let columns = self.frame.size().columns();
        let mut carried = Carried { scale: read_scale(&mut bits)?, dc: DC_START, forward: Vector::ZERO, backward: Vector::ZERO, used: (false, false) };
        while bits.flag()? {
            bits.skip(8)?;
        }
        // 行の頭の一つ手前から数える。
        let mut previous = u32::from(row).saturating_sub(1).saturating_mul(columns).checked_sub(1);
        let mut first = true;
        loop {
            let step = self.read_step(&mut bits)?;
            let address = previous.map_or(step.checked_sub(1), |previous| previous.checked_add(step)).ok_or(Broken::Order)?;
            if first {
                // 前のスライスの続きから始まる。スライスの頭では飛ばせない。
                if address != self.next {
                    return Err(Broken::Order);
                }
                first = false;
            } else {
                self.skipped(address, &mut carried)?;
            }
            self.coded(address, &mut bits, &mut carried)?;
            self.next = address.checked_add(1).ok_or(Broken::Order)?;
            previous = Some(address);
            // スライスは 23 個以上の 0 (次の開始符号の頭) で終わる。
            if bits.peek(23) == 0 {
                return Ok(());
            }
        }
    }

    /// 番地の増しを読む (詰め物を飛ばし、逃げの 33 を足す)。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外なら [`Broken`]
    /// - 後: 前のマクロブロックからの番地の増し (1 以上) @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: bits
    /// - 失敗: 変えうる bits — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(&Self, &mut Bits) -> Result<u32, Broken>)]
    fn read_step(&self, bits: &mut Bits<'_>) -> Result<u32, Broken> {
        let mut far = 0_u32;
        loop {
            match self.tables.address.read(bits)? {
                STUFFING => {}
                LONG_JUMP => far = far.checked_add(33).ok_or(Broken::Order)?,
                step => return u32::try_from(step).ok().and_then(|step| far.checked_add(step)).ok_or(Broken::Code),
            }
        }
    }

    /// `next` から `address` の手前までの、符号の無いマクロブロックを描く: P は動き 0 の写し、B は前と同じ動き。
    ///
    /// # 契約
    /// - 拒む: 番地が絵の外か、I の絵で飛ばしていれば [`Broken::Order`]
    /// - 後: 飛ばした番地の全てを予測で描き、直流の予測 (P なら動きも) を初めに戻す @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self、carried
    /// - 失敗: 変えうる self、carried — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(&mut Self, u32, &mut Carried) -> Result<(), Broken>)]
    fn skipped(&mut self, address: u32, carried: &mut Carried) -> Result<(), Broken> {
        if address == self.next {
            return Ok(());
        }
        carried.dc = DC_START;
        if self.backward.is_none() {
            carried.forward = Vector::ZERO;
            carried.used = (true, false);
        }
        for skipped in self.next..address {
            self.predict(skipped, carried)?;
        }
        Ok(())
    }

    /// 予測の絵をマクロブロック `address` に描く。
    ///
    /// # 契約
    /// - 拒む: 使う向きの参照が無いか、番地か動きの先が絵の外なら [`Broken`]
    /// - 後: 使う向きの参照から写した絵 (両方なら平均) @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self
    /// - 失敗: 変えうる self — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(&mut Self, u32, &Carried) -> Result<(), Broken>)]
    fn predict(&mut self, address: u32, carried: &Carried) -> Result<(), Broken> {
        let (front, back) = carried.used;
        if front {
            let (source, reach) = self.forward.ok_or(Broken::Order)?;
            self.frame.copy(address, source, carried.forward.halves(reach), false)?;
        }
        if back {
            let (source, reach) = self.backward.ok_or(Broken::Order)?;
            self.frame.copy(address, source, carried.backward.halves(reach), front)?;
        }
        if front || back { Ok(()) } else { Err(Broken::Order) }
    }

    /// 符号のあるマクロブロック `address` を読んで描く。
    ///
    /// # 契約
    /// - 拒む: 符号が仕様の外か、番地が絵の外なら [`Broken`]
    /// - 後: 予測に係数の逆変換を足した (内だけなら逆変換そのままの) 絵 @test(a_stream_decodes_to_the_measured_pictures)
    /// - 変える: self、bits、carried
    /// - 失敗: 変えうる self、bits、carried — 読めた所まで進む
    ///
    /// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
    #[flux_rs::spec(fn(&mut Self, u32, &mut Bits, &mut Carried) -> Result<(), Broken>)]
    fn coded(&mut self, address: u32, bits: &mut Bits<'_>, carried: &mut Carried) -> Result<(), Broken> {
        let kind = self.types.read(bits)?;
        let has = |bit: i16| kind & bit != 0;
        let intra = has(1);
        if has(16) {
            carried.scale = read_scale(bits)?;
        }
        if intra {
            carried.forward = Vector::ZERO;
            carried.backward = Vector::ZERO;
            // 内だけのマクロブロックの後の B の飛ばしは仕様が禁じる。
            carried.used = (false, false);
        } else {
            carried.dc = DC_START;
            let two_ways = self.backward.is_some();
            if has(8) {
                let (_, reach) = self.forward.ok_or(Broken::Order)?;
                carried.forward = carried.forward.read(bits, &self.tables.motion, reach)?;
            } else if !two_ways {
                carried.forward = Vector::ZERO;
            }
            if has(4) {
                let (_, reach) = self.backward.ok_or(Broken::Order)?;
                carried.backward = carried.backward.read(bits, &self.tables.motion, reach)?;
            }
            // P で動きの無いマクロブロックは、動き 0 の前からの予測。
            carried.used = (has(8) || !two_ways, has(4));
            self.predict(address, carried)?;
        }
        let pattern = if has(2) {
            self.tables.pattern.read(bits)?
        } else if intra {
            0x3f
        } else {
            0
        };
        let [y, blue, red] = &mut carried.dc;
        let mut mask = 0x20;
        for part in PARTS {
            let coded = pattern & mask != 0;
            mask >>= 1;
            if !coded {
                continue;
            }
            let block = if intra {
                let (sizes, predicted) = match part {
                    Part::Luma { .. } => (&self.tables.size_y, &mut *y),
                    Part::Blue => (&self.tables.size_c, &mut *blue),
                    Part::Red => (&self.tables.size_c, &mut *red),
                };
                Block::intra(bits, self.tables, self.matrices, carried.scale, sizes, predicted)?
            } else {
                Block::difference(bits, self.tables, self.matrices, carried.scale)?
            };
            self.frame.put(address, part, &block.pixels(), !intra)?;
        }
        Ok(())
    }

    /// 全てのマクロブロックを描いた絵。
    ///
    /// # 契約
    /// - 拒む: 描いていないマクロブロックが残っていれば [`Broken::Order`]
    /// - 後: 描いた絵 @test(a_stream_decodes_to_the_measured_pictures)
    fn finish(self) -> Result<Frame, Broken> {
        if self.next == self.frame.size().macroblocks() { Ok(self.frame) } else { Err(Broken::Order) }
    }
}

/// 量子化の段 (5 ビット、0 は禁じられた値) を読む。
///
/// # 契約
/// - 拒む: 途中で終われば [`Broken::Cut`]、0 なら [`Broken::Header`]
/// - 後: 1〜31 @test(a_stream_decodes_to_the_measured_pictures)
/// - 変える: bits
/// - 失敗: 変えうる bits — 読めた所まで進む
///
/// 篩型で絞らない: 位置と番地はどの値でも (切れ端の長さと絵の大きさに比べる)
#[flux_rs::spec(fn(&mut Bits) -> Result<i16, Broken>)]
fn read_scale(bits: &mut Bits<'_>) -> Result<i16, Broken> {
    match bits.take(5)? {
        0 => Err(Broken::Header),
        scale => i16::try_from(scale).map_err(|_| Broken::Header),
    }
}
