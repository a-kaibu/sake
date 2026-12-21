//! DirectSoundCreate8 の装置 (版 8) と DirectSoundCreate の装置 (版 7) の違い — Windows 実機 guest/dsound8.golden。

use super::Version;

/// 版 `version` の装置が、IID_IDirectSound か `seven`、IID_IDirectSound8 か `eight` の照会に自身を返すか。
///
/// # 契約
/// - 後: IID_IDirectSound はどちらの版も、IID_IDirectSound8 は 8 の装置だけ (Windows 実機 guest/dsound.golden の qi-ds8、guest/dsound8.golden の qi-ds8-same・qi-ds-same) @test(sake::guests dsound8::the_default_host_matches_windows) @kani(dsound_device_query)
///
/// 篩型で絞らない: 版と真偽はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Version, bool, bool) -> bool)]
pub(super) const fn device_answers(version: Version, seven: bool, eight: bool) -> bool {
    match version {
        Version::Seven => seven,
        Version::Eight => seven || eight,
    }
}

/// 版 `version` の装置のバッファを DuplicateSoundBuffer で写せるか。
///
/// # 契約
/// - 後: 7 の装置のバッファだけ (8 の装置のバッファの複製は Windows で測っていない) @kani(dsound_device_query)
///
/// 篩型で絞らない: 版はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Version) -> bool)]
pub(super) const fn duplicable(version: Version) -> bool {
    match version {
        Version::Seven => true,
        Version::Eight => false,
    }
}

/// 版 `version` の装置の、一次バッファか `primary` のバッファが IDirectSoundBuffer8 か。
///
/// # 契約
/// - 後: 8 の装置の二次バッファだけが真 (Windows 実機 guest/dsound8.golden の second-qi-dsb8・second14-qi-dsb8。一次バッファへの照会は測っておらず照会で止める) @test(sake::guests dsound8::the_default_host_matches_windows) @kani(dsound_buffer8)
///
/// 篩型で絞らない: 版と真偽はどの値でも (比べるだけ)
#[flux_rs::spec(fn(Version, bool) -> bool)]
pub(super) const fn buffer8(version: Version, primary: bool) -> bool {
    match version {
        Version::Seven => false,
        Version::Eight => !primary,
    }
}

/// DSBUFFERDESC の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DescShape {
    /// DirectX 7 までの 0x14 バイト。
    Short,
    /// guid3DAlgorithm のある 0x24 バイト。
    WithAlgorithm,
}

/// CreateSoundBuffer が受ける DSBUFFERDESC の大きさ `size` の形 (装置の版に依らない)。
///
/// # 契約
/// - 拒む: 0x14 でも 0x24 でもない大きさなら `None` @kani(dsound_desc_shape)
/// - 後: 0x14 は `Short`、0x24 は `WithAlgorithm` (Windows 実機 guest/dsound8.golden の primary-14・primary-24・second-14・second-24、7 の装置は guest/comdsound.golden の seven.create_buffer24 と guest/dslock.golden の DirectSoundCreate の buffer) @test(sake::guests dsound8::the_default_host_matches_windows) @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests dslock::the_default_host_matches_windows) @kani(dsound_desc_shape)
///
/// 篩型で絞らない: 大きさはどの値でも (比べるだけ)
#[flux_rs::spec(fn(u32) -> Option<DescShape>)]
pub(super) const fn desc_shape(size: u32) -> Option<DescShape> {
    match size {
        0x14 => Some(DescShape::Short),
        0x24 => Some(DescShape::WithAlgorithm),
        _ => None,
    }
}
