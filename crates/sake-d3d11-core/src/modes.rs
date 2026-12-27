//! 画面の設定の一覧の答え (IDXGIOutput::GetDisplayModeList)。

/// 答えを測っていない尋ね方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unmeasured {
    /// 旗。
    Flags,
    /// 形。
    Format,
}

/// 尋ね方の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Listing {
    /// DXGI_ERROR_INVALID_CALL で、何も書かない。
    Invalid,
    /// 画面の設定を全て並べる。
    Full,
    /// 一覧は空。
    Empty,
}

/// GetDisplayModeList の問い。
#[derive(Clone, Copy, Debug)]
pub struct Listed {
    /// DXGI_FORMAT の番号。
    pub format: u32,
    /// DXGI_ENUM_MODES の旗。
    pub flags: u32,
}

/// 形 `format` と旗 `flags` の一覧。旗は DXGI_ENUM_MODES_INTERLACED (1)・SCALING (2)・STEREO (4)・DISABLED_STEREO (8)。
///
/// # 契約
/// - 拒む: 測っていない旗か形なら、その場合 @kani(dxgi_mode_listing)
/// - 後: STEREO だけなら `Invalid`、0 から 3 と DISABLED_STEREO なら、10 ビットずつ・16 ビットの浮動小数点・8 ビットずつの四つの色の形 (sRGB も) は `Full`、測った他の形は `Empty` @kani(dxgi_mode_listing) @test(sake::guests dxgimodes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形と旗はどの値でも (比べるだけ)
///
/// # Errors
/// 測っていない旗か形。
#[flux_rs::spec(fn(Listed) -> Result<Listing, Unmeasured>)]
pub const fn listing(asked: Listed) -> Result<Listing, Unmeasured> {
    let Listed { format, flags } = asked;
    match flags {
        4 => return Ok(Listing::Invalid),
        0..=3 | 8 => {}
        _ => return Err(Unmeasured::Flags),
    }
    match format {
        0x0A | 0x18 | 0x1C | 0x1D | 0x57 | 0x5B => Ok(Listing::Full),
        0 | 0x1B | 0x29 | 0x55 | 0x56 | 0x58 | 0x7FFF_FFFF => Ok(Listing::Empty),
        _ => Err(Unmeasured::Format),
    }
}

/// 刷新の速さ (分母は 1)。
#[derive(Clone, Copy, Debug)]
pub struct Rate(pub u32);

/// 一覧の設定を、形 `format` の DXGI_MODE_DESC で並べた語。`sizes` は画面の大きさ、`rate` は刷新の速さ。
///
/// # 契約
/// - 後: 大きさごとに、幅・高さ・`rate`・1・`format`・DXGI_MODE_SCANLINE_ORDER_PROGRESSIVE (1)・DXGI_MODE_SCALING_UNSPECIFIED (0) @test(sake::guests dxgimodes::the_default_host_matches_windows)
///
/// 篩型で絞らない: 形はどの値でも (写すだけ)
#[must_use]
pub fn descriptions(sizes: &[(u32, u32)], rate: Rate, format: u32) -> Vec<[u32; 7]> {
    sizes.iter().map(|(width, height)| [*width, *height, rate.0, 1, format, 1, 0]).collect()
}

/// `total` 個の一覧を、`room` 個の置き場 (`None` は NULL) に写すときの、答える数と、足りたか。
///
/// # 契約
/// - 後: 置き場が NULL なら全ての数、足りなければ入る数で偽、足りれば書いた数で真 @test(sake::guests dxgimodes::the_default_host_matches_windows) @test(tests::the_count_is_what_was_written)
///
/// 篩型で絞らない: 数はどの値でも (比べるだけ)
#[must_use]
pub const fn written(total: u32, room: Option<u32>) -> (u32, bool) {
    match room {
        Some(room) if room < total => (room, false),
        Some(_) | None => (total, true),
    }
}

#[cfg(test)]
mod tests;
