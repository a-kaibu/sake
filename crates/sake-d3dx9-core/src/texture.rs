//! D3DXCheckTextureRequirements が頼まれた形式と大きさを装置に合わせて直す規則。
//!
//! 規則は、能力と受ける形式を好きに答える自作の装置を d3dx9_35 に渡して測った (guest/d3dxtexture.golden)。

use sake_num::{Absent, OrAbsent};

/// 大きさを指定しない (D3DX_DEFAULT)。
pub const DEFAULT: u32 = u32::MAX;

/// D3DFMT_UNKNOWN。
const UNKNOWN: u32 = 0;
/// D3DFMT_A8R8G8B8。置き場が scratch のときの D3DFMT_UNKNOWN の代わり。
const A8R8G8B8: u32 = 21;

/// D3DUSAGE_WRITEONLY。テクスチャには使えない。
const WRITEONLY: u32 = 0x8;
/// D3DUSAGE_AUTOGENMIPMAP。
const AUTOGENMIPMAP: u32 = 0x400;
/// D3DPOOL_SCRATCH。これより大きい置き場は無い。
pub const SCRATCH: u32 = 3;

/// D3DPTEXTURECAPS_POW2。
const POW2: u32 = 0x2;
/// D3DPTEXTURECAPS_SQUAREONLY。
const SQUAREONLY: u32 = 0x20;
/// D3DPTEXTURECAPS_NONPOW2CONDITIONAL。
const NONPOW2CONDITIONAL: u32 = 0x100;
/// D3DPTEXTURECAPS_MIPMAP。
const MIPMAP: u32 = 0x4000;
/// D3DPTEXTURECAPS_MIPVOLUMEMAP。
const MIPVOLUMEMAP: u32 = 0x8000;
/// D3DPTEXTURECAPS_MIPCUBEMAP。
const MIPCUBEMAP: u32 = 0x1_0000;
/// D3DPTEXTURECAPS_CUBEMAP_POW2。
const CUBEMAP_POW2: u32 = 0x2_0000;
/// D3DPTEXTURECAPS_VOLUMEMAP_POW2。
const VOLUMEMAP_POW2: u32 = 0x4_0000;

/// d3dx9_35 が装置に順に聞く形式。
pub const FORMATS: [u32; 57] = [
    20, 21, 22, 23, 24, 40, 41, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36, 50, 51, 52, 81, 60, 61, 62, 63, 64, 67, 110, 117,
    u32::from_le_bytes(*b"UYVY"), u32::from_le_bytes(*b"RGBG"), u32::from_le_bytes(*b"YUY2"), u32::from_le_bytes(*b"GRGB"),
    u32::from_le_bytes(*b"DXT1"), u32::from_le_bytes(*b"DXT2"), u32::from_le_bytes(*b"DXT3"), u32::from_le_bytes(*b"DXT4"), u32::from_le_bytes(*b"DXT5"),
    70, 82, 71, 73, 75, 80, 77, 79, 83, 111, 112, 113, 114, 115, 116, u32::from_le_bytes(*b"AL16"), u32::from_le_bytes(*b" R16"),
];

/// [`FORMATS`] の番号ごとの、その形式が使えないときに選ぶ形式の番号 (先のものほど良い)。
const PREFERENCES: [&[u8]; 57] = [
    &[2, 15, 1, 14, 13, 17, 18, 3, 4, 7, 12, 8, 9, 11, 16],
    &[14, 18, 13, 17, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[15, 1, 14, 13, 17, 18, 3, 4, 7, 12, 8, 9, 11, 16],
    &[2, 15, 1, 14, 13, 17, 18, 4, 7, 12, 8, 9, 11, 16],
    &[3, 2, 15, 7, 1, 14, 13, 17, 18, 12, 8, 9, 11, 16],
    &[6, 1, 14, 18, 13, 17, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[5, 1, 14, 18, 13, 17, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[1, 13, 14, 17, 18, 8, 11, 4, 3, 2, 15, 12, 9, 16, 10],
    &[1, 14, 18, 13, 17, 7, 11, 12, 4, 3, 2, 15, 9, 16, 10],
    &[12, 4, 3, 2, 15, 11, 8, 7, 1, 14, 13, 17, 18, 16],
    &[11, 1, 14, 18, 8, 13, 17, 7],
    &[1, 14, 18, 8, 13, 17, 7, 9, 12, 4, 3, 2, 15, 16, 10],
    &[4, 3, 2, 15, 8, 7, 1, 14, 13, 17, 18, 9, 11, 16],
    &[17, 18, 1, 14, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[1, 18, 13, 17, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[2, 1, 14, 13, 17, 18, 3, 4, 7, 12, 8, 9, 11, 16],
    &[18, 13, 17, 2, 15, 1, 14, 3, 4, 7, 12, 8, 9, 11],
    &[13, 18, 1, 14, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[1, 13, 14, 17, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[2, 15, 22, 20, 1, 14, 13, 17, 18, 3, 4, 7, 12, 21, 8, 9, 11, 16],
    &[1, 14, 18, 13, 17, 21, 7, 8, 11, 19, 2, 15, 22, 3, 4, 12, 9, 16, 10],
    &[8, 20, 1, 14, 18, 13, 17, 7, 11, 12, 4, 3, 19, 2, 15, 22, 9, 16, 10],
    &[18, 13, 17, 19, 2, 15, 20, 1, 14, 3, 4, 7, 12, 21, 8, 9, 11, 16],
    &[27, 25, 26, 28, 29, 24],
    &[25, 28, 23, 27, 26, 29],
    &[28, 24, 23, 27, 26, 29],
    &[29, 28, 23, 27, 25, 24],
    &[29, 28, 23, 25, 26, 24],
    &[29, 25, 26, 24, 27, 23],
    &[26, 28, 27, 23, 25, 24],
    &[25, 28, 24, 23, 27, 26, 29],
    &[2, 15, 1, 14, 13, 17, 18, 3, 4, 7, 12, 8, 9, 11, 16],
    &[2, 15, 1, 14, 13, 17, 18, 3, 4, 7, 12, 8, 9, 11, 16],
    &[2, 15, 1, 14, 13, 17, 18, 3, 4, 7, 12, 8, 9, 11, 16],
    &[2, 15, 1, 14, 13, 17, 18, 3, 4, 7, 12, 8, 9, 11, 16],
    &[1, 13, 14, 17, 18, 7, 8, 11, 3, 2, 15, 4, 12, 9, 16, 10],
    &[1, 14, 18, 13, 17, 7, 8, 11, 3, 2, 15, 4, 12, 9, 16, 10],
    &[1, 14, 18, 13, 17, 7, 8, 11, 3, 2, 15, 4, 12, 9, 16, 10],
    &[1, 14, 18, 13, 17, 7, 8, 11, 3, 2, 15, 4, 12, 9, 16, 10],
    &[1, 14, 18, 13, 17, 7, 8, 11, 3, 2, 15, 4, 12, 9, 16, 10],
    &[45, 46, 42, 44, 47, 43],
    &[40, 42, 46, 44, 47, 45, 43],
    &[46, 44, 47, 45, 40, 43],
    &[47, 44, 45, 46, 42, 40],
    &[47, 43, 46, 42, 45, 40],
    &[46, 42, 40, 44, 47, 43],
    &[42, 44, 47, 45, 40, 43],
    &[44, 43, 46, 42, 45, 40],
    &[44, 47, 43, 46, 42, 45, 40],
    &[16, 18, 13, 17, 2, 15, 1, 14, 3, 4, 7, 12, 8, 9, 11],
    &[16, 18, 13, 17, 2, 15, 1, 14, 3, 4, 7, 12, 8, 9, 11],
    &[18, 1, 13, 14, 17, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[16, 18, 13, 17, 2, 15, 1, 14, 3, 4, 7, 12, 8, 9, 11],
    &[16, 18, 13, 17, 2, 15, 1, 14, 3, 4, 7, 12, 8, 9, 11],
    &[18, 1, 13, 14, 17, 7, 8, 11, 2, 15, 3, 4, 12, 9, 16, 10],
    &[18, 20, 1, 13, 14, 17, 21, 7, 8, 11, 22, 19, 2, 15, 3, 4, 12, 9, 16, 10],
    &[18, 13, 17, 2, 15, 1, 14, 3, 4, 7, 12, 8, 9, 11, 16],
];

/// 表に無い形式と D3DFMT_UNKNOWN の代わりの、最も良い形式の番号 (A8R8G8B8)。これも使えなければ A8R8G8B8 の代わりの順。
const UNKNOWN_FIRST: u8 = 1;

/// 装置の使える形式。[`FORMATS`] の番号ごとの 1 ビット。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Supported(pub u64);

impl Supported {
    /// `number` 番目の形式も使える。
    ///
    /// # 契約
    /// - 後: `number` のビットを立てた組。64 以上の番号では変わらない @test(a_supported_request_is_kept)
    #[must_use]
    pub const fn with(self, number: u32) -> Self {
        match 1u64.checked_shl(number) {
            Some(bit) => Supported(self.0 | bit),
            None => self,
        }
    }

    /// `number` 番目の形式を使えるか。
    ///
    /// # 契約
    /// - 後: ビットが立っていれば真。64 以上の番号は偽 @test(a_supported_request_is_kept)
    #[must_use]
    pub const fn has(self, number: u32) -> bool {
        match 1u64.checked_shl(number) {
            Some(bit) => self.0 & bit != 0,
            None => false,
        }
    }
}

/// 形式 `format` の [`FORMATS`] の番号。
fn number_of(format: u32) -> Option<u32> {
    (0..).zip(FORMATS).find_map(|(number, known)| (known == format).then_some(number))
}

/// 装置に形式を順に聞いている所。
#[derive(Clone, Copy, Debug)]
pub struct Question {
    /// 頼まれた形式。
    pub requested: u32,
    /// 答えの出た形式の番号。
    pub number: u32,
}

/// `number` 番目の形式について CheckDeviceFormat が答えた後に、次に聞く番号。もう聞かなければ `None`。
///
/// # 契約
/// - 後: 頼まれた形式が使えると答えられたらそこで終わる。他は表の終わりまで順に聞く @test(the_walk_stops_at_a_supported_request) @test(sake::guests d3dxtexture::the_default_host_matches_windows)
#[must_use]
pub fn next_question(Question { requested, number }: Question, accepted: bool) -> Option<u32> {
    if accepted && number_of(requested) == Some(number) {
        return None;
    }
    number.checked_add(1).filter(|&next| usize::try_from(next).is_ok_and(|at| at < FORMATS.len()))
}

/// 頼まれた形式 `requested` の代わりに使う形式。使えるものが無ければ `None` (D3DERR_NOTAVAILABLE)。
///
/// # 契約
/// - 拒む: 頼まれた形式もその代わりも使えなければ `None`
/// - 後: 頼まれた形式が使えればそのもの。他は使える形式 @test(a_supported_request_is_kept) @test(the_choice_is_supported) @test(sake::guests d3dxtexture::the_default_host_matches_windows)
#[must_use]
pub fn choose(requested: u32, supported: Supported) -> Option<u32> {
    let (first, rest) = match number_of(requested) {
        Some(number) => (u8::try_from(number).ok()?, number),
        None => (UNKNOWN_FIRST, u32::from(UNKNOWN_FIRST)),
    };
    let ranked = PREFERENCES.get(usize::try_from(rest).ok()?)?;
    let chosen = std::iter::once(&first).chain(ranked.iter()).map(|&number| u32::from(number)).find(|&number| supported.has(number))?;
    FORMATS.get(usize::try_from(chosen).ok()?).copied()
}

/// テクスチャの使い方と置き場。
#[derive(Clone, Copy, Debug)]
pub struct Storage {
    /// D3DUSAGE。
    pub usage: u32,
    /// D3DPOOL。
    pub pool: u32,
}

/// 使い方と置き場の組を、装置に聞かずに断るか。
///
/// # 契約
/// - 後: D3DUSAGE_WRITEONLY か、SCRATCH より大きい置き場なら真 @test(sake::guests d3dxtexture::the_default_host_matches_windows)
#[must_use]
pub const fn refused(Storage { usage, pool }: Storage) -> bool {
    usage & WRITEONLY != 0 || pool > SCRATCH
}

/// 置き場が scratch のときの形式。装置に聞かないので、D3DFMT_UNKNOWN だけを直す。
///
/// # 契約
/// - 後: D3DFMT_UNKNOWN は A8R8G8B8、他はそのまま @test(sake::guests d3dxtexture::the_default_host_matches_windows)
#[must_use]
pub const fn scratch_format(requested: u32) -> u32 {
    if requested == UNKNOWN { A8R8G8B8 } else { requested }
}

/// テクスチャの形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
    const fn power_cap(self) -> u32 {
        match self {
            Kind::Flat => POW2,
            Kind::Cube => CUBEMAP_POW2,
            Kind::Volume => VOLUMEMAP_POW2,
        }
    }

    /// 段を持てる能力の旗。
    const fn mip_cap(self) -> u32 {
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
const fn in_blocks(format: u32) -> bool {
    matches!(&format.to_le_bytes(), b"DXT1" | b"DXT2" | b"DXT3" | b"DXT4" | b"DXT5")
}

/// 辺 `side` 以上の最も小さい 2 の冪。32 ビットで表せなければ 0 (32 ビットの計算の折り返し)。
fn power_of_two(side: u32) -> u32 {
    side.checked_next_power_of_two().absent(Absent::OutOfRange, 0)
}

/// 平面の装置の限り `limits` に合わせた幅と高さ。最大の辺、縦横の比の順。
fn clamped((width, height): (u32, u32), limits: Limits) -> (u32, u32) {
    let (width, height) = (width.min(limits.max_width), height.min(limits.max_height));
    if limits.max_aspect == 0 {
        return (width, height);
    }
    (width.min(height.saturating_mul(limits.max_aspect)), height.min(width.saturating_mul(limits.max_aspect)))
}

/// 指定の値を直す前の幅・高さ・奥行き。
fn sides(kind: Kind, asked: Extent) -> [u32; 3] {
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
fn fitted(kind: Kind, [width, height, depth]: [u32; 3], asked_mips: u32, block: bool, limits: Limits) -> [u32; 3] {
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

#[cfg(test)]
mod tests;
