//! 頼まれた大きさと段を、装置の限りに合わせる。

use sake_save::Save;
use super::*;

/// テクスチャの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Kind {
    /// 平面のテクスチャ。
    Flat,
    /// キューブ。辺は一つ。
    Cube,
    /// 立体。
    Volume,
}

impl Kind {
    /// CheckDeviceFormat に渡す D3DRESOURCETYPE。
    ///
    /// # 契約
    /// - 後: D3DRTYPE_TEXTURE・D3DRTYPE_CUBETEXTURE・D3DRTYPE_VOLUMETEXTURE @test(sake::guests d3dxcube::the_default_host_matches_windows)
    #[must_use]
    pub const fn resource(self) -> u32 {
        match self {
            Kind::Flat => 3,
            Kind::Volume => 4,
            Kind::Cube => 5,
        }
    }

    /// 辺を 2 の冪にする能力の旗。
    pub(super) const fn power_cap(self) -> u32 {
        match self {
            Kind::Flat => POW2,
            Kind::Cube => CUBEMAP_POW2,
            Kind::Volume => VOLUMEMAP_POW2,
        }
    }

    /// 段を持てる能力の旗。
    pub(super) const fn mip_cap(self) -> u32 {
        match self {
            Kind::Flat => MIPMAP,
            Kind::Cube => MIPCUBEMAP,
            Kind::Volume => MIPVOLUMEMAP,
        }
    }
}

/// 大きさと段。キューブは高さが幅と同じ。立体でなければ奥行きは 1。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extent {
    /// 幅。
    pub width: u32,
    /// 高さ。
    pub height: u32,
    /// 奥行き。
    pub depth: u32,
    /// 段の数。
    pub mips: u32,
}

/// D3DCAPS9 のうち大きさを直すのに使う語。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Limits {
    /// TextureCaps。
    pub texture: u32,
    /// MaxTextureWidth。
    pub max_width: u32,
    /// MaxTextureHeight。
    pub max_height: u32,
    /// MaxVolumeExtent。
    pub max_volume: u32,
    /// MaxTextureAspectRatio (0 は限り無し)。
    pub max_aspect: u32,
}

/// 大きさを直す相手。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fit {
    /// 装置の限りに合わせる。
    Device(Limits),
    /// 置き場が scratch: 装置の限りは見ない。
    Scratch,
}

/// 4x4 の画素の塊で持つ形式か。
pub(super) const fn in_blocks(format: u32) -> bool {
    matches!(&format.to_le_bytes(), b"DXT1" | b"DXT2" | b"DXT3" | b"DXT4" | b"DXT5")
}

/// 辺 `side` 以上の最も小さい 2 の冪。32 ビットで表せなければ 0 (32 ビットの計算の折り返し)。
pub(super) fn power_of_two(side: u32) -> u32 {
    side.checked_next_power_of_two().absent(Absent::OutOfRange, 0)
}

/// 平面の装置の限り `limits` に合わせた幅と高さ。最大の辺、縦横の比の順。
pub(super) fn clamped((width, height): (u32, u32), limits: Limits) -> (u32, u32) {
    let (width, height) = (width.min(limits.max_width), height.min(limits.max_height));
    if limits.max_aspect == 0 {
        return (width, height);
    }
    (width.min(height.saturating_mul(limits.max_aspect)), height.min(width.saturating_mul(limits.max_aspect)))
}

/// 指定の値を直す前の幅・高さ・奥行き。
pub(super) fn sides(kind: Kind, asked: Extent) -> [u32; 3] {
    let side = |given: u32, other: u32| match (given, other) {
        (DEFAULT, DEFAULT) => 256,
        (DEFAULT, other) => other.max(1),
        (given, _) => given.max(1),
    };
    let deep = if asked.depth == DEFAULT { 1 } else { asked.depth.max(1) };
    match kind {
        Kind::Flat => [side(asked.width, asked.height), side(asked.height, asked.width), 1],
        Kind::Cube => {
            let edge = side(asked.width, DEFAULT);
            [edge, edge, 1]
        }
        Kind::Volume => [side(asked.width, asked.height), side(asked.height, asked.width), deep],
    }
}

/// 装置の限り `limits` に合わせた幅・高さ・奥行き。
pub(super) fn fitted(kind: Kind, [width, height, depth]: [u32; 3], asked_mips: u32, block: bool, limits: Limits) -> [u32; 3] {
    let mut size = match kind {
        Kind::Flat => {
            let (width, height) = clamped((width, height), limits);
            [width, height, depth]
        }
        // キューブは縦横の比を見ない。辺が違えば高さの方を使う ([`adjusted`])。
        Kind::Cube => [width.min(limits.max_width), height.min(limits.max_height), depth],
        Kind::Volume => [width, height, depth].map(|side| side.min(limits.max_volume)),
    };
    // 段を 1 と頼んだ平面のテクスチャは、条件つきで 2 の冪でなくてよい装置なら、塊の形式でなければ辺を変えない。
    let kept = kind == Kind::Flat && limits.texture & NONPOW2CONDITIONAL != 0 && asked_mips == 1 && !block;
    if limits.texture & kind.power_cap() != 0 && !kept {
        size = size.map(power_of_two);
    }
    let [width, height, depth] = size;
    if kind == Kind::Flat && limits.texture & SQUAREONLY != 0 {
        let short = width.min(height);
        return [short, short, depth];
    }
    size
}

/// 大きさを直すときに見るテクスチャの性質。
#[derive(Clone, Copy, Debug)]
pub struct Traits {
    /// D3DUSAGE。
    pub usage: u32,
    /// 形式。
    pub format: u32,
}

/// 形 `kind`、形式 `format` のテクスチャに使う大きさと段。
///
/// # 契約
/// - 後: 指定の無い幅と高さは他の辺 (両方無ければ 256)、奥行きは 1、0 は 1。装置に合わせるときは形ごとの最大の辺と 2 の冪と正方形の求めに合わせる。塊の形式の幅と高さは 4 の倍数。段は大きさから決まる段の数まで @test(adjusting_twice_changes_nothing) @test(the_levels_fit_the_size) @test(sake::guests d3dxtexture::the_default_host_matches_windows) @test(sake::guests d3dxcube::the_default_host_matches_windows)
#[must_use]
pub fn adjusted(kind: Kind, asked: Extent, Traits { usage, format }: Traits, fit: Fit) -> Extent {
    let block = in_blocks(format);
    let mut size = sides(kind, asked);
    if let Fit::Device(limits) = fit {
        size = fitted(kind, size, asked.mips, block, limits);
    }
    let [mut width, mut height, depth] = size;
    if block {
        let round = |side: u32| side.wrapping_add(3) & !3;
        (width, height) = (round(width), round(height));
    }
    let full = match width.max(height).max(depth).checked_ilog2() {
        Some(log) => log.saturating_add(1),
        None => 1,
    };
    if kind == Kind::Cube {
        // 段は幅と高さの大きい方から決め、辺には高さを返す。
        width = height;
    }
    let (uneven, flat) = match fit {
        // 条件つきで 2 の冪でなくてよい装置は、2 の冪でない辺があれば段を持てない。
        Fit::Device(limits) => (
            limits.texture & NONPOW2CONDITIONAL != 0 && ![width, height, depth].iter().all(|side| side.is_power_of_two()),
            limits.texture & kind.mip_cap() == 0,
        ),
        Fit::Scratch => (false, false),
    };
    let mips = if uneven || flat {
        1
    } else if usage & AUTOGENMIPMAP != 0 {
        u32::from(asked.mips == 1)
    } else if asked.mips == 0 || asked.mips > full {
        full
    } else {
        asked.mips
    };
    Extent { width, height, depth, mips }
}
