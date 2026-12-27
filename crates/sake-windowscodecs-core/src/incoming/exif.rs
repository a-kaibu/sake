//! Exif の APP1 の塊の読み手が、TIFF の中身を読む順。
//!
//! Windows 実機で測った (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。初めの IFD の項目の数と次の IFD の位置を読んで
//! から、初めの IFD を読む。IFD は項目の数、項目を順に、次の IFD の位置、4 バイトを超える値を項目の順に読む。GPS の IFD は指す項目の
//! 直後に、Exif の IFD は初めの IFD の値の後に、次の IFD はその後に読む。

use sake_save::Save;

#[cfg(test)]
mod tests;

/// TIFF の見出しが足りない (WINCODEC_ERR_STREAMREAD)。
const SHORT: u32 = 0x8898_2f72;
/// TIFF の見出しが違うか、Exif の IFD が壊れている (WINCODEC_ERR_BADMETADATAHEADER)。
const BAD_HEADER: u32 = 0x8898_2f63;
/// 初めの IFD が中身に収まらない (WINCODEC_ERR_BADIMAGE)。
const BAD_IMAGE: u32 = 0x8898_2f60;
/// 初めの IFD の位置が中身の外 (E_INVALIDARG)。
const INVALID: u32 = 0x8007_0057;
/// Exif の IFD の位置が中身の外 (WINCODEC_ERR_VALUEOUTOFRANGE)。
const OUT_OF_RANGE: u32 = 0x8898_2f05;
/// Exif の IFD が初めの IFD を指す (WINCODEC_ERR_BADHEADER)。
const LOOPED: u32 = 0x8898_2f61;
/// Exif の IFD を指す項目。
const EXIF_POINTER: u16 = 0x8769;
/// GPS の IFD を指す項目。
const GPS_POINTER: u16 = 0x8825;
/// 相互運用の IFD を指す項目。
const INTEROP_POINTER: u16 = 0xa005;
/// 中身を別の読み手が読む項目 (XMP、Photoshop、IPTC)。読む順を測っていない。
const NESTED: [u16; 3] = [0x02bc, 0x8649, 0x83bb];

/// TIFF の中の一度の読み。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Read {
    /// TIFF の先頭からの位置。
    #[save(1)]
    pub at: u32,
    /// 大きさ。
    #[save(2)]
    pub len: u32,
    /// この読みの項目の呼び出しが失敗しても断らないなら、次に読む番目。
    #[save(3, absent = None)]
    pub resume: Option<u32>,
}

/// 読む順と、読んだ後の失敗。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Plan {
    /// TIFF の中の読みの順。
    #[save(1)]
    pub reads: Vec<Read>,
    /// 全部読んだ後で失敗するなら、その HRESULT。
    #[save(2)]
    pub failure: Option<u32>,
}

/// IFD の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// 初めの IFD。
    First,
    /// Exif の IFD。
    Exif,
    /// 次の IFD (縮小した絵)。
    Next,
    /// GPS の IFD。
    Gps,
    /// 相互運用の IFD。
    Interop,
}

/// IFD を読めなかった訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stop {
    /// 測った失敗。
    Failed(u32),
    /// 読む順を測っていない。
    Unmeasured,
}

/// 読んでいる途中。
struct Walk<'a> {
    /// TIFF の中身。
    tiff: &'a [u8],
    /// バイトの順が小さい方からか。
    little: bool,
    /// 読みの順。
    reads: Vec<Read>,
}

/// 読みを一つ足す。位置か大きさが 32 ビットに収まらなければ足さずに偽。
///
/// # 契約
/// - 拒む: 収まらない位置と大きさ @test(sake_windowscodecs_core::incoming::exif::tests::large_positions_are_not_pushed)
/// - 後: 読みが一つ増える @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
///
/// 篩型で絞らない: 位置はどの値でも (拒む)
#[must_use]
pub(super) fn push(reads: &mut Vec<Read>, at: u64, len: u64) -> bool {
    let (Ok(at), Ok(len)) = (u32::try_from(at), u32::try_from(len)) else { return false };
    reads.push(Read { at, len, resume: None });
    true
}

/// TIFF の中身 `tiff` を読む順。測っていない作りなら `None`。
///
/// # 契約
/// - 拒む: 別の読み手の項目と、測っていない指し方と壊れ方は `None` @test(sake_windowscodecs_core::incoming::exif::tests::unmeasured_shapes_are_refused)
/// - 後: Windows の読む順と失敗 @test(sake_windowscodecs_core::incoming::exif::tests::every_measured_file_is_read_as_on_windows) @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows) @test(sake_windowscodecs_core::incoming::exif::tests::broken_files_fail_as_on_windows)
/// - 後: どの読みも中身に収まる @test(sake_windowscodecs_core::incoming::exif::tests::reads_stay_inside_the_data)
///
/// 篩型で絞らない: 中身はどのバイト列でも (拒む)
#[must_use]
pub fn plan(tiff: &[u8]) -> Option<Plan> {
    let mut walk = Walk { tiff, little: true, reads: Vec::new() };
    match walk.file() {
        Ok(()) => Some(Plan { reads: walk.reads, failure: None }),
        Err(Stop::Failed(result)) => Some(Plan { reads: walk.reads, failure: Some(result) }),
        Err(Stop::Unmeasured) => None,
    }
}

/// 項目の型の一つの大きさ。知らない型は 0。
///
/// # 契約
/// - 後: TIFF の型の大きさ @test(sake_windowscodecs_core::incoming::exif::tests::large_values_are_read)
///
/// 篩型で絞らない: 型はどの値でも
const fn unit(kind: u16) -> u64 {
    match kind {
        1 | 2 | 6 | 7 => 1,
        3 | 8 => 2,
        4 | 9 | 11 => 4,
        5 | 10 | 12 => 8,
        _ => 0,
    }
}

/// 項目。
#[derive(Clone, Copy)]
struct Entry {
    /// 番号。
    tag: u16,
    /// 型。
    kind: u16,
    /// 数。
    count: u32,
    /// 値か、値の位置。
    value: u32,
}

impl Entry {
    /// IFD を指す項目なら、その位置。
    ///
    /// # 契約
    /// - 後: LONG か IFD の型の一つの値 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    ///
    /// 篩型で絞らない: 項目はどれでも
    const fn pointer(self) -> Option<u32> {
        if matches!(self.kind, 4 | 13) && self.count == 1 { Some(self.value) } else { None }
    }
}

impl Walk<'_> {
    /// `at` からの `N` バイト。
    ///
    /// # 契約
    /// - 拒む: 中身の外は `None` @test(sake_windowscodecs_core::incoming::exif::tests::broken_files_fail_as_on_windows)
    /// - 後: そのバイト @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn bytes<const N: usize>(&self, at: u64) -> Option<[u8; N]> {
        let Ok(at) = usize::try_from(at) else { return None };
        self.tiff.get(at..)?.first_chunk().copied()
    }

    /// `at` の 2 バイトの数。
    ///
    /// # 契約
    /// - 拒む: 中身の外は `Unmeasured` @test(sake_windowscodecs_core::incoming::exif::tests::unmeasured_shapes_are_refused)
    /// - 後: バイトの順に従った値 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn short(&self, at: u64) -> Result<u16, Stop> {
        let bytes = self.bytes::<2>(at).ok_or(Stop::Unmeasured)?;
        Ok(if self.little { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) })
    }

    /// `at` の 4 バイトの数。
    ///
    /// # 契約
    /// - 拒む: 中身の外は `Unmeasured` @test(sake_windowscodecs_core::incoming::exif::tests::unmeasured_shapes_are_refused)
    /// - 後: バイトの順に従った値 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn long(&self, at: u64) -> Result<u32, Stop> {
        let bytes = self.bytes::<4>(at).ok_or(Stop::Unmeasured)?;
        Ok(if self.little { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) })
    }

    /// 中身の全体を読む順。
    ///
    /// # 契約
    /// - 拒む: [`plan`] の拒むもの
    /// - 後: 見出し、初めの IFD の下調べ、初めの IFD の順 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも (拒む)
    fn file(&mut self) -> Result<(), Stop> {
        let len = self.size();
        if len == 0 {
            return Err(Stop::Failed(SHORT));
        }
        self.read(0, len.min(8))?;
        let header = self.bytes::<8>(0).ok_or(Stop::Failed(SHORT))?;
        self.little = match header.first_chunk::<4>() {
            Some(&[b'I', b'I', 42, 0]) => true,
            Some(&[b'M', b'M', 0, 42]) => false,
            Some(_) | None => return Err(Stop::Failed(BAD_HEADER)),
        };
        let first = self.long(4)?;
        let (count, end) = self.counted(first, Kind::First)?;
        if end.saturating_add(4) > len {
            return Err(Stop::Failed(SHORT));
        }
        self.read(end, 4)?;
        let next = self.long(end)?;
        // Windows は初めの IFD の項目の数をもう一度読む。
        self.read(u64::from(first), 2)?;
        let exif = self.table(first, count, Kind::First)?;
        if let Some(at) = exif {
            if at == first {
                self.read(u64::from(at), 2)?;
                return Err(Stop::Failed(LOOPED));
            }
            let (count, _) = self.counted(at, Kind::Exif)?;
            self.table(at, count, Kind::Exif)?;
        }
        // 中身の外を指す次の IFD は読まない。
        if next != 0 && u64::from(next) < len {
            let (count, _) = self.counted(next, Kind::Next)?;
            self.table(next, count, Kind::Next)?;
        }
        Ok(())
    }

    /// 読みを一つ足す。
    ///
    /// # 契約
    /// - 拒む: [`push`] の拒むものは `Unmeasured` @test(sake_windowscodecs_core::incoming::exif::tests::large_positions_are_not_pushed)
    /// - 後: 読みが一つ増える @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn read(&mut self, at: u64, len: u64) -> Result<(), Stop> {
        if push(&mut self.reads, at, len) { Ok(()) } else { Err(Stop::Unmeasured) }
    }

    /// 中身の大きさ。
    ///
    /// # 契約
    /// - 後: 番目に収まらなければ最大 @test(sake_windowscodecs_core::incoming::exif::tests::reads_stay_inside_the_data)
    ///
    /// 篩型で絞らない: 中身はどのバイト列でも
    fn size(&self) -> u64 {
        match u64::try_from(self.tiff.len()) {
            Ok(len) => len,
            Err(core::num::TryFromIntError { .. }) => u64::MAX,
        }
    }

    /// `at` の IFD の項目の数を読み、項目が中身に収まることを確かめる。数と、項目の後の位置を返す。
    ///
    /// # 契約
    /// - 拒む: 中身の外の位置と、収まらない数は、IFD の種類ごとの失敗 @test(sake_windowscodecs_core::incoming::exif::tests::broken_files_fail_as_on_windows)
    /// - 後: 数の読みが一つ増える @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn counted(&mut self, at: u32, kind: Kind) -> Result<(u16, u64), Stop> {
        let len = self.size();
        let at = u64::from(at);
        if at >= len {
            return Err(match kind {
                Kind::First => Stop::Failed(INVALID),
                Kind::Exif => Stop::Failed(OUT_OF_RANGE),
                Kind::Next | Kind::Gps | Kind::Interop => Stop::Unmeasured,
            });
        }
        // 数の 2 バイトが中身の端をまたぐ形は測っていない。
        if at.saturating_add(2) > len {
            return Err(Stop::Unmeasured);
        }
        self.read(at, 2)?;
        let count = self.short(at)?;
        let end = at.saturating_add(2).saturating_add(u64::from(count).saturating_mul(12));
        if end > len {
            return Err(match kind {
                Kind::First => Stop::Failed(BAD_IMAGE),
                Kind::Exif | Kind::Next | Kind::Gps => Stop::Failed(BAD_HEADER),
                Kind::Interop => Stop::Unmeasured,
            });
        }
        Ok((count, end))
    }

    /// `at` の IFD の項目、次の IFD の位置、値を読む。初めの IFD が指す Exif の IFD の位置を返す。
    ///
    /// # 契約
    /// - 拒む: 別の読み手の項目と、測っていない指し方は `Unmeasured` @test(sake_windowscodecs_core::incoming::exif::tests::unmeasured_shapes_are_refused)
    /// - 後: 項目、次の IFD の位置 (収まれば)、4 バイトを超える値の順 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows) @test(sake_windowscodecs_core::incoming::exif::tests::large_values_are_read)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn table(&mut self, at: u32, count: u16, kind: Kind) -> Result<Option<u32>, Stop> {
        let first = u64::from(at).saturating_add(2);
        let mut entries = Vec::new();
        let mut exif = None;
        for index in 0..count {
            let here = first.saturating_add(u64::from(index).saturating_mul(12));
            self.read(here, 12)?;
            let entry = Entry { tag: self.short(here)?, kind: self.short(here.saturating_add(2))?, count: self.long(here.saturating_add(4))?, value: self.long(here.saturating_add(8))? };
            entries.push(entry);
            if NESTED.contains(&entry.tag) {
                return Err(Stop::Unmeasured);
            }
            let Some(to) = entry.pointer() else { continue };
            match (entry.tag, kind) {
                (EXIF_POINTER, Kind::First) => {
                    if exif.is_some_and(|known| known != to) {
                        return Err(Stop::Unmeasured);
                    }
                    exif = Some(to);
                }
                (GPS_POINTER, Kind::First) => self.inline(to, Kind::Gps)?,
                (INTEROP_POINTER, Kind::Exif) => self.inline(to, Kind::Interop)?,
                (GPS_POINTER, Kind::Exif) => return Err(Stop::Unmeasured),
                _ => {}
            }
        }
        let end = first.saturating_add(u64::from(count).saturating_mul(12));
        let len = self.size();
        if end.saturating_add(4) <= len {
            self.read(end, 4)?;
        } else if kind != Kind::Next {
            return Err(Stop::Unmeasured);
        }
        for entry in entries {
            let size = unit(entry.kind).saturating_mul(u64::from(entry.count));
            let from = u64::from(entry.value);
            // 見出しに重なる値と、中身に収まらない値は読まない。
            if size > 4 && from >= 8 && from.saturating_add(size) <= len {
                self.read(from, size)?;
            }
        }
        Ok(exif)
    }

    /// 指す項目の直後に読む IFD。GPS の IFD は、壊れていてもそこでやめて続ける。
    ///
    /// # 契約
    /// - 拒む: 壊れた相互運用の IFD は `Unmeasured` @test(sake_windowscodecs_core::incoming::exif::tests::unmeasured_shapes_are_refused)
    /// - 後: IFD の読み @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows) @test(sake_windowscodecs_core::incoming::exif::tests::broken_files_fail_as_on_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 位置はどの値でも (拒む)
    fn inline(&mut self, at: u32, kind: Kind) -> Result<(), Stop> {
        if u64::from(at) >= self.size() {
            return if kind == Kind::Gps { Ok(()) } else { Err(Stop::Unmeasured) };
        }
        match self.counted(at, kind) {
            Ok((count, _)) => {
                self.table(at, count, kind)?;
                Ok(())
            }
            Err(Stop::Failed(_)) if kind == Kind::Gps => Ok(()),
            Err(stop) => Err(stop),
        }
    }
}
