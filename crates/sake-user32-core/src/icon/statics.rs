//! アイコンの Static の、像の選び方と置き方と画素。

use sake_geom::{Point, Size};
use sake_num::{Absent, OrAbsent};
use sake_raster::color::Rgb;

use crate::le::word;
use super::{Face, Faces, GROUP_ENTRY, GROUP_HEADER, GroupRefusal, MEASURED_SIDE, len_of, mono_bit};

/// RT_GROUP_ICON の内容から、32x32 で色の一番多い像の RT_ICON の番号。
///
/// # 契約
/// - 拒む: アイコンの組でない見出しと、32x32 の 256 色までの像の無い組は `Broken` @test(an_icon_group_takes_the_most_colors)
/// - 後: 色のビット数が一番大きい 32x32 の像の番号 (Windows 実機 guest/staticicon.golden の BOTH) @test(an_icon_group_takes_the_most_colors)
pub fn icon_image(group: &[u8]) -> Result<u16, GroupRefusal> {
    if group.len() < GROUP_HEADER || word(group, 0) != 0 || word(group, 2) != 1 {
        return Err(GroupRefusal::Broken);
    }
    let side = [MEASURED_SIDE.to_le_bytes()[0]; 2];
    let mut entries = group.get(GROUP_HEADER..).absent(Absent::PastEnd, &[]);
    let mut left = word(group, 4);
    let mut best: Option<(u16, u16)> = None;
    while left > 0 && entries.len() >= GROUP_ENTRY {
        let bits = word(entries, 6);
        if entries.starts_with(&side) && bits <= 8 && best.is_none_or(|(most, _)| bits >= most) {
            best = Some((bits, word(entries, 12)));
        }
        entries = entries.get(GROUP_ENTRY..).absent(Absent::PastEnd, &[]);
        left = left.saturating_sub(1);
    }
    best.map(|(_, id)| id).ok_or(GroupRefusal::Broken)
}

/// 32x32 のアイコンの画素 `at` を、下の色 `old` の上に描いた色: AND の面が 1 なら下の色と XOR の色の排他的論理和、0 なら XOR の色。
///
/// # 契約
/// - 拒む: 面の外の画素は `None` @test(icon_pixels_keep_the_background_under_the_mask)
/// - 後: 上の色 (白黒の XOR の面は 1 が白) @test(icon_pixels_keep_the_background_under_the_mask) @test(sake::guests staticicon::the_default_host_matches_windows)
#[must_use]
pub fn shaded(faces: &Faces, at: Point<u32>, old: Rgb) -> Option<Rgb> {
    let under = mono_bit(&faces.and, MEASURED_SIDE, at)?;
    let color = match &faces.xor {
        Face::Mono(plane) => {
            let level = if mono_bit(plane, MEASURED_SIDE, at)? { 0xFF } else { 0 };
            Rgb { red: level, green: level, blue: level }
        }
        Face::Color(colors) => {
            let index = at.y.saturating_mul(MEASURED_SIDE).saturating_add(at.x);
            let [blue, green, red, _] = colors.get(len_of(index))?.to_le_bytes();
            Rgb { red, green, blue }
        }
    };
    Some(if under { Rgb { red: old.red ^ color.red, green: old.green ^ color.green, blue: old.blue ^ color.blue } } else { color })
}

/// アイコンの Static の、縁の幅 `edge` のウィンドウの大きさ (SS_CENTERIMAGE でなく、アイコンが在るとき)。
///
/// # 契約
/// - 後: 32x32 と両側の縁 (Windows 実機 guest/staticicon.golden の SS_SUNKEN は 34x34) @test(icon_statics_wrap_the_icon_in_the_edge)
#[must_use]
pub const fn static_extent(edge: i32) -> Size<i32> {
    let side = MEASURED_SIDE.cast_signed().saturating_add(edge.saturating_mul(2));
    Size { width: side, height: side }
}

/// 大きさ `client` のクライアントでのアイコンの左上。
///
/// # 契約
/// - 拒む: `centered` (SS_CENTERIMAGE) でクライアントが 32x32 より小さければ `None`
/// - 後: `centered` なら余りの半分 (切り捨て)、他は左上 @test(centered_icons_take_half_of_the_spare_room)
#[must_use]
pub fn static_origin(client: Size<u32>, centered: bool) -> Option<Point<i32>> {
    if !centered {
        return Some(Point { x: 0, y: 0 });
    }
    let half = |room: u32| i32::try_from(room.checked_sub(MEASURED_SIDE)? / 2).ok();
    Some(Point { x: half(client.width)?, y: half(client.height)? })
}
