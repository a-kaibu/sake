//! セグメントから、始めるときのメモリを作る。

use crate::bytes::{PAGE, length, long, page_after, page_of, word};
use crate::fat::Slice;
use crate::{Fault, Region, Rights};

/// プロセスの番地の終わり (`VM_MAX_USER_PAGE_ADDRESS`)。
pub const END: u64 = 0x7FFF_FFE0_0000;

/// セグメントの権限のビットのうち、意味を持つもの (読み・書き・実行)。
const ALL: u32 = 7;
/// 読みと実行のビット。
const CODE: u32 = 5;
/// 0 の頁だけの範囲を頼むときに、ALL のほかに許されるただ一つのビット (`VM_PROT_IS_MASK`)。
const IS_MASK: u32 = 0x40;
/// 後から読み取り専用にするセグメントの印 (`SG_READ_ONLY`)。
const READ_ONLY: u32 = 0x10;
/// `LC_SEGMENT_64` の、番号と大きさと節の表を除くバイト数と、節の表の一行。
const FIELDS: usize = 64;
const SECTION: usize = 80;

/// `LC_SEGMENT_64` の欄。
struct Segment {
    address: u64,
    size: u64,
    offset: u64,
    bytes: u64,
    most: u32,
    now: u32,
    flags: u32,
}

/// セグメントの欄を読む。
///
/// # 契約
/// - 拒む: 欄か節の表がコマンドに収まらなければ `Fault::Segment`
/// - 後: 欄の値
/// - 失敗: 何も変えない
#[flux_rs::spec(fn(&[u8]) -> Result<Segment, Fault>)]
fn segment(body: &[u8]) -> Result<Segment, Fault> {
    let long = |at: usize| long(body, at).ok_or(Fault::Segment);
    let word = |at: usize| word(body, at).ok_or(Fault::Segment);
    let room = body.len().checked_sub(FIELDS).ok_or(Fault::Segment)?;
    let sections = usize::try_from(word(56)?).ok().and_then(|count| count.checked_mul(SECTION));
    if sections.is_none_or(|sections| sections > room) {
        return Err(Fault::Segment);
    }
    Ok(Segment { address: long(16)?, size: long(24)?, offset: long(32)?, bytes: long(40)?, most: word(48)?, now: word(52)?, flags: word(60)? })
}

/// 作りかけのメモリ。
pub(crate) struct Space<'a> {
    file: &'a [u8],
    slice: Slice,
    slide: u64,
    entry: u64,
    /// これより下には何も置けない。
    pub lowest: u64,
    /// 置いた順の範囲。
    pub regions: Vec<Region<'a>>,
    /// 入口を持つセグメントが、読めて実行できるか。
    pub started: bool,
    /// ファイルの先頭を持つセグメントがあったか。
    pub header: bool,
    /// 印 `READ_ONLY` のセグメントがあったか。
    read_only: bool,
}

impl<'a> Space<'a> {
    /// 何も無いメモリ。`entry` は `slide` だけずらした後の番地。
    ///
    /// # 契約
    /// - 後: 範囲の無いメモリ
    ///
    /// 篩型で絞らない: 番地はどの値でも (持つだけ)
    #[flux_rs::spec(fn(&[u8], Slice, u64, u64) -> Self)]
    pub(crate) const fn new(file: &'a [u8], slice: Slice, slide: u64, entry: u64) -> Self {
        Self { file, slice, slide, entry, lowest: 0, regions: Vec::new(), started: false, header: false, read_only: false }
    }

    /// 一つのセグメントを置く。
    ///
    /// # 契約
    /// - 拒む: 欄が足りない、ファイルの外を指す、ファイルの中で頁に揃わない、置く所が無い、先頭を持つセグメントが二つあるか読んで実行できない、`READ_ONLY` が二つあれば `Fault`
    /// - 後: セグメントの範囲を足し、最初の頁 (page zero) なら `lowest` を上げる @test(every_file_starts_as_on_macos)
    /// - 変える: self
    /// - 失敗: 変えうる self — 拒んだファイルのメモリは捨てる
    #[flux_rs::spec(fn(&mut Self, &[u8]) -> Result<(), Fault>)]
    pub(crate) fn segment(&mut self, body: &[u8]) -> Result<(), Fault> {
        let segment = segment(body)?;
        let end = segment.offset.checked_add(segment.bytes).ok_or(Fault::Segment)?;
        let at = self.slice.at.checked_add(segment.offset).ok_or(Fault::Segment)?;
        if end > self.slice.size || page_of(at) != at {
            return Err(Fault::Segment);
        }
        let start = segment.address.checked_add(self.slide).ok_or(Fault::Space)?;
        if segment.size != 0 {
            if segment.address == 0 && segment.bytes == 0 && (segment.most | segment.now) & ALL == 0 {
                self.raise(page_after(start.checked_add(segment.size).ok_or(Fault::Space)?))?;
            } else {
                self.place(&segment, start, at)?;
            }
        }
        if segment.offset == 0 && segment.bytes != 0 {
            if self.header || segment.now & CODE != CODE {
                return Err(Fault::Header);
            }
            self.header = true;
        }
        Ok(())
    }

    /// 使えない最初の頁 (page zero) を広げる。
    ///
    /// # 契約
    /// - 拒む: `lowest` より下に範囲がある、`lowest` が今より下、または番地の終わり以上なら `Fault::Space`
    /// - 後: `lowest` より下に何も置けない
    /// - 変える: self.lowest
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (上げられなければ Fault)
    #[flux_rs::spec(fn(&mut Self, u64) -> Result<(), Fault>)]
    fn raise(&mut self, lowest: u64) -> Result<(), Fault> {
        let below = self.regions.iter().any(|region| region.start < lowest);
        if below || lowest < self.lowest || lowest >= END {
            return Err(Fault::Space);
        }
        self.lowest = lowest;
        Ok(())
    }

    /// 普通のセグメントを置く: ファイルの頁を全て、その後にセグメントの終わりまで 0 の頁。
    ///
    /// ファイルの頁は、メモリの大きさより多くても全て置く (本物の macOS と同じ)。大きさが番地の
    /// 終わりを回って始まりに戻るセグメントは何も置かず、誤りでもない (これも同じ)。
    ///
    /// # 契約
    /// - 拒む: 置く所が無い、または `READ_ONLY` が二つ目なら `Fault`
    /// - 後: セグメントの範囲があり、入口を持つなら始められるかを決めた
    /// - 変える: self.read_only, self.regions, self.started
    /// - 失敗: 変えうる self.read_only, self.regions — 拒んだファイルのメモリは捨てる
    ///
    /// 篩型で絞らない: 番地はどの値でも (置けなければ Fault)
    #[flux_rs::spec(fn(&mut Self, &Segment, u64, u64) -> Result<(), Fault>)]
    fn place(&mut self, segment: &Segment, start: u64, at: u64) -> Result<(), Fault> {
        if segment.flags & READ_ONLY != 0 {
            if self.read_only {
                return Err(Fault::Segment);
            }
            self.read_only = true;
        }
        let end = start.wrapping_add(segment.size);
        let (first, after) = (page_of(start), page_after(end));
        let size = after.checked_sub(first).ok_or(Fault::Space)?;
        if size == 0 {
            return Ok(());
        }
        let filled = page_after(at.checked_add(segment.bytes).ok_or(Fault::Segment)?).checked_sub(at).ok_or(Fault::Segment)?;
        let rights = Rights::of(segment.now, segment.most);
        let file = self.file;
        if filled != 0 {
            let from = usize::try_from(at).ok().and_then(|at| file.get(at..)).ok_or(Fault::Segment)?;
            let bytes = usize::try_from(filled).ok().and_then(|filled| from.get(..filled)).unwrap_or(from);
            self.add(Region { start: first, size: filled, rights, bytes })?;
        }
        if size > filled {
            // 0 の頁だけは、知らない権限のビットを拒む
            if (segment.now | segment.most) & !(ALL | IS_MASK) != 0 {
                return Err(Fault::Segment);
            }
            let zeros = first.checked_add(filled).ok_or(Fault::Space)?;
            self.add(Region { start: zeros, size: size.saturating_sub(filled), rights, bytes: &[] })?;
        }
        if start <= self.entry && self.entry < end {
            self.started = segment.now & CODE == CODE;
        }
        Ok(())
    }

    /// 範囲を足す。
    ///
    /// # 契約
    /// - 拒む: 他の範囲と重なる、`lowest` より下、または番地の終わりを越えれば `Fault::Space`
    /// - 後: `new` が範囲の最後にある
    /// - 変える: self.regions
    /// - 失敗: 何も変えない
    #[flux_rs::spec(fn(&mut Self, Region) -> Result<(), Fault>)]
    fn add(&mut self, new: Region<'a>) -> Result<(), Fault> {
        let end = new.start.checked_add(new.size).ok_or(Fault::Space)?;
        let taken = self.regions.iter().any(|old| old.start < end && new.start < old.end());
        if taken || new.start < self.lowest || end > END {
            return Err(Fault::Space);
        }
        self.regions.push(new);
        Ok(())
    }

    /// 番地を持つ範囲の権限。
    ///
    /// # 契約
    /// - 拒む: 範囲が無ければ `None`
    /// - 後: `at` を持つ範囲の権限
    ///
    /// 篩型で絞らない: 番地はどの値でも (無ければ None)
    #[flux_rs::spec(fn(&Self, u64) -> Option<Rights>)]
    pub(crate) fn rights(&self, at: u64) -> Option<Rights> {
        let found = self.regions.iter().find(|region| region.start <= at && at < region.end())?;
        Some(found.rights)
    }
}

/// 頭とコマンドを読むのに要る頁がファイルにあるか。カーネルはコマンドの終わりまでの頁を丸ごと読む。
///
/// # 契約
/// - 拒む: プログラムの外か、その頁がファイルの終わりを越えるか、2 GiB を越えれば `None`
/// - 後: プログラムの位置 `from` から `size` バイト
///
/// 篩型で絞らない: 位置はどの値でも (外なら None)
#[flux_rs::spec(fn(&[u8], &Slice, u64, u64) -> Option<&[u8]>)]
pub(crate) fn commands<'a>(file: &'a [u8], slice: &Slice, from: u64, size: u64) -> Option<&'a [u8]> {
    let program = file.get(usize::try_from(slice.at).ok()?..)?;
    let end = from.checked_add(size)?;
    let pages = page_after(end);
    if end > slice.size || pages > length(program)? || pages > u64::from(i32::MAX.unsigned_abs()) {
        return None;
    }
    program.get(usize::try_from(from).ok()?..usize::try_from(end).ok()?)
}

/// 番地 0 の頁が閉じているか。閉じていないプログラムを macOS は始めない。
///
/// # 契約
/// - 後: 番地 0 の頁に何も置けなければ真
///
/// 篩型で絞らない: 番地はどの値でも (比べるだけ)
#[flux_rs::spec(fn(u64) -> bool)]
pub(crate) const fn closed(lowest: u64) -> bool {
    lowest >= PAGE
}
