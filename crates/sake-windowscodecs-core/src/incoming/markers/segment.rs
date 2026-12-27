//! 読み手を持つ塊と、塊ごとの読み手が読む項目。

use sake_save::Save;

use super::*;

/// 読み越えた直後に流れを先に読む塊の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Probe {
    /// APP2: 長さの語と塊の全体を読む。
    #[save(1)]
    App2,
    /// Photoshop でない APP13: 中身の先頭の 10 バイトを読む。
    #[save(2)]
    App13,
}

/// 同じ読み手がまとめて読む、二つ目以降の ICC の塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Later {
    /// 印の位置。
    #[save(1)]
    pub(super) at: u64,
    /// 長さの語の値。
    #[save(2)]
    pub(super) len: u32,
}

/// 読み手を持つ塊。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Segment {
    /// 印の位置。
    #[save(1)]
    pub(super) at: u64,
    /// 長さの語の値。
    #[save(2)]
    pub(super) len: u32,
    /// JFIF の塊なら、縮小した絵の横と縦の画素の数。ほかの塊は `None`。
    #[save(3)]
    pub(super) jfif: Option<(u8, u8)>,
    /// 読み手が中身を知らない APPn の塊。JFIF でもこれでもなければ COM の塊。
    #[save(4, absent = false)]
    pub(super) unknown: bool,
    /// 読み越えた直後に先に読む塊なら、その種類。
    #[save(5, absent = None)]
    pub(super) probe: Option<Probe>,
    /// ICC の色の情報の塊か。
    #[save(6, absent = false)]
    pub(super) profile: bool,
    /// この塊の読み手がまとめて読む、後の ICC の塊 (ファイルの順)。
    #[save(7, absent = Vec::new())]
    pub(super) later: Vec<Later>,
    /// Exif の APP1 の塊なら、TIFF の中身を読む順。
    #[save(8, absent = None)]
    pub(super) exif: Option<Plan>,
    /// Photoshop の APP13 の塊なら、長さの語と先頭の後に読む順 (位置は塊の印から)。
    #[save(9, absent = None)]
    pub(super) photoshop: Option<Plan>,
    /// XMP の APP1 の塊なら、XMP の中身の大きさ。
    #[save(10, absent = None)]
    pub(super) xmp: Option<u32>,
    /// XMP の読み手が断る中身なら、その読みの順と答え。
    #[save(11, absent = None)]
    pub(super) reading: Option<xmp::Reading>,
}

impl Segment {
    /// 塊の終わりの位置。
    ///
    /// # 契約
    /// - 後: 印と長さの後 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    pub(super) fn end(&self) -> u64 {
        self.at.saturating_add(u64::from(self.len)).saturating_add(2)
    }

    /// 読み越えて位置を聞くまでに読んでいる必要のある所。APPn は長さの語まで (本文は読み越す)、COM は塊の終わり。
    ///
    /// # 契約
    /// - 後: 長さの語の後か塊の終わり @test(sake_windowscodecs_core::incoming::markers::tests::a_long_header_is_read_as_it_is_passed) @test(sake::guests wicjpgapp::the_default_host_matches_windows)
    pub(super) fn passed(&self) -> u64 {
        if self.commented() { self.end() } else { self.at.saturating_add(4) }
    }

    /// COM の塊か。
    ///
    /// # 契約
    /// - 後: JFIF でも Exif でも Photoshop でも XMP でも中身を知らない APPn でもなければ真 @test(sake_windowscodecs_core::incoming::markers::tests::a_segment_that_straddles_a_read_is_passed_at_its_length)
    pub(super) const fn commented(&self) -> bool {
        self.jfif.is_none() && !self.unknown && self.exif.is_none() && self.photoshop.is_none() && self.xmp.is_none()
    }

    /// 読み越えた直後の読みの `index` 番目の呼び出し。`saved` は読みの前の流れの位置。尽きれば `None`。
    ///
    /// # 契約
    /// - 拒む: 先に読まない塊と、尽きた番は `None` @test(sake_windowscodecs_core::incoming::markers::tests::profiles::app2_and_app13_are_read_as_they_are_passed)
    /// - 後: Windows の読む順の呼び出し @test(sake::guests wicjpgpre::the_default_host_matches_windows)
    pub(super) fn probed(&self, index: u32, saved: u64) -> Option<Ask> {
        let whole = self.len.saturating_add(2);
        match (self.probe?, index) {
            (Probe::App2 | Probe::App13, 0) | (Probe::App2, 1) => Some(Ask::Here),
            (Probe::App2, 2) => Some(Ask::Go { at: self.at.saturating_add(2) }),
            (Probe::App2, 3) => Some(Ask::Read { len: 2 }),
            (Probe::App2, 4 | 7) | (Probe::App13, 3) => Some(Ask::Back { at: saved }),
            (Probe::App2, 5) => Some(Ask::Back { at: self.at }),
            (Probe::App2, 6) => Some(Ask::Read { len: whole }),
            (Probe::App13, 1) => Some(Ask::Back { at: self.at.saturating_add(4) }),
            (Probe::App13, 2) => Some(Ask::Read { len: 10 }),
            (Probe::App2 | Probe::App13, _) => None,
        }
    }

    /// `index` 番目の項目。
    ///
    /// # 契約
    /// - 後: Windows の読む順の項目。縮小した絵の無い JFIF の塊は、五つ目が読まない項目 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows) @test(sake::guests wicjpgload::the_default_host_matches_windows)
    pub(super) fn piece(&self, index: u32) -> Piece {
        let read = |offset, len| Piece::Read(vec![Stretch { at: self.at.saturating_add(offset), len }]);
        if self.unknown {
            return self.whole_piece(index);
        }
        if let Some(plan) = &self.exif {
            return self.exif_piece(plan, index);
        }
        if let Some(packet) = self.xmp {
            return self.xmp_piece(packet, index);
        }
        if let Some(plan) = &self.photoshop {
            return self.photoshop_piece(plan, index);
        }
        let head = self.len.saturating_add(2).min(FIRST);
        match (self.jfif, index) {
            (_, 0) | (None, 2) => read(2, 2),
            (_, 1) => read(0, head),
            (Some(_), 2) => read(4, 5),
            (Some(_), 3) => read(9, 9),
            (Some((wide, high)), 4) => match u32::from(wide).saturating_mul(u32::from(high)).saturating_mul(3) {
                0 => Piece::Empty,
                pixels => read(18, pixels),
            },
            (None, 3) => read(4, self.len.saturating_sub(2)),
            (Some(_) | None, _) => Piece::End,
        }
    }

    /// Exif の塊の `index` 番目の項目。長さの語、先頭の 33 バイトまで、`Exif` の印の順に読み、後は TIFF の中身を `plan` の順に読む。
    /// TIFF の中身が無ければ、四つ目は読まない項目。
    ///
    /// # 契約
    /// - 後: Windows の読む順の項目 @test(sake_windowscodecs_core::incoming::markers::tests::applications::an_exif_segment_is_read_by_its_plan) @test(sake::guests wicjpgexif::the_default_host_matches_windows)
    pub(super) fn exif_piece(&self, plan: &Plan, index: u32) -> Piece {
        let read = |offset, len| Piece::Read(vec![Stretch { at: self.at.saturating_add(offset), len }]);
        match index {
            0 => read(2, 2),
            1 => read(0, self.len.saturating_add(2).min(FIRST)),
            2 => read(4, 6),
            3 if plan.reads.is_empty() => Piece::Empty,
            _ => match usize::try_from(index.saturating_sub(3)).ok().and_then(|at| plan.reads.get(at)) {
                Some(part) => read(TIFF.saturating_add(u64::from(part.at)), part.len),
                None => Piece::End,
            },
        }
    }

    /// Photoshop の塊の `index` 番目の項目。長さの語、先頭の 33 バイトまで、後は `plan` の順に読む。
    ///
    /// # 契約
    /// - 後: Windows の読む順の項目 @test(sake::guests wicjpgphot::the_default_host_matches_windows)
    pub(super) fn photoshop_piece(&self, plan: &Plan, index: u32) -> Piece {
        let read = |offset, len| Piece::Read(vec![Stretch { at: self.at.saturating_add(offset), len }]);
        match index {
            0 => read(2, 2),
            1 => read(0, self.len.saturating_add(2).min(FIRST)),
            _ => match usize::try_from(index.saturating_sub(2)).ok().and_then(|at| plan.reads.get(at)) {
                Some(part) => read(u64::from(part.at), part.len),
                None => Piece::End,
            },
        }
    }

    /// 読み手が項目を全部読んだ後で失敗する塊なら、その HRESULT。
    ///
    /// # 契約
    /// - 後: Exif と Photoshop は読む順の失敗、XMP は中身の断り @test(sake_windowscodecs_core::incoming::markers::tests::applications::an_exif_segment_is_read_by_its_plan) @test(sake_windowscodecs_core::incoming::markers::tests::applications::a_broken_xmp_segment_is_refused_after_its_reads)
    pub(super) fn failure(&self) -> Option<u32> {
        self.exif.as_ref().or(self.photoshop.as_ref()).and_then(|plan| plan.failure).or_else(|| self.reading.as_ref().and_then(|reading| reading.failure))
    }

    /// XMP の塊の `index` 番目の項目。長さの語、先頭の 33 バイトまで、後は中身の読みの順。中身の先頭は 76 バイトまで、全体は
    /// 先頭の 4092 バイトと残りの順に読み、位置だけを聞く項目が挟まる。開けない中身は順が違う ([`xmp::Reading`])。
    ///
    /// # 契約
    /// - 後: Windows の読む順の項目 @test(sake_windowscodecs_core::incoming::markers::tests::applications::an_xmp_segment_is_read_twice) @test(sake_windowscodecs_core::incoming::markers::tests::applications::a_broken_xmp_segment_is_refused_after_its_reads) @test(sake::guests wicjpgxmp::the_default_host_matches_windows)
    pub(super) fn xmp_piece(&self, packet: u32, index: u32) -> Piece {
        let read = |offset, len| Piece::Read(vec![Stretch { at: self.at.saturating_add(offset), len }]);
        let start = u64::from(self.len).saturating_add(2).saturating_sub(u64::from(packet));
        match index {
            0 => return read(2, 2),
            1 => return read(0, self.len.saturating_add(2).min(FIRST)),
            _ => {}
        }
        let Some(reading) = &self.reading else { return Piece::End };
        let mut at = index.saturating_sub(2);
        if packet == 0 {
            return if at < EMPTY_ASKS { Piece::Empty } else { Piece::End };
        }
        if at == 0 {
            return read(start, packet.min(xmp::PEEK));
        }
        at = at.saturating_sub(1);
        let parts = if packet > xmp::FIRST_PART { 2 } else { 1 };
        for &asks in &reading.passes {
            if at == 0 {
                return read(start, packet.min(xmp::FIRST_PART));
            }
            if at < parts {
                return read(start.saturating_add(u64::from(xmp::FIRST_PART)), packet.saturating_sub(xmp::FIRST_PART));
            }
            at = at.saturating_sub(parts);
            if at < u32::from(asks) {
                return Piece::Empty;
            }
            at = at.saturating_sub(u32::from(asks));
        }
        Piece::End
    }

    /// 中身を知らない塊の `index` 番目の項目。まとめて読む ICC の塊は、それぞれの長さの語、先頭から合わせて 33 バイトまで、
    /// それぞれの全体の順。
    ///
    /// # 契約
    /// - 後: 塊が一つなら長さの語、先頭、全体 @test(sake_windowscodecs_core::incoming::markers::tests::unknown_segments_are_read_whole) @test(sake_windowscodecs_core::incoming::markers::tests::profiles::split_profiles_are_read_by_one_reader) @test(sake::guests wicjpgiccm::the_default_host_matches_windows)
    pub(super) fn whole_piece(&self, index: u32) -> Piece {
        let segments: Vec<Later> = core::iter::once(Later { at: self.at, len: self.len }).chain(self.later.iter().copied()).collect();
        let Ok(index) = usize::try_from(index) else { return Piece::End };
        if let Some(segment) = segments.get(index) {
            return Piece::Read(vec![Stretch { at: segment.at.saturating_add(2), len: 2 }]);
        }
        match index.checked_sub(segments.len()) {
            Some(0) => {
                let mut room = FIRST;
                let mut spans = Vec::new();
                for segment in segments {
                    let len = segment.len.saturating_add(2).min(room);
                    if len > 0 {
                        spans.push(Stretch { at: segment.at, len });
                    }
                    room = room.saturating_sub(len);
                }
                Piece::Read(spans)
            }
            Some(1) => Piece::Read(segments.iter().map(|segment| Stretch { at: segment.at, len: segment.len.saturating_add(2) }).collect()),
            Some(_) | None => Piece::End,
        }
    }

    /// `index` 番目の項目が、移った位置を受け取るか: 一つ目の項目と、まとめて読む塊の長さの語の項目。
    ///
    /// # 契約
    /// - 後: 後の塊の数までの項目 @test(sake_windowscodecs_core::incoming::markers::tests::profiles::split_profiles_are_read_by_one_reader)
    pub(super) fn goes(&self, index: u32) -> bool {
        usize::try_from(index).is_ok_and(|index| index <= self.later.len())
    }
}

/// 流れの中の読む範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Stretch {
    /// 始まる位置。
    pub(super) at: u64,
    /// 読む大きさ。
    pub(super) len: u32,
}

/// 塊の読み手の項目。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Piece {
    /// 範囲を順に読む。範囲の間では覚えた位置へ戻らない。
    Read(Vec<Stretch>),
    /// 位置を聞いて戻るだけで、読まない。
    Empty,
    /// 項目が尽きた。
    End,
}
