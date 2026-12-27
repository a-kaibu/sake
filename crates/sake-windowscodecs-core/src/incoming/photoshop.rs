//! Photoshop の APP13 の塊の読み手が、長さの語と塊の先頭の後に読む順。
//!
//! Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。本文の全体を読み、項目 (8BIM) の見出しと
//! 大きさを全部読んでから、項目ごとに中身を読む。解像度、IPTC、IPTC の要約の項目は欄ごとに読む。

use super::exif::{Plan, Read, push};

#[cfg(test)]
mod tests;

/// 項目の見出しが足りない (WINCODEC_ERR_STREAMREAD)。
const SHORT: u32 = 0x8898_2f72;
/// 項目が一つも無い (WINCODEC_ERR_BADMETADATAHEADER)。
const BAD_HEADER: u32 = 0x8898_2f63;
/// 項目の大きさが塊を越える (E_INVALIDARG)。
const INVALID: u32 = 0x8007_0057;
/// 最初の項目の、塊の印からの位置 (印、長さ、`Photoshop 3.0` と 0 の後)。
const RESOURCES: u64 = 18;
/// 項目の見出しの、大きさより前の固定の部分: `8BIM`、番号、名前の長さ。
const HEADER: u64 = 7;
/// 項目の先頭を読む大きさの上限。
const FIRST: u64 = 33;
/// 解像度の項目の番号。
const RESOLUTION: u16 = 0x03ed;
/// IPTC の項目の番号。
const IPTC: u16 = 0x0404;
/// IPTC の要約の項目の番号。
const DIGEST: u16 = 0x0425;

/// 項目を読めなかった訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// 測った失敗。
    Failed(u32),
    /// 読む順を測っていない。
    Unmeasured,
}

/// 項目の一つ。位置はどれも塊の印から。
#[derive(Clone, Copy)]
struct Resource {
    /// 始まり。
    at: u64,
    /// 番号。
    id: u16,
    /// 名前の長さ。
    name: u8,
    /// 大きさの欄の位置。
    sized: u64,
    /// 中身の大きさ。
    size: u64,
}

/// 読んでいる途中。
struct Walk<'a> {
    /// 塊の印からの全体。
    segment: &'a [u8],
    /// 読みの順。
    reads: Vec<Read>,
}

/// 印から始まる塊 `segment` を読む順。位置は塊の印から。測っていない作りなら `None`。
///
/// # 契約
/// - 拒む: 名前か大きさの欄が塊を越える項目と、測っていない IPTC の長さは `None` @test(sake_windowscodecs_core::incoming::photoshop::tests::unmeasured_shapes_are_refused)
/// - 後: Windows の読む順と失敗 @test(sake_windowscodecs_core::incoming::photoshop::tests::every_measured_segment_is_read_as_on_windows)
/// - 後: どの読みも塊に収まる @test(sake_windowscodecs_core::incoming::photoshop::tests::reads_stay_inside_the_segment)
///
/// 篩型で絞らない: 塊はどのバイト列でも (拒む)
#[must_use]
pub fn plan(segment: &[u8]) -> Option<Plan> {
    let mut walk = Walk { segment, reads: Vec::new() };
    match walk.segment_reads() {
        Ok(()) => Some(Plan { reads: walk.reads, failure: None }),
        Err(Stop::Failed(result)) => Some(Plan { reads: walk.reads, failure: Some(result) }),
        Err(Stop::Unmeasured) => None,
    }
}

impl Walk<'_> {
    /// 読みを一つ足す。
    ///
    /// # 契約
    /// - 拒む: 位置か大きさが 32 ビットに収まらなければ `Unmeasured` @test(sake_windowscodecs_core::incoming::photoshop::tests::reads_stay_inside_the_segment)
    /// - 後: 読みが一つ増える @test(sake_windowscodecs_core::incoming::photoshop::tests::every_measured_segment_is_read_as_on_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn read(&mut self, at: u64, len: u64) -> Result<(), Stop> {
        push(&mut self.reads, at, len).then_some(()).ok_or(Stop::Unmeasured)
    }

    /// 塊の大きさ。
    ///
    /// # 契約
    /// - 後: 番目に収まらなければ最大 @test(sake_windowscodecs_core::incoming::photoshop::tests::reads_stay_inside_the_segment)
    ///
    /// 篩型で絞らない: 塊はどのバイト列でも
    fn size(&self) -> u64 {
        match u64::try_from(self.segment.len()) {
            Ok(len) => len,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        }
    }

    /// `at` からの `N` バイト。
    ///
    /// # 契約
    /// - 拒む: 塊の外は `Unmeasured` @test(sake_windowscodecs_core::incoming::photoshop::tests::unmeasured_shapes_are_refused)
    /// - 後: そのバイト @test(sake_windowscodecs_core::incoming::photoshop::tests::every_measured_segment_is_read_as_on_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn bytes<const N: usize>(&self, at: u64) -> Result<[u8; N], Stop> {
        let from = match usize::try_from(at) {
            Ok(from) => from,
            Err(core::num::TryFromIntError { .. }) => return Err(Stop::Unmeasured),
        };
        self.segment.get(from..).and_then(|rest| rest.first_chunk().copied()).ok_or(Stop::Unmeasured)
    }

    /// 本文、項目の見出し、項目の中身の順。
    ///
    /// # 契約
    /// - 拒む: [`plan`] の拒むもの
    /// - 後: Windows の読む順 @test(sake_windowscodecs_core::incoming::photoshop::tests::every_measured_segment_is_read_as_on_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 塊はどのバイト列でも (拒む)
    fn segment_reads(&mut self) -> Result<(), Stop> {
        let len = self.size();
        if len <= RESOURCES {
            return Err(Stop::Failed(BAD_HEADER));
        }
        self.read(4, len.saturating_sub(4))?;
        let mut resources = Vec::new();
        let mut at = RESOURCES;
        while at < len {
            let (resource, next) = self.header(at)?;
            resources.push(resource);
            at = next;
        }
        for resource in resources {
            if let Some(soft) = self.content(resource)? {
                self.softened(soft)?;
            }
        }
        Ok(())
    }

    /// `from` 番目からの読みの失敗では断らず、今の読みの次へ進むようにする。
    ///
    /// # 契約
    /// - 拒む: 番目が 32 ビットに収まらなければ `Unmeasured` @test(sake_windowscodecs_core::incoming::photoshop::tests::reads_stay_inside_the_segment)
    /// - 後: `from` 番目からの読みは、今の読みの次を指す @test(sake_windowscodecs_core::incoming::photoshop::tests::fields_may_fail)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番はどの値でも
    fn softened(&mut self, from: usize) -> Result<(), Stop> {
        let Ok(next) = u32::try_from(self.reads.len()) else { return Err(Stop::Unmeasured) };
        for read in self.reads.iter_mut().skip(from) {
            read.resume = Some(next);
        }
        Ok(())
    }

    /// `at` の項目の見出しと大きさを読む。項目と次の項目の位置を返す。
    ///
    /// # 契約
    /// - 拒む: 見出しが足りなければ STREAMREAD、大きさ (奇数なら詰めの 1 バイトを含む) が塊を越えれば E_INVALIDARG @test(sake_windowscodecs_core::incoming::photoshop::tests::every_measured_segment_is_read_as_on_windows)
    /// - 後: 次の項目は詰めの後 @test(sake_windowscodecs_core::incoming::photoshop::tests::every_measured_segment_is_read_as_on_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn header(&mut self, at: u64) -> Result<(Resource, u64), Stop> {
        let len = self.size();
        let left = len.saturating_sub(at);
        self.read(at, left.min(HEADER))?;
        if left < HEADER {
            return Err(Stop::Failed(SHORT));
        }
        let [_, _, _, _, high, low, name] = self.bytes(at)?;
        // 名前は長さの 1 バイトと合わせて偶数に詰める。
        let region = u64::from(name).saturating_add(2) & !1;
        let sized = at.saturating_add(6).saturating_add(region);
        if sized.saturating_add(4) > len {
            return Err(Stop::Unmeasured);
        }
        self.read(sized, 4)?;
        let size = u64::from(u32::from_be_bytes(self.bytes(sized)?));
        let next = sized.saturating_add(4).saturating_add(size).saturating_add(size & 1);
        if next > len {
            return Err(Stop::Failed(INVALID));
        }
        Ok((Resource { at, id: u16::from_be_bytes([high, low]), name, sized, size }, next))
    }

    /// 項目の中身を読む。失敗しても断らない読みがあれば、その初めの番目を返す: 解像度と要約の項目は先頭の後の全て、IPTC の項目は
    /// 記録。
    ///
    /// # 契約
    /// - 後: 先頭の 33 バイトまで、続けて欄ごとか全体 @test(sake_windowscodecs_core::incoming::photoshop::tests::every_measured_segment_is_read_as_on_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 項目はどれでも
    fn content(&mut self, resource: Resource) -> Result<Option<usize>, Stop> {
        let data = resource.sized.saturating_add(4);
        let total = data.saturating_add(resource.size).saturating_sub(resource.at);
        self.read(resource.at, total.min(FIRST))?;
        if !matches!(resource.id, RESOLUTION | IPTC | DIGEST) {
            self.read(resource.at, total)?;
            return Ok(None);
        }
        let fields = self.reads.len();
        let name = u64::from(resource.name);
        self.read(resource.at.saturating_add(6), 1)?;
        if name > 0 {
            self.read(resource.at.saturating_add(HEADER), name)?;
        }
        if name & 1 == 0 {
            self.read(resource.at.saturating_add(HEADER).saturating_add(name), 1)?;
        }
        self.read(resource.sized, 4)?;
        match resource.id {
            IPTC => {
                if resource.size == 0 {
                    return Ok(None);
                }
                self.read(data, resource.size)?;
                let records = self.reads.len();
                self.records(data, data.saturating_add(resource.size))?;
                Ok(Some(records))
            }
            RESOLUTION if resource.size == 16 => {
                let mut at = data;
                for len in [4, 2, 2, 4, 2, 2] {
                    self.read(at, len)?;
                    at = at.saturating_add(len);
                }
                Ok(Some(fields))
            }
            DIGEST if resource.size == 16 => {
                self.read(data, resource.size)?;
                Ok(Some(fields))
            }
            _ => Ok(Some(fields)),
        }
    }

    /// `at` から `end` の手前までの IPTC の記録を読む。記録は印、記録の番号、項目の番号、2 バイトの長さ、値で、残りが足りなければ
    /// 残りだけを読んで終わる。長さの上の 1 ビットが立てば、下の 15 ビットは長さを持つバイトの数。
    ///
    /// # 契約
    /// - 拒む: 長さを持つバイトが 4 でないか足りないものは `Unmeasured` @test(sake_windowscodecs_core::incoming::photoshop::tests::unmeasured_shapes_are_refused)
    /// - 後: 欄ごとの読み @test(sake_windowscodecs_core::incoming::photoshop::tests::every_measured_segment_is_read_as_on_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn records(&mut self, mut at: u64, end: u64) -> Result<(), Stop> {
        while at < end {
            for _ in 0..3 {
                if at < end {
                    self.read(at, 1)?;
                    at = at.saturating_add(1);
                }
            }
            let left = end.saturating_sub(at);
            if left == 0 {
                return Ok(());
            }
            self.read(at, left.min(2))?;
            if left < 2 {
                return Ok(());
            }
            let length = u16::from_be_bytes(self.bytes(at)?);
            at = at.saturating_add(2);
            let value = if length & 0x8000 == 0 {
                u64::from(length)
            } else {
                if length != 0x8004 || end.saturating_sub(at) < 4 {
                    return Err(Stop::Unmeasured);
                }
                self.read(at, 4)?;
                let long = u32::from_be_bytes(self.bytes(at)?);
                at = at.saturating_add(4);
                u64::from(long)
            };
            let taken = value.min(end.saturating_sub(at));
            if taken > 0 {
                self.read(at, taken)?;
                at = at.saturating_add(taken);
            }
        }
        Ok(())
    }
}
