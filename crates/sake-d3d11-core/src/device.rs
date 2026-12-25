//! 装置を作る旗と、能力の段。

/// そのまま受ける旗 (SINGLETHREADED・PREVENT_INTERNAL_THREADING_OPTIMIZATIONS・BGRA_SUPPORT・PREVENT_ALTERING_LAYER_SETTINGS・DISABLE_GPU_TIMEOUT)。
const PLAIN_FLAGS: u32 = 0x1 | 0x8 | 0x20 | 0x80 | 0x100;

/// 装置の旗の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Accepted {
    /// 作る。
    Made,
    /// 要る部品が無い (DXGI_ERROR_SDK_COMPONENT_MISSING)。
    Missing,
    /// 描画器に無い働き (DXGI_ERROR_UNSUPPORTED)。
    Unsupported,
    /// 誤った旗 (E_INVALIDARG)。
    Bad,
}

/// 装置の旗 `flags` を受けるか。
///
/// # 契約
/// - 拒む: 測っていない組は `None`
/// - 後: 受ける旗だけの組は `Made`、調べる層の旗・一つきりの動画の旗などは拒む理由 @test(sake::guests d3d11device::the_default_host_matches_windows) @kani(d3d11_creation_flags)
///
/// 篩型で絞らない: 旗はどの値でも (全ての語で定まる)
#[must_use]
pub const fn accepted(flags: u32) -> Option<Accepted> {
    match flags {
        0x2 | 0x4 | 0x10 | 0x40 | 0x200 | 0x400 => Some(Accepted::Missing),
        0x800 => Some(Accepted::Unsupported),
        0x1000 => Some(Accepted::Bad),
        _ if flags & !PLAIN_FLAGS == 0 => Some(Accepted::Made),
        _ => None,
    }
}

/// D3D_FEATURE_LEVEL_9_1 から 11_1 までの段か。
///
/// # 契約
/// - 後: 9_1・9_2・9_3・10_0・10_1・11_0・11_1 なら真 @test(sake::guests d3d11device::the_default_host_matches_windows) @kani(d3d11_feature_levels)
///
/// 篩型で絞らない: 段はどの値でも (全ての語で定まる)
#[must_use]
pub const fn known_level(level: u32) -> bool {
    matches!(level, 0x9100 | 0x9200 | 0x9300 | 0xA000 | 0xA100 | 0xB000 | 0xB100)
}

#[cfg(test)]
mod tests;
