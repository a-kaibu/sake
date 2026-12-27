//! TIFF の表を順にたどって、読む所を並べる。

use super::*;

impl Walk<'_> {
    /// `at` からの `N` バイト。
    ///
    /// # 契約
    /// - 拒む: 中身の外は `None` @test(sake_windowscodecs_core::incoming::exif::tests::broken_files_fail_as_on_windows)
    /// - 後: そのバイト @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    pub(super) fn bytes<const N: usize>(&self, at: u64) -> Option<[u8; N]> {
        let Ok(at) = usize::try_from(at) else { return None };
        self.tiff.get(at..)?.first_chunk().copied()
    }

    /// `at` の 2 バイトの数。
    ///
    /// # 契約
    /// - 拒む: 中身の外は `Unmeasured` @test(sake_windowscodecs_core::incoming::exif::tests::unmeasured_shapes_are_refused)
    /// - 後: バイトの順に従った値 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    pub(super) fn short(&self, at: u64) -> Result<u16, Stop> {
        let bytes = self.bytes::<2>(at).ok_or(Stop::Unmeasured)?;
        Ok(if self.little { u16::from_le_bytes(bytes) } else { u16::from_be_bytes(bytes) })
    }

    /// `at` の 4 バイトの数。
    ///
    /// # 契約
    /// - 拒む: 中身の外は `Unmeasured` @test(sake_windowscodecs_core::incoming::exif::tests::unmeasured_shapes_are_refused)
    /// - 後: バイトの順に従った値 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    pub(super) fn long(&self, at: u64) -> Result<u32, Stop> {
        let bytes = self.bytes::<4>(at).ok_or(Stop::Unmeasured)?;
        Ok(if self.little { u32::from_le_bytes(bytes) } else { u32::from_be_bytes(bytes) })
    }

    /// 中身の全体を読む順。
    ///
    /// # 契約
    /// - 拒む: [`plan`] の拒むもの
    /// - 後: 見出し、初めの IFD の下調べ、初めの IFD の順 @test(sake_windowscodecs_core::incoming::exif::tests::ifds_are_read_in_the_order_of_windows)
    pub(super) fn file(&mut self) -> Result<(), Stop> {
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
    pub(super) fn read(&mut self, at: u64, len: u64) -> Result<(), Stop> {
        if push(&mut self.reads, at, len) { Ok(()) } else { Err(Stop::Unmeasured) }
    }

    /// 中身の大きさ。
    ///
    /// # 契約
    /// - 後: 番目に収まらなければ最大 @test(sake_windowscodecs_core::incoming::exif::tests::reads_stay_inside_the_data)
    pub(super) fn size(&self) -> u64 {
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
    pub(super) fn counted(&mut self, at: u32, kind: Kind) -> Result<(u16, u64), Stop> {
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
    pub(super) fn table(&mut self, at: u32, count: u16, kind: Kind) -> Result<Option<u32>, Stop> {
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
    pub(super) fn inline(&mut self, at: u32, kind: Kind) -> Result<(), Stop> {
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
