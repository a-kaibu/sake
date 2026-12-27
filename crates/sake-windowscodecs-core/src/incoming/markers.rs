//! WICDecodeMetadataCacheOnLoad でゲームの流れの JPEG のデコーダーを作るときの、見出しを読んだ後の呼び順。
//!
//! Windows は先頭へ移って見出しを読み直し、APPn と COM の塊を読み越えるたびに位置を聞く。塊があれば、塊ごとの読み手が項目の
//! たびに位置を聞き、移り、読み、戻る (docs/measured/windowscodecs.md の「ゲストの作った流れの JPEG」)。

use sake_save::Save;

use super::exif::{self, Plan};
use super::jpeg::Jpeg;
use super::photoshop;
use super::xmp;
use super::scan::chunk;
use super::{Answer, Ask};

#[cfg(test)]
mod tests;

/// 読み直しの失敗 (WINCODEC_ERR_BADIMAGE)。
const BAD_IMAGE: u32 = 0x8898_2f60;
/// APP1 の印。
const APP1: u8 = 0xe1;
/// Exif の APP1 の中身の始まり。
const EXIF: &[u8] = b"Exif\0\0";
/// XMP の APP1 の中身の始まり。
const XMP: &[u8] = b"http://ns.adobe.com/xap/1.0/\0";
/// Photoshop でない APP13 と同じに読む、`Photoshop` の名乗りだけの中身。
const BARE: &[u8] = b"Photoshop ";
/// Photoshop の APP13 の中身の始まり。
const PHOTOSHOP: [&[u8]; 2] = [b"Photoshop 3.0\0", b"Photoshop 2.5\0"];
/// TIFF の中身の、塊の印からの位置。
const TIFF: u64 = 10;
/// COM の印。
const COMMENT: u8 = 0xfe;
/// APP0 の印。
const APP0: u8 = 0xe0;
/// ICC の色の情報の APP2 の中身の始まり。
const PROFILE: &[u8] = b"ICC_PROFILE\0";
/// APP2 の印。
const APP2: u8 = 0xe2;
/// APP13 の印。
const APP13: u8 = 0xed;
/// APP14 の印。Adobe の塊でもほかの中身でも、読み手の前に見出しをもう一度読ませる。
const APP14: u8 = 0xee;
/// 二つ目の項目で読む、塊の頭の大きさの上限。
const FIRST: u32 = 33;

/// 読み越えた直後に流れを先に読む塊の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Probe {
    /// APP2: 長さの語と塊の全体を読む。
    #[save(1)]
    App2,
    /// Photoshop でない APP13: 中身の先頭の 10 バイトを読む。
    #[save(2)]
    App13,
}

/// 同じ読み手がまとめて読む、二つ目以降の ICC の塊。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Later {
    /// 印の位置。
    #[save(1)]
    at: u64,
    /// 長さの語の値。
    #[save(2)]
    len: u32,
}

/// 読み手を持つ塊。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
struct Segment {
    /// 印の位置。
    #[save(1)]
    at: u64,
    /// 長さの語の値。
    #[save(2)]
    len: u32,
    /// JFIF の塊なら、縮小した絵の横と縦の画素の数。ほかの塊は `None`。
    #[save(3)]
    jfif: Option<(u8, u8)>,
    /// 読み手が中身を知らない APPn の塊。JFIF でもこれでもなければ COM の塊。
    #[save(4, absent = false)]
    unknown: bool,
    /// 読み越えた直後に先に読む塊なら、その種類。
    #[save(5, absent = None)]
    probe: Option<Probe>,
    /// ICC の色の情報の塊か。
    #[save(6, absent = false)]
    profile: bool,
    /// この塊の読み手がまとめて読む、後の ICC の塊 (ファイルの順)。
    #[save(7, absent = Vec::new())]
    later: Vec<Later>,
    /// Exif の APP1 の塊なら、TIFF の中身を読む順。
    #[save(8, absent = None)]
    exif: Option<Plan>,
    /// Photoshop の APP13 の塊なら、長さの語と先頭の後に読む順 (位置は塊の印から)。
    #[save(9, absent = None)]
    photoshop: Option<Plan>,
    /// XMP の APP1 の塊なら、XMP の中身の大きさ。
    #[save(10, absent = None)]
    xmp: Option<u32>,
    /// XMP の読み手が断る中身なら、その読みの順と答え。
    #[save(11, absent = None)]
    fault: Option<xmp::Fault>,
}

impl Segment {
    /// 塊の終わりの位置。
    ///
    /// # 契約
    /// - 後: 印と長さの後 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    fn end(&self) -> u64 {
        self.at.saturating_add(u64::from(self.len)).saturating_add(2)
    }

    /// 読み越えて位置を聞くまでに読んでいる必要のある所。APPn は長さの語まで (本文は読み越す)、COM は塊の終わり。
    ///
    /// # 契約
    /// - 後: 長さの語の後か塊の終わり @test(sake_windowscodecs_core::incoming::markers::tests::a_long_header_is_read_as_it_is_passed) @test(sake::guests wicjpgapp::the_default_host_matches_windows)
    fn passed(&self) -> u64 {
        if self.commented() { self.end() } else { self.at.saturating_add(4) }
    }

    /// COM の塊か。
    ///
    /// # 契約
    /// - 後: JFIF でも Exif でも Photoshop でも XMP でも中身を知らない APPn でもなければ真 @test(sake_windowscodecs_core::incoming::markers::tests::a_segment_that_straddles_a_read_is_passed_at_its_length)
    const fn commented(&self) -> bool {
        self.jfif.is_none() && !self.unknown && self.exif.is_none() && self.photoshop.is_none() && self.xmp.is_none()
    }

    /// 読み越えた直後の読みの `index` 番目の呼び出し。`saved` は読みの前の流れの位置。尽きれば `None`。
    ///
    /// # 契約
    /// - 拒む: 先に読まない塊と、尽きた番は `None` @test(sake_windowscodecs_core::incoming::markers::tests::app2_and_app13_are_read_as_they_are_passed)
    /// - 後: Windows の読む順の呼び出し @test(sake::guests wicjpgpre::the_default_host_matches_windows)
    fn probed(&self, index: u32, saved: u64) -> Option<Ask> {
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
    fn piece(&self, index: u32) -> Piece {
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
    /// - 後: Windows の読む順の項目 @test(sake_windowscodecs_core::incoming::markers::tests::an_exif_segment_is_read_by_its_plan) @test(sake::guests wicjpgexif::the_default_host_matches_windows)
    fn exif_piece(&self, plan: &Plan, index: u32) -> Piece {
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
    fn photoshop_piece(&self, plan: &Plan, index: u32) -> Piece {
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
    /// - 後: Exif と Photoshop は読む順の失敗、XMP は中身の断り @test(sake_windowscodecs_core::incoming::markers::tests::an_exif_segment_is_read_by_its_plan) @test(sake_windowscodecs_core::incoming::markers::tests::a_broken_xmp_segment_is_refused_after_its_reads)
    fn failure(&self) -> Option<u32> {
        self.exif.as_ref().or(self.photoshop.as_ref()).and_then(|plan| plan.failure).or_else(|| self.fault.map(|fault| fault.failure))
    }

    /// XMP の塊の `index` 番目の項目。長さの語、先頭の 33 バイトまで、後は中身の読みの順。中身の先頭は 76 バイトまで、全体は
    /// 先頭の 4092 バイトと残りの順に読み、位置だけを聞く項目が挟まる。開けない中身は順が違う ([`xmp::Shape`])。
    ///
    /// # 契約
    /// - 後: Windows の読む順の項目 @test(sake_windowscodecs_core::incoming::markers::tests::an_xmp_segment_is_read_twice) @test(sake_windowscodecs_core::incoming::markers::tests::a_broken_xmp_segment_is_refused_after_its_reads) @test(sake::guests wicjpgxmp::the_default_host_matches_windows)
    fn xmp_piece(&self, packet: u32, index: u32) -> Piece {
        let read = |offset, len| Piece::Read(vec![Stretch { at: self.at.saturating_add(offset), len }]);
        let start = u64::from(self.len).saturating_add(2).saturating_sub(u64::from(packet));
        match index {
            0 => return read(2, 2),
            1 => return read(0, self.len.saturating_add(2).min(FIRST)),
            _ => {}
        }
        // `false` は全体を一度読む項目、`true` は位置だけを聞く項目。
        let asks: &[bool] = match self.fault.map(|fault| fault.shape) {
            None | Some(xmp::Shape::Once) => &[false, true],
            Some(xmp::Shape::Short) => &[false, true, true],
            Some(xmp::Shape::Nothing) => &[true; 11],
            Some(xmp::Shape::Broken) => &[false, false, true, false, false, true, false],
            Some(xmp::Shape::Wide) => &[false; 5],
        };
        let mut at = index.saturating_sub(2);
        if packet > 0 {
            if at == 0 {
                return read(start, packet.min(xmp::PEEK));
            }
            at = at.saturating_sub(1);
        }
        let parts = if packet > xmp::FIRST_PART { 2 } else { 1 };
        for &ask in asks {
            let items = if ask { 1 } else { parts };
            if at >= items {
                at = at.saturating_sub(items);
                continue;
            }
            return match (ask, at) {
                (true, _) => Piece::Empty,
                (false, 0) => read(start, packet.min(xmp::FIRST_PART)),
                (false, _) => read(start.saturating_add(u64::from(xmp::FIRST_PART)), packet.saturating_sub(xmp::FIRST_PART)),
            };
        }
        Piece::End
    }

    /// 中身を知らない塊の `index` 番目の項目。まとめて読む ICC の塊は、それぞれの長さの語、先頭から合わせて 33 バイトまで、
    /// それぞれの全体の順。
    ///
    /// # 契約
    /// - 後: 塊が一つなら長さの語、先頭、全体 @test(sake_windowscodecs_core::incoming::markers::tests::unknown_segments_are_read_whole) @test(sake_windowscodecs_core::incoming::markers::tests::split_profiles_are_read_by_one_reader) @test(sake::guests wicjpgiccm::the_default_host_matches_windows)
    fn whole_piece(&self, index: u32) -> Piece {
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
    /// - 後: 後の塊の数までの項目 @test(sake_windowscodecs_core::incoming::markers::tests::split_profiles_are_read_by_one_reader)
    fn goes(&self, index: u32) -> bool {
        usize::try_from(index).is_ok_and(|index| index <= self.later.len())
    }
}

/// 流れの中の読む範囲。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stretch {
    /// 始まる位置。
    at: u64,
    /// 読む大きさ。
    len: u32,
}

/// 塊の読み手の項目。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Piece {
    /// 範囲を順に読む。範囲の間では覚えた位置へ戻らない。
    Read(Vec<Stretch>),
    /// 位置を聞いて戻るだけで、読まない。
    Empty,
    /// 項目が尽きた。
    End,
}

/// APPn の塊の読み手。測っていない読み方なら `None`。APP0 の JFIF は JFIF の読み手、中身を知らない塊は共通の読み手。
///
/// APP2 と APP14 の塊と、Photoshop でない APP13 の塊は、中身を知らない塊と同じ項目を読む。APP1 の Exif の塊は TIFF の
/// 読み手、Photoshop の APP13 は Photoshop の読み手、XMP の APP1 は XMP の読み手。二つ以上の ICC の APP2 は [`segments`] が拒む。
///
/// # 契約
/// - 拒む: 上の塊と、短い JFIF は `None` @test(sake_windowscodecs_core::incoming::markers::tests::other_segments_are_not_measured)
/// - 後: JFIF か Exif か中身を知らない塊 @test(sake_windowscodecs_core::incoming::markers::tests::an_exif_segment_is_read_by_its_plan) @test(sake_windowscodecs_core::incoming::markers::tests::unknown_segments_are_read_whole) @test(sake::guests wicjpgload::the_default_host_matches_windows)
fn application(marker: u8, whole: &[u8], at: u64, len: u32) -> Option<Segment> {
    let body = whole.get(4..)?;
    let unknown = Segment { at, len, jfif: None, unknown: true, probe: None, profile: false, later: Vec::new(), exif: None, photoshop: None, xmp: None, fault: None };
    match marker {
        APP0 if body.starts_with(b"JFIF\0") => {
            let &[_, _, _, _, _, _, _, _, _, _, _, _, wide, high] = body.first_chunk()?;
            Some(Segment { jfif: Some((wide, high)), unknown: false, ..unknown })
        }
        APP1 if body == b"Exif\0" => None,
        APP1 if body.starts_with(XMP) => {
            let packet = body.get(XMP.len()..)?;
            Some(Segment { xmp: Some(u32::try_from(packet.len()).ok()?), fault: xmp::fault(packet), unknown: false, ..unknown })
        }
        APP1 if body.starts_with(EXIF) => {
            let plan = exif::plan(body.get(EXIF.len()..)?)?;
            Some(Segment { exif: Some(plan), unknown: false, ..unknown })
        }
        APP2 => Some(Segment { probe: Some(Probe::App2), profile: body.starts_with(PROFILE), ..unknown }),
        APP13 if body.starts_with(BARE) && body != BARE => {
            if !PHOTOSHOP.iter().any(|name| body.starts_with(name)) {
                return None;
            }
            let plan = photoshop::plan(whole)?;
            Some(Segment { probe: Some(Probe::App13), photoshop: Some(plan), unknown: false, ..unknown })
        }
        APP13 => Some(Segment { probe: Some(Probe::App13), ..unknown }),
        _ => Some(unknown),
    }
}

/// ICC の塊の番号と総数 `numbers` (ファイルの順) から、一つの読み手にまとめるかを返す。
///
/// # 契約
/// - 拒む: 一つより多い塊で、総数 2 以上で番号が違うものでも、全て 1/1 でもない並びは `None` @test(sake_windowscodecs_core::incoming::markers::tests::other_segments_are_not_measured)
/// - 後: まとめるのは総数 2 以上で番号の違う塊 @test(sake_windowscodecs_core::incoming::markers::tests::split_profiles_are_read_by_one_reader) @test(sake::guests wicjpgiccm::the_default_host_matches_windows)
fn grouped(numbers: &[Option<[u8; 2]>]) -> Option<bool> {
    if numbers.len() < 2 {
        return Some(false);
    }
    let numbers: Vec<[u8; 2]> = numbers.iter().copied().collect::<Option<_>>()?;
    let distinct = numbers.iter().enumerate().all(|(at, [number, _])| numbers.iter().skip(at.saturating_add(1)).all(|[other, _]| other != number));
    if distinct && numbers.iter().all(|[_, total]| *total >= 2) {
        Some(true)
    } else if numbers.iter().all(|pair| *pair == [1, 1]) {
        Some(false)
    } else {
        None
    }
}

/// 読み手を持つ塊と、走査の見出しの終わり。
#[derive(Debug)]
struct Listed {
    /// ファイルの順の塊。
    segments: Vec<Segment>,
    /// 走査の見出しの終わり。
    end: u64,
    /// APP14 の塊があるか。
    adobe: bool,
    /// ICC の塊を一つの読み手にまとめるか。
    grouped: bool,
}

/// 見出しの中の、読み手を持つ塊と、走査の見出しの終わり。読み順を測っていない並びは `None`。
///
/// # 契約
/// - 拒む: [`application`] の拒む APPn、空の COM、壊れた並びは `None` @test(sake_windowscodecs_core::incoming::markers::tests::other_segments_are_not_measured)
/// - 後: ファイルの順の塊 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
fn segments(head: &[u8]) -> Option<Listed> {
    let mut found = Vec::new();
    let mut adobe = false;
    let mut profiles = Vec::new();
    let mut at = 2_usize;
    loop {
        let &[0xff, marker, high, low] = head.get(at..)?.first_chunk()? else { return None };
        let len = u32::from(u16::from_be_bytes([high, low]));
        let end = at.checked_add(usize::try_from(len).ok()?)?.checked_add(2)?;
        let place = u64::try_from(at).ok()?;
        match marker {
            0xda => return Some(Listed { segments: found, end: u64::try_from(end).ok()?, adobe, grouped: grouped(&profiles)? }),
            COMMENT if len > 2 => found.push(Segment { at: place, len, jfif: None, unknown: false, probe: None, profile: false, later: Vec::new(), exif: None, photoshop: None, xmp: None, fault: None }),
            COMMENT => return None,
            0xe0..=0xef => {
                let body = head.get(at.checked_add(4)?..end)?;
                adobe |= marker == APP14;
                if marker == APP2 && body.starts_with(PROFILE) {
                    profiles.push(body.get(PROFILE.len()..).and_then(<[u8]>::first_chunk::<2>).copied());
                }
                let segment = application(marker, head.get(at..end)?, place, len)?;
                // 二つ以上の Photoshop の塊は測っていない。
                if segment.photoshop.is_some() && found.iter().any(|known: &Segment| known.photoshop.is_some()) {
                    return None;
                }
                found.push(segment);
            }
            _ => {}
        }
        at = end;
    }
}

/// 次にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Marked {
    /// 流れを呼ぶ。
    Ask(Ask),
    /// 読み終えた。
    Done,
    /// 始まりへ戻して参照を返し、この HRESULT で断る。
    Failed(u32),
    /// 読み順を測っていない。
    Unmeasured,
}

/// 直前の呼び出し。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Step {
    /// 先頭へ移った。
    #[save(1)]
    Rewound,
    /// 見出しを読んだ。
    #[save(2)]
    Read,
    /// 塊を読み越えた後で、もう一度先頭へ移った。
    #[save(11)]
    Reloading,
    /// 塊を読み越えて位置を聞いた。
    #[save(3)]
    Passed,
    /// 読み越えた塊の先の読みの `index` 番目を呼んだ。
    #[save(12)]
    Probing {
        /// 呼び出しの番。
        #[save(1)]
        index: u32,
    },
    /// 塊の読み手が位置を聞いた。
    #[save(4)]
    Opened,
    /// 項目の前に位置を聞いた。
    #[save(5)]
    Placed,
    /// 項目へ移った。
    #[save(6)]
    Moved,
    /// 項目を読んだ。
    #[save(7)]
    Taken,
    /// 項目の後で戻った。
    #[save(8)]
    Returned,
    /// 塊の読み手が終わりに戻った。
    #[save(9)]
    Left,
    /// 失敗の後の戻り。あと `left` 回戻ってから `result` で断る。
    #[save(10)]
    Abandoned {
        /// 断りの HRESULT。
        #[save(1)]
        result: u32,
        /// 残りの戻りの数。
        #[save(2)]
        left: u32,
    },
}

/// 見出しを読み直して、塊の読み手が項目を読む途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Markers {
    /// 読み終えていた見出しのバイト。
    #[save(1)]
    head: Vec<u8>,
    /// 呼ばれたときの流れの位置。
    #[save(2)]
    base: u64,
    /// 流れの大きさ。
    #[save(3)]
    size: u64,
    /// 読み手を持つ塊。
    #[save(4)]
    segments: Vec<Segment>,
    /// 走査の見出しの終わり。
    #[save(5)]
    end: u64,
    /// 読み直した大きさ。
    #[save(6)]
    loaded: u64,
    /// 読み越えたか、読んでいる塊の番目。
    #[save(7)]
    segment: u32,
    /// 読んでいる項目の番目。
    #[save(8)]
    piece: u32,
    /// 塊の読み手が覚えた位置。
    #[save(9)]
    saved: u64,
    /// 直前の呼び出し。
    #[save(10)]
    step: Step,
    /// 塊の読み手の前の読み直しが残っているか。
    #[save(11, absent = false)]
    reread: bool,
    /// 塊を読み手にするときに ICC の塊を一つにまとめるか。
    #[save(12, absent = false)]
    grouped: bool,
    /// 今の項目の、読んでいる範囲の番目。
    #[save(13, absent = 0)]
    part: u32,
}

impl Markers {
    /// 読み終えた見出し `found` の流れを、先頭から読み直し始める。読み順を測っていない並びは `None`。
    ///
    /// # 契約
    /// - 拒む: [`segments`] の拒むもの @test(sake_windowscodecs_core::incoming::markers::tests::other_segments_are_not_measured)
    /// - 後: 最初の呼び出しは先頭への移動 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    #[must_use]
    pub fn new(found: &Jpeg) -> Option<(Self, Ask)> {
        let Listed { segments, end, adobe, grouped } = segments(&found.bytes)?;
        let markers = Self {
            head: found.bytes.clone(),
            base: found.base,
            size: found.size,
            segments,
            end,
            loaded: 0,
            segment: 0,
            piece: 0,
            saved: 0,
            step: Step::Rewound,
            reread: adobe,
            grouped,
            part: 0,
        };
        Some((markers, Ask::Go { at: 0 }))
    }

    /// 読み直す前に読み終えていた見出し。
    ///
    /// # 契約
    /// - 後: [`Markers::new`] に渡したもの @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    #[must_use]
    pub fn found(self) -> Jpeg {
        Jpeg { base: self.base, size: self.size, bytes: self.head }
    }

    /// 塊の読み手を作った後か。作った後に断っても、Windows の次の名乗りの読みは長くなる。
    ///
    /// # 契約
    /// - 後: 読み手の呼び出しを待つか、読み手の後で戻っている間は真 @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    #[must_use]
    pub const fn made_readers(&self) -> bool {
        matches!(self.step, Step::Opened | Step::Placed | Step::Moved | Step::Taken | Step::Returned | Step::Left | Step::Abandoned { .. })
    }

    /// 直前の呼び出しの答えを受けて、次にすることを返す。
    ///
    /// # 契約
    /// - 拒む: 短い読みと、二度目以降の読み直しの失敗は `Unmeasured` @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    /// - 後: 次の呼び出し、終わり、断りのどれか @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows) @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    pub fn step(&mut self, answer: &Answer) -> Marked {
        if answer.result & 0x8000_0000 != 0 {
            return self.failed(answer.result);
        }
        match self.step {
            Step::Rewound | Step::Reloading => self.read(),
            Step::Read => if answer.bytes.is_empty() { Marked::Unmeasured } else { self.taken(&answer.bytes) },
            Step::Passed => self.probe(0),
            Step::Probing { index } => self.probed(index, answer),
            Step::Opened => {
                self.saved = answer.value;
                self.piece = 0;
                self.ask(Step::Placed, Ask::Here)
            }
            Step::Placed => {
                self.part = 0;
                match self.current() {
                    Some((goes, Piece::Read(spans))) => match spans.first() {
                        Some(span) => {
                            let ask = if goes { Ask::Go { at: span.at } } else { Ask::Back { at: span.at } };
                            self.ask(Step::Moved, ask)
                        }
                        None => Marked::Unmeasured,
                    },
                    Some((_, Piece::Empty)) => self.ask(Step::Returned, Ask::Back { at: self.saved }),
                    Some((_, Piece::End)) | None => Marked::Unmeasured,
                }
            }
            Step::Moved => match self.span() {
                Some(span) => self.ask(Step::Taken, Ask::Read { len: span.len }),
                None => Marked::Unmeasured,
            },
            Step::Taken => match self.span() {
                Some(span) if u32::try_from(answer.bytes.len()) == Ok(span.len) => {
                    self.part = self.part.saturating_add(1);
                    match self.span() {
                        Some(next) => self.ask(Step::Moved, Ask::Back { at: next.at }),
                        None => self.ask(Step::Returned, Ask::Back { at: self.saved }),
                    }
                }
                Some(_) | None => Marked::Unmeasured,
            },
            Step::Returned => self.returned(),
            Step::Left => {
                self.segment = self.segment.saturating_add(1);
                if self.open().is_some() { self.ask(Step::Opened, Ask::Here) } else { Marked::Done }
            }
            Step::Abandoned { result, left } => self.abandoned(result, left),
        }
    }

    /// 直前の呼び出しが `result` で失敗した後、次にすることを返す。
    ///
    /// # 契約
    /// - 拒む: 二度目以降の読み直しと、二つ目以降の範囲の失敗は `Unmeasured` @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    /// - 後: 塊を読み越えた後の位置の失敗は、その塊の読み手が作られないだけ。ほかは流れを戻してから断る @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    fn failed(&mut self, result: u32) -> Marked {
        match self.step {
            Step::Rewound | Step::Opened | Step::Left => Marked::Failed(result),
            Step::Read => if self.loaded == 0 && self.segment == 0 { Marked::Failed(BAD_IMAGE) } else { Marked::Unmeasured },
            Step::Reloading | Step::Probing { .. } => Marked::Unmeasured,
            Step::Passed => {
                self.unmade();
                self.scanned()
            }
            Step::Placed | Step::Moved | Step::Taken | Step::Returned if self.resume().is_some() => self.skip(),
            Step::Placed | Step::Returned => self.abandon(result, 1),
            Step::Moved | Step::Taken => if self.part > 0 { Marked::Unmeasured } else { self.abandon(result, 2) },
            Step::Abandoned { result, left } => self.abandoned(result, left),
        }
    }

    /// 今の項目の呼び出しが失敗しても断らないなら、次に読む項目の番目。
    ///
    /// # 契約
    /// - 後: Photoshop の塊の欄の読みだけ @test(sake_windowscodecs_core::incoming::markers::tests::failures_in_photoshop_fields_are_passed_over)
    fn resume(&self) -> Option<u32> {
        let plan = self.open()?.photoshop.as_ref()?;
        let at = usize::try_from(self.piece.checked_sub(2)?).ok()?;
        plan.reads.get(at)?.resume.map(|next| next.saturating_add(2))
    }

    /// 失敗した項目を残して、次に読む項目へ進む。移った後なら覚えた位置へ戻ってから進む。
    ///
    /// # 契約
    /// - 後: 戻りか次の項目の呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::failures_in_photoshop_fields_are_passed_over) @test(sake::guests wicjpgphf::the_default_host_matches_windows)
    fn skip(&mut self) -> Marked {
        let Some(next) = self.resume() else { return Marked::Unmeasured };
        self.piece = next.saturating_sub(1);
        if matches!(self.step, Step::Moved | Step::Taken) { self.ask(Step::Returned, Ask::Back { at: self.saved }) } else { self.returned() }
    }

    /// 項目の後の戻りを終えて、次の項目か読み手の終わりへ進む。
    ///
    /// # 契約
    /// - 後: 次の項目の位置の問い合わせか、読み手の終わりの戻りか、断り @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    fn returned(&mut self) -> Marked {
        self.piece = self.piece.saturating_add(1);
        match self.current() {
            Some((_, Piece::Read(_) | Piece::Empty)) => self.ask(Step::Placed, Ask::Here),
            Some((_, Piece::End)) => match self.open().and_then(Segment::failure) {
                Some(result) => self.abandon(result, 1),
                None => self.ask(Step::Left, Ask::Back { at: self.saved }),
            },
            None => Marked::Unmeasured,
        }
    }

    /// 断る前の、流れを戻す呼び出しの一つを終えた後。残りは `left`。
    ///
    /// # 契約
    /// - 後: 残りが無ければ `result` で断る。あれば次を戻す @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    const fn abandoned(&mut self, result: u32, left: u32) -> Marked {
        if left == 0 { Marked::Failed(result) } else { self.abandon(result, left) }
    }

    /// 読み越えた塊の先の読みの `index` 番目を呼ぶ。読み終えれば次の塊へ進む。
    ///
    /// # 契約
    /// - 後: 先の読みの呼び出しか、次の塊 @test(sake_windowscodecs_core::incoming::markers::tests::app2_and_app13_are_read_as_they_are_passed)
    fn probe(&mut self, index: u32) -> Marked {
        let ask = self.open().and_then(|segment| segment.probed(index, self.saved));
        if let Some(ask) = ask {
            return self.ask(Step::Probing { index }, ask);
        }
        self.segment = self.segment.saturating_add(1);
        self.scanned()
    }

    /// 先の読みの `index` 番目の答えを受ける。
    ///
    /// # 契約
    /// - 拒む: 短い読みは `Unmeasured` @test(sake_windowscodecs_core::incoming::markers::tests::app2_and_app13_are_read_as_they_are_passed)
    /// - 後: 次の呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::app2_and_app13_are_read_as_they_are_passed)
    fn probed(&mut self, index: u32, answer: &Answer) -> Marked {
        if index == 0 {
            self.saved = answer.value;
        }
        if let Some(Ask::Read { len }) = self.open().and_then(|segment| segment.probed(index, self.saved))
            && u32::try_from(answer.bytes.len()) != Ok(len)
        {
            return Marked::Unmeasured;
        }
        self.probe(index.saturating_add(1))
    }

    /// 今の番目の塊。
    ///
    /// # 契約
    /// - 拒む: 塊が尽きれば `None` @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    /// - 後: その塊 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    fn open(&self) -> Option<&Segment> {
        usize::try_from(self.segment).ok().and_then(|at| self.segments.get(at))
    }

    /// 今の項目と、それが移った位置を受け取るか。
    ///
    /// # 契約
    /// - 拒む: 塊が尽きれば `None` @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    /// - 後: その項目 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    fn current(&self) -> Option<(bool, Piece)> {
        let segment = self.open()?;
        Some((segment.goes(self.piece), segment.piece(self.piece)))
    }

    /// 今の項目の、今の範囲。
    ///
    /// # 契約
    /// - 拒む: 範囲が尽きれば `None` @test(sake_windowscodecs_core::incoming::markers::tests::split_profiles_are_read_by_one_reader)
    /// - 後: その範囲 @test(sake_windowscodecs_core::incoming::markers::tests::split_profiles_are_read_by_one_reader)
    fn span(&self) -> Option<Stretch> {
        let (_, Piece::Read(spans)) = self.current()? else { return None };
        usize::try_from(self.part).ok().and_then(|at| spans.get(at)).copied()
    }

    /// ICC の塊を一つ目の読み手にまとめ、後の塊の読み手を無くす。
    ///
    /// # 契約
    /// - 後: ICC の塊の読み手は一つ @test(sake_windowscodecs_core::incoming::markers::tests::split_profiles_are_read_by_one_reader)
    fn group(&mut self) {
        let mut kept: Vec<Segment> = Vec::new();
        let mut first = None;
        for segment in core::mem::take(&mut self.segments) {
            match first.and_then(|at: usize| kept.get_mut(at)) {
                Some(reader) if segment.profile => reader.later.push(Later { at: segment.at, len: segment.len }),
                Some(_) | None => {
                    if segment.profile {
                        first = Some(kept.len());
                    }
                    kept.push(segment);
                }
            }
        }
        self.segments = kept;
    }

    /// 今の番目の塊の読み手を作らない。
    ///
    /// # 契約
    /// - 後: その塊は読み手の並びに無い @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    fn unmade(&mut self) {
        if let Ok(at) = usize::try_from(self.segment)
            && at < self.segments.len()
        {
            self.segments.remove(at);
        }
    }

    /// 見出しの次の読み。
    ///
    /// # 契約
    /// - 後: 読みの呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    fn read(&mut self) -> Marked {
        let len = chunk(self.size);
        self.ask(Step::Read, Ask::Read { len })
    }

    /// 読み直した `bytes` を受ける。
    ///
    /// Windows は呼ばれたときの位置でなく流れの先頭を読み直す。先頭が呼ばれたときの位置でない流れは、先頭が JPEG でなければ
    /// 断る (実機で測った)。
    ///
    /// # 契約
    /// - 拒む: 初めの読みと違うバイトと、先頭でない位置の流れの先頭にある別の JPEG は `Unmeasured` @test(sake_windowscodecs_core::incoming::markers::tests::the_stream_is_read_again_from_its_start)
    /// - 後: 塊を読み越える @test(sake_windowscodecs_core::incoming::markers::tests::a_long_header_is_read_as_it_is_passed)
    fn taken(&mut self, bytes: &[u8]) -> Marked {
        if self.base != 0 {
            return if bytes.starts_with(&[0xff, 0xd8]) { Marked::Unmeasured } else { Marked::Failed(BAD_IMAGE) };
        }
        let Ok(from) = usize::try_from(self.loaded) else { return Marked::Unmeasured };
        let known = self.head.get(from..);
        if !known.is_some_and(|known| known.starts_with(bytes)) {
            return Marked::Unmeasured;
        }
        let Ok(len) = u64::try_from(bytes.len()) else { return Marked::Unmeasured };
        self.loaded = self.loaded.saturating_add(len);
        self.scanned()
    }

    /// 読んだ所まで塊を読み越える。
    ///
    /// # 契約
    /// - 後: 塊を読み越えれば位置の問い合わせ、見出しを読み終えれば最初の塊の読み手か終わり @test(sake_windowscodecs_core::incoming::markers::tests::a_long_header_is_read_as_it_is_passed) @test(sake_windowscodecs_core::incoming::markers::tests::an_app14_segment_reads_the_header_again)
    fn scanned(&mut self) -> Marked {
        if let Some(segment) = self.open() {
            return if self.loaded < segment.passed() { self.read() } else { self.ask(Step::Passed, Ask::Here) };
        }
        if self.loaded < self.end {
            return self.read();
        }
        if self.segments.is_empty() {
            return Marked::Done;
        }
        // APP14 の塊があると、Windows は読み手を作る前に見出しを先頭からもう一度読む (実機で測った)。
        if self.reread {
            self.reread = false;
            self.loaded = 0;
            return self.ask(Step::Reloading, Ask::Go { at: 0 });
        }
        if self.grouped {
            self.group();
        }
        self.segment = 0;
        self.ask(Step::Opened, Ask::Here)
    }

    /// 次の呼び出しを出して、`step` で待つ。
    ///
    /// # 契約
    /// - 後: 流れの呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
    const fn ask(&mut self, step: Step, ask: Ask) -> Marked {
        self.step = step;
        Marked::Ask(ask)
    }

    /// 覚えた位置へ戻る。あと `left` 回戻る。
    ///
    /// # 契約
    /// - 後: 戻りの呼び出し @test(sake_windowscodecs_core::incoming::markers::tests::failures_follow_windows)
    const fn abandon(&mut self, result: u32, left: u32) -> Marked {
        let step = Step::Abandoned { result, left: left.saturating_sub(1) };
        self.ask(step, Ask::Back { at: self.saved })
    }
}
