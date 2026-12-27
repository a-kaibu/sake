//! 映像の復号 (ISO/IEC 11172-2): 要素ストリームから、見せる順に絵を出す。
//!
//! 絵の種類の並びは型で表す: 参照する絵は [`References`] が持ち、P と B は参照の無いまま復号できない。

mod coding;
use self::coding::{Coding, read_coding};
mod starts;
use self::starts::{Start, next_start};
mod sequence;
pub use self::sequence::{Rate, Sequence};
mod painter;
use self::painter::Painter;
mod times;

use sake_save::Save;
use std::rc::Rc;

use crate::Broken;
use crate::bits::Bits;
use crate::codes::Tables;
use crate::frame::Frame;
use crate::system::{Payload, Ticks};
use self::times::Marks;

pub use self::times::last_shown;

/// 復号した絵と、その組に書かれた見せる時刻。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Picture {
    /// 画素。
    #[save(1)]
    pub frame: Rc<Frame>,
    /// 見せる時刻。この絵が、時刻のある組で始まる最初の絵でなければ `None`。
    #[save(2)]
    pub start: Option<Ticks>,
}

/// 見終えた参照の絵。
#[derive(Clone, Debug, Default, Save)]
struct References {
    /// 前の参照の絵。
    #[save(1)]
    past: Option<Picture>,
    /// 後の参照の絵。まだ見せていない。
    #[save(2)]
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

/// 映像の復号器。
#[derive(Clone, Debug, Save)]
pub struct Video {
    #[save(1)]
    stream: Vec<u8>,
    /// 次に見る開始符号の位置。
    #[save(2)]
    at: usize,
    #[save(3)]
    marks: Marks,
    #[save(4)]
    sequence: Sequence,
    #[save(5)]
    tables: Tables,
    #[save(6)]
    references: References,
}

impl Video {
    /// 要素ストリーム `stream` の復号器。
    ///
    /// # 契約
    /// - 拒む: シーケンスヘッダで始まらないか、ヘッダが壊れていれば [`Broken`]。ヘッダの終わりまでがまだ無ければ [`Broken::Cut`]
    /// - 後: まだ一つも絵を出していない復号器 @test(a_stream_decodes_to_the_measured_pictures)
    pub fn open(stream: Vec<u8>) -> Result<Video, Broken> {
        let (start, at) = next_start(&stream, 0).ok_or(Broken::Cut)?;
        if start != Start::Sequence {
            return Err(Broken::Header);
        }
        let sequence = Sequence::read(stream.get(at..).ok_or(Broken::Cut)?)?;
        Ok(Video { stream, at, marks: Marks::default(), sequence, tables: Tables::new(), references: References::default() })
    }

    /// 組 `payloads` で始まる要素ストリームの復号器。
    ///
    /// # 契約
    /// - 拒む: [`Video::open`] と同じ
    /// - 後: 組の時刻を覚えた [`Video::open`] の復号器 @test(pictures_carry_the_times_of_their_packets)
    pub fn timed(payloads: &[Payload]) -> Result<Video, Broken> {
        let mut video = Video::open(payloads.iter().flat_map(|payload| payload.data.iter().copied()).collect())?;
        let mut at = 0_usize;
        for payload in payloads {
            video.marks.put(at, payload.start);
            at = at.saturating_add(payload.data.len());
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
    pub fn feed(&mut self, payload: &Payload) {
        let used = self.at.min(self.stream.len());
        self.marks.forget(used);
        self.stream.drain(..used);
        self.at = 0;
        self.marks.put(self.stream.len(), payload.start);
        self.stream.extend_from_slice(&payload.data);
    }

    /// 渡されて、まだ読んでいないバイト数。
    ///
    /// # 契約
    /// - 後: 次に見る開始符号の位置の後の長さ @test(pieces_decode_to_the_same_pictures)
    #[must_use]
    pub const fn unread(&self) -> usize {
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
    /// - 失敗: 変えうる self — 読めた所まで進む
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
        let start = self.marks.take(at.saturating_sub(4));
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

#[cfg(test)]
mod tests;
