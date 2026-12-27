//! 一枚の絵と色の表を組む。

use super::*;

/// 絵の区画の絵。
///
/// # 契約
/// - 拒む: 初めの絵の辺が 0 か大きすぎれば `Overflow`。透明な番目のある絵の画素を読み進められなければ `Unmeasured` @test(broken_animations_answer_as_windows)
/// - 後: 一つの絵。画素を読み進められなければ、画素を写すときの答えを持つ @test(broken_animations_answer_as_windows)
pub(super) fn picture(shot: &Shot<'_>, global: &[u32], ground: u8, clear: Option<u8>, first: bool) -> Result<Picture, Unread> {
    let [_, _, _, _, w0, w1, h0, h1, flags] = shot.head;
    let size = Size { width: u32::from(u16::from_le_bytes([w0, w1])), height: u32::from(u16::from_le_bytes([h0, h1])) };
    if first && (size.width == 0 || size.width > 0x1fff_fc00_u32.checked_div(size.height).absent(Absent::DividedByZero, 0)) {
        return Err(Fault::Overflow.into());
    }
    let colors = shot.colors.clone().absent_with(Absent::Omitted, || global.to_vec());
    let pixels = rows(shot.data, shot.least, size, flags & 0x40 != 0, ground);
    if pixels.is_err() && clear.is_some() {
        return Err(Unread::Unmeasured);
    }
    Ok(Picture { size, format: Format::Index(Depth::Eight), resolution: [96.0; 2], palette: shown(colors, clear), pixels, reads: Reads::Blocks { groups: None } })
}

/// 透明な番目 `clear` の色の透明度を 0 にしたパレット。
///
/// # 契約
/// - 拒む: 色が 1 から 256 でなければ `None`
/// - 後: `clear` の色だけ透明度が 0。番目が色の外なら色のまま @test(animations_match_the_measured_rules) @test(files_tell_their_own_palette)
pub(super) fn shown(mut colors: Vec<u32>, clear: Option<u8>) -> Option<Palette> {
    if let Some(color) = clear.and_then(|index| colors.get_mut(usize::from(index))) {
        *color &= 0x00ff_ffff;
    }
    Palette::custom(colors)
}

/// ファイルの見出しと区画。
#[derive(Clone, Debug)]
pub(crate) struct Layout<'a> {
    /// 名乗りと画面の見出し。
    pub(crate) head: [u8; 13],
    /// 全体の色の表。
    pub(super) colors: Option<Vec<u32>>,
    /// 区画。
    pub(crate) sections: Vec<Section<'a>>,
    /// 区画の終わり方。
    pub(super) close: Close,
}

/// 小さい塊の並び `body` が、繰り返しの回数を持つ応用の拡張なら、その応用の名前の後。
///
/// # 契約
/// - 拒む: ほかの拡張は `None` @test(blocks_match_windows)
/// - 後: 名前の後の小さい塊の並び @test(blocks_match_windows)
pub(crate) fn loops(label: u8, body: &[u8]) -> Option<&[u8]> {
    let (name, rest) = body.strip_prefix(&[11])?.split_at_checked(11)?;
    if label == 0xff && LOOPS.contains(&name) { Some(rest) } else { None }
}
