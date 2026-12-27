//! 見出しの中から、読み手を持つ塊を並べる。

use super::*;

/// APPn の塊の読み手。測っていない読み方なら `None`。APP0 の JFIF は JFIF の読み手、中身を知らない塊は共通の読み手。
///
/// APP2 と APP14 の塊と、Photoshop でない APP13 の塊は、中身を知らない塊と同じ項目を読む。APP1 の Exif の塊は TIFF の
/// 読み手、Photoshop の APP13 は Photoshop の読み手、XMP の APP1 は XMP の読み手。二つ以上の ICC の APP2 は [`segments`] が拒む。
///
/// # 契約
/// - 拒む: 上の塊と、短い JFIF は `None` @test(sake_windowscodecs_core::incoming::markers::tests::other_segments_are_not_measured)
/// - 後: JFIF か Exif か中身を知らない塊 @test(sake_windowscodecs_core::incoming::markers::tests::applications::an_exif_segment_is_read_by_its_plan) @test(sake_windowscodecs_core::incoming::markers::tests::unknown_segments_are_read_whole) @test(sake::guests wicjpgload::the_default_host_matches_windows)
pub(super) fn application(marker: u8, whole: &[u8], at: u64, len: u32) -> Option<Segment> {
    let body = whole.get(4..)?;
    let unknown = Segment { at, len, jfif: None, unknown: true, probe: None, profile: false, later: Vec::new(), exif: None, photoshop: None, xmp: None, reading: None };
    match marker {
        APP0 if body.starts_with(b"JFIF\0") => {
            let &[_, _, _, _, _, _, _, _, _, _, _, _, wide, high] = body.first_chunk()?;
            Some(Segment { jfif: Some((wide, high)), unknown: false, ..unknown })
        }
        APP1 if body == b"Exif\0" => None,
        APP1 if body.starts_with(XMP) => {
            let packet = body.get(XMP.len()..)?;
            Some(Segment { xmp: Some(u32::try_from(packet.len()).ok()?), reading: Some(xmp::read(packet)), unknown: false, ..unknown })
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
/// - 後: まとめるのは総数 2 以上で番号の違う塊 @test(sake_windowscodecs_core::incoming::markers::tests::profiles::split_profiles_are_read_by_one_reader) @test(sake::guests wicjpgiccm::the_default_host_matches_windows)
pub(super) fn grouped(numbers: &[Option<[u8; 2]>]) -> Option<bool> {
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
pub(super) struct Listed {
    /// ファイルの順の塊。
    pub(super) segments: Vec<Segment>,
    /// 走査の見出しの終わり。
    pub(super) end: u64,
    /// APP14 の塊があるか。
    pub(super) adobe: bool,
    /// ICC の塊を一つの読み手にまとめるか。
    pub(super) grouped: bool,
}

/// 見出しの中の、読み手を持つ塊と、走査の見出しの終わり。読み順を測っていない並びは `None`。
///
/// # 契約
/// - 拒む: [`application`] の拒む APPn、空の COM、壊れた並びは `None` @test(sake_windowscodecs_core::incoming::markers::tests::other_segments_are_not_measured)
/// - 後: ファイルの順の塊 @test(sake_windowscodecs_core::incoming::markers::tests::a_jfif_and_a_comment_are_read_in_the_order_of_windows)
pub(super) fn segments(head: &[u8]) -> Option<Listed> {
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
            COMMENT if len > 2 => found.push(Segment { at: place, len, jfif: None, unknown: false, probe: None, profile: false, later: Vec::new(), exif: None, photoshop: None, xmp: None, reading: None }),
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
