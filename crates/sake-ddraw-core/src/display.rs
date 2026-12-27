//! 表示モードの深さと、全画面の主面の画素をウィンドウの面 (青・緑・赤・0) へ写す計算。
//!
//! 実機 (guest/ddfull.golden): 全画面の排他の主面と、形式を指さない面は、表示モードの形式になる。主面の 16 ビットの色は 5・6 ビットを上のビットの繰り返しで 8 ビットに広げて、8 ビットの番号は主面の色表で引いて画面に出る。

use sake_raster::surface::plane::{Format, Plane, Rect};

#[cfg(test)]
mod tests;

/// 表示モードの深さ。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Depth {
    /// 8 ビットの色表の番号。
    Indexed,
    /// 5・6・5 ビットの色。
    High,
    /// 32 ビットの色 (24 ビットの表示モードの面は測っていないので、これと同じにする)。
    True,
}

impl Depth {
    /// ビット数 `bits` の表示モードの深さ。
    ///
    /// # 契約
    /// - 後: 8 は番号、16 は 5・6・5、ほかは 32 ビット @test(sake_ddraw_core::display::tests::a_depth_has_its_format)
    #[must_use]
    pub const fn of(bits: u32) -> Depth {
        match bits {
            8 => Depth::Indexed,
            16 => Depth::High,
            _ => Depth::True,
        }
    }

    /// 面の画素の並びの形式。
    ///
    /// # 契約
    /// - 後: 深さごとの形式 @test(sake_ddraw_core::display::tests::a_depth_has_its_format)
    #[must_use]
    pub const fn format(self) -> Format {
        match self {
            Depth::Indexed => Format::Indexed8,
            Depth::High => Format::Rgb565,
            Depth::True => Format::Rgb32,
        }
    }

    /// 作った主面の連鎖を、互換の層が一つ参照し続けるか (実機: 8 と 16 ビットの表示モードの主面は、参照の答えが一つ多い)。
    ///
    /// # 契約
    /// - 後: 32 ビットでなければ真 @test(sake_ddraw_core::display::tests::a_depth_has_its_format)
    #[must_use]
    pub const fn held(self) -> bool {
        matches!(self, Depth::Indexed | Depth::High)
    }
}

/// 画素の値 `value` を青・緑・赤・0 の 32 ビットにする。`colors` は色表の PALETTEENTRY (赤・緑・青・旗)。
///
/// # 契約
/// - 拒む: 画面に出ない形式か、色表に無い番号なら `None` @test(sake_ddraw_core::display::tests::unknown_pixels_are_refused)
/// - 後: 5・6 ビットは上のビットを繰り返して広げる @test(sake_ddraw_core::display::tests::a_565_colour_repeats_its_high_bits)
#[must_use]
pub fn shown_colour(format: Format, value: u32, colors: &[[u8; 4]]) -> Option<u32> {
    match format {
        Format::Rgb32 => Some(value & 0x00ff_ffff),
        Format::Rgb565 => {
            let (red, green, blue) = ((value >> 11) & 31, (value >> 5) & 63, value & 31);
            Some((red << 3 | red >> 2) << 16 | (green << 2 | green >> 4) << 8 | (blue << 3 | blue >> 2))
        }
        Format::Indexed8 => {
            let [red, green, blue, _] = *colors.get(usize::try_from(value).ok()?)?;
            Some(u32::from_be_bytes([0, red, green, blue]))
        }
        Format::Argb32 | Format::Rgb24 | Format::Rgb555 | Format::Argb1555 | Format::Argb4444 | Format::Raw(_) => None,
    }
}

/// 青・緑・赤・0 の色 `colour` を、画面の明るさの表 `ramp` (赤・緑・青の 256 語ずつ) に通す。画面に出るのは語の上のバイト。
///
/// # 契約
/// - 拒む: 表が 1536 バイトより短ければ `None` @test(sake_ddraw_core::display::tests::a_ramp_maps_each_channel)
/// - 後: 色ごとに、表のその番目の語の上のバイト @test(sake_ddraw_core::display::tests::a_ramp_maps_each_channel)
#[must_use]
pub fn graded(colour: u32, ramp: &[u8]) -> Option<u32> {
    let [blue, green, red, rest] = colour.to_le_bytes();
    let level = |channel: usize, value: u8| ramp.get(channel.checked_mul(512)?.checked_add(usize::from(value).checked_mul(2)?)?.checked_add(1)?).copied();
    Some(u32::from_le_bytes([level(2, blue)?, level(1, green)?, level(0, red)?, rest]))
}

/// 画素を画面へ出すときに通す表。
#[derive(Clone, Copy)]
pub struct Output<'a> {
    /// 8 ビットの番号を引く色表の PALETTEENTRY (赤・緑・青・旗)。
    pub colors: &'a [[u8; 4]],
    /// 画面の明るさの表。決めていなければ色はそのまま出る。
    pub ramp: Option<&'a [u8]>,
}

/// 画面の矩形 `client` を見せるウィンドウの面 `out` (32 ビット、行は詰まる) に、主面 `source` の同じ場所の画素を写す。主面の外は変えない。
///
/// # 契約
/// - 拒む: `out` か `source` の長さが足りないか、写せない画素があれば `None` @test(sake_ddraw_core::display::tests::unknown_pixels_are_refused)
/// - 後: `client` と主面の重なる場所の画素は、主面の画素の [`shown_colour`] を `output` の明るさの表に通した色 @test(sake_ddraw_core::display::tests::the_window_shows_the_overlapping_part)
/// - 失敗: 変えうる out — 途中の画素まで写して止まる
pub fn show(out: &mut [u8], client: Rect, (plane, source): (Plane, &[u8]), output: Output<'_>) -> Option<()> {
    let Some(part) = client.overlap(plane.bounds()) else { return Some(()) };
    let wide = usize::try_from(client.width()?).ok()?;
    let step = usize::try_from(plane.format().bytes()).ok()?;
    let pitch = usize::try_from(plane.pitch()).ok()?;
    for y in part.top..part.bottom {
        let from = usize::try_from(y).ok()?.checked_mul(pitch)?;
        let onto = usize::try_from(y.checked_sub(client.top)?).ok()?.checked_mul(wide)?;
        for x in part.left..part.right {
            let at = from.checked_add(usize::try_from(x).ok()?.checked_mul(step)?)?;
            let mut value = [0u8; 4];
            value.get_mut(..step)?.copy_from_slice(source.get(at..at.checked_add(step)?)?);
            let colour = shown_colour(plane.format(), u32::from_le_bytes(value), output.colors)?;
            let colour = match output.ramp {
                Some(ramp) => graded(colour, ramp)?,
                None => colour,
            };
            let to = onto.checked_add(usize::try_from(x.checked_sub(client.left)?).ok()?)?.checked_mul(4)?;
            out.get_mut(to..to.checked_add(4)?)?.copy_from_slice(&colour.to_le_bytes());
        }
    }
    Some(())
}
