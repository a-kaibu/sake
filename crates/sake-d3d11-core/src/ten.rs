//! Direct3D 10 と 10.1 の資源の説明の確かめ方と、D3D10 の面に見せる説明。
//!
//! D3D10 の資源は D3D11 の資源として作る ([`super::describe`])。ここは段階ごとの違いと、旗の語の違いを扱う。
//! 受ける組と拒む組は実機 (guest/d3d10res.golden、guest/d3d10lim.golden、guest/d3d10fmt.golden) の答え。

use sake_num::{Absent, OrAbsent as _};
use super::describe::{Refused, Unmeasured, buffer as buffer11, linear as linear11, plane as plane11, volume as volume11};
use super::resource::{BIND_TARGET, BIND_UNORDERED, MISC_CUBE, MISC_MIPS, MISC_STRUCTURED, Resource, Shape};

/// D3D10_RESOURCE_MISC_SHARED。D3D11 も同じ値。
const SHARED: u32 = 2;
/// D3D10_RESOURCE_MISC_SHARED_KEYEDMUTEX。
const KEYED_10: u32 = 0x10;
/// D3D10_RESOURCE_MISC_GDI_COMPATIBLE。
const GDI_10: u32 = 0x20;
/// D3D11_RESOURCE_MISC_SHARED_KEYEDMUTEX。
const KEYED_11: u32 = 0x100;
/// D3D11_RESOURCE_MISC_GDI_COMPATIBLE。
const GDI_11: u32 = 0x200;
/// D3D10 の知る結び先の全て (頂点・索引・定数・シェーダ・流し出し・描く先・深さ)。
const BINDS: u32 = 0x7F;
/// D3D10 の段階の 1D のテクスチャの幅の上限。
const LONGEST_LINE: u32 = 8192;
/// 全ての段を持つ 2D のテクスチャの一辺の上限。
const LONGEST_CHAIN: u32 = 8192;
/// D3D10 の段階のテクスチャの枚の上限。
const MOST_SLICES: u32 = 512;
/// DXGI_FORMAT_R9G9B9E5_SHAREDEXP。
const SHARED_EXPONENT: u32 = 0x43;
/// DXGI_FORMAT_B5G6R5_UNORM。10.0 が受けない形はこの番号から後。
const FIRST_AFTER_TEN: u32 = 0x55;
/// DXGI_FORMAT_BC6H_TYPELESS。
const BC6H: u32 = 0x5E;
/// DXGI_FORMAT_BC7_UNORM_SRGB。
const BC7: u32 = 0x63;

/// D3D10 の面の作成の決まりを選ぶ段階。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Profile {
    /// D3D_FEATURE_LEVEL_10_0。
    Ten,
    /// D3D_FEATURE_LEVEL_10_1。
    TenOne,
    /// D3D11 の装置が、ID3D10Device の形の状態を作った後に見せる面。大きさ・形・結び先は D3D11 の決まりで、旗の値は D3D10。
    Emulated,
}

impl Profile {
    /// 能力の段 `level` の段階。
    ///
    /// # 契約
    /// - 拒む: 測っていない段 (9 の段) は `None`
    /// - 後: 0xA000 は 10.0、0xA100 は 10.1 @test(tests::only_the_two_direct3d_10_levels_have_profiles)
    #[must_use]
    pub const fn of(level: u32) -> Option<Profile> {
        match level {
            0xA000 => Some(Profile::Ten),
            0xA100 => Some(Profile::TenOne),
            _ => None,
        }
    }
}

/// D3D10 の旗を、受けるものなら D3D11 の旗で返す。
///
/// # 契約
/// - 拒む: 実機の拒む旗は `Bad`、測っていない旗は `Unmeasured`
/// - 後: 受ける旗は共有と、テクスチャのミップの生成と立方体 @test(tests::the_flags_of_a_resource)
const fn flags(misc: u32, shape: Shape, profile: Profile) -> Result<u32, Refused> {
    let flags = match shape {
        Shape::Buffer => Unmeasured::BufferFlags,
        Shape::Line | Shape::Plane | Shape::Volume => Unmeasured::TextureFlags,
    };
    let keyed = match profile {
        Profile::Ten | Profile::TenOne => KEYED_10,
        // 11 の装置の面は鍵の排他を受ける (作れる資源がまだ無いので、下で測っていない旗になる)。
        Profile::Emulated => 0,
    };
    if misc & (keyed | MISC_STRUCTURED | KEYED_11 | GDI_11) != 0 || (matches!(shape, Shape::Buffer) && misc & MISC_MIPS != 0) {
        return Err(Refused::Bad);
    }
    let known = match shape {
        Shape::Buffer => SHARED,
        Shape::Line | Shape::Plane | Shape::Volume => SHARED | MISC_MIPS | MISC_CUBE,
    };
    if misc & (KEYED_10 | GDI_10 | !known) != 0 {
        return Err(Refused::Unmeasured(flags));
    }
    Ok(misc)
}

/// 結び先を確かめる。
///
/// # 契約
/// - 拒む: 順番の無いアクセスは `Bad`、D3D10 の知らない結び先は `Unmeasured`
/// - 後: 受ける結び先はそのまま @test(tests::unordered_access_is_refused)
const fn binding(bind: u32, unmeasured: Unmeasured, profile: Profile) -> Result<(), Refused> {
    if matches!(profile, Profile::Emulated) {
        Ok(())
    } else if bind & BIND_UNORDERED != 0 {
        Err(Refused::Bad)
    } else if bind & !BINDS != 0 {
        Err(Refused::Unmeasured(unmeasured))
    } else {
        Ok(())
    }
}

/// テクスチャの形を段階が受けるか確かめる。
///
/// # 契約
/// - 拒む: BC6H と BC7、描く先の R9G9B9E5、10.0 の B5G6R5 より後の番号は `Bad`
/// - 後: 他の形は D3D11 の確かめ方に任せる @test(sake::guests d3d10fmt::the_default_host_matches_windows)
const fn formatted(format: u32, bind: u32, profile: Profile) -> Result<(), Refused> {
    let newer = format >= BC6H && format <= BC7;
    let exponent = format == SHARED_EXPONENT && bind & BIND_TARGET != 0;
    let refused = match profile {
        Profile::Ten => newer || exponent || format >= FIRST_AFTER_TEN,
        Profile::TenOne => newer || exponent,
        Profile::Emulated => false,
    };
    if refused { Err(Refused::Bad) } else { Ok(()) }
}

/// D3D11 の資源の旗を、作った時の旗 `misc` に戻す。
///
/// # 契約
/// - 後: 説明の末尾の語と資源の旗が `misc` @test(tests::a_shared_resource_keeps_its_flag)
fn flagged(mut made: Resource<()>, misc: u32) -> Resource<()> {
    let at = match made.shape {
        Shape::Buffer => made.desc.get_mut(4),
        Shape::Line | Shape::Plane | Shape::Volume => made.desc.last_mut(),
    };
    if let Some(word) = at {
        *word = misc;
    }
    Resource { misc, ..made }
}

/// D3D10_BUFFER_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`
/// - 後: D3D11 の同じバッファ (歩幅 0) @test(sake::guests d3d10res::the_default_host_matches_windows) @test(tests::a_buffer_is_the_direct3d_11_buffer)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn buffer(desc: [u32; 5], profile: Profile) -> Result<Resource<()>, Refused> {
    let [size, usage, bind, cpu, misc] = desc;
    binding(bind, Unmeasured::BufferFlags, profile)?;
    let misc = flags(misc, Shape::Buffer, profile)?;
    Ok(flagged(buffer11([size, usage, bind, cpu, 0, 0])?, misc))
}

/// D3D10_TEXTURE1D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 幅は 8192、枚は 512 まで @test(sake::guests d3d10lim::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn linear(desc: [u32; 8], profile: Profile) -> Result<Resource<()>, Refused> {
    let [width, mips, array, format, usage, bind, cpu, misc] = desc;
    binding(bind, Unmeasured::TextureFlags, profile)?;
    formatted(format, bind, profile)?;
    if !matches!(profile, Profile::Emulated) && (width > LONGEST_LINE || array > MOST_SLICES) {
        return Err(Refused::Bad);
    }
    let misc = flags(misc, Shape::Line, profile)?;
    Ok(flagged(linear11([width, mips, array, format, usage, bind, cpu, misc & !SHARED])?, misc))
}

/// D3D10_TEXTURE2D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 10.0 の立方体は 6 枚だけ、10.1 は 6 枚より多ければ 6 の倍数でなくても受ける @test(sake::guests d3d10lim::the_default_host_matches_windows) @test(tests::cube_arrays_need_ten_one)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn plane(desc: [u32; 11], profile: Profile) -> Result<Resource<()>, Refused> {
    let [width, height, mips, array, format, samples, grade, usage, bind, cpu, misc] = desc;
    binding(bind, Unmeasured::TextureFlags, profile)?;
    formatted(format, bind, profile)?;
    let ten = !matches!(profile, Profile::Emulated);
    if ten && array > MOST_SLICES {
        return Err(Refused::Bad);
    }
    if ten && (width > LONGEST_CHAIN || height > LONGEST_CHAIN) {
        match mips {
            0 => return Err(Refused::Bad),
            1 => {}
            _ => return Err(Refused::Unmeasured(Unmeasured::HugeTexture)),
        }
    }
    let misc = flags(misc, Shape::Plane, profile)?;
    let cube = misc & MISC_CUBE != 0;
    if cube && matches!(profile, Profile::Ten) && array != 6 {
        return Err(Refused::Bad);
    }
    // 10.1 の、6 の倍数でない枚の立方体は、立方体の旗を外して確かめる。
    let loose = ten && cube && array > 6 && !array.is_multiple_of(6) && width == height;
    let asked = misc & !(SHARED | if loose { MISC_CUBE } else { 0 });
    Ok(flagged(plane11([width, height, mips, array, format, samples, grade, usage, bind, cpu, asked])?, misc))
}

/// D3D10_TEXTURE3D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: D3D11 の同じテクスチャ @test(sake::guests d3d10lim::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn volume(desc: [u32; 9], profile: Profile) -> Result<Resource<()>, Refused> {
    let [width, height, depth, mips, format, usage, bind, cpu, misc] = desc;
    binding(bind, Unmeasured::TextureFlags, profile)?;
    formatted(format, bind, profile)?;
    let misc = flags(misc, Shape::Volume, profile)?;
    Ok(flagged(volume11([width, height, depth, mips, format, usage, bind, cpu, misc & !SHARED])?, misc))
}

/// D3D11 の資源の旗を D3D10 の旗にする。D3D10 に無い旗は落ちる。
///
/// # 契約
/// - 後: ミップの生成・共有・立方体はそのまま、鍵の排他と GDI は D3D10 の値 @test(sake::guests d3d10lim::the_default_host_matches_windows) @test(tests::direct3d_11_flags_turn_into_direct3d_10_flags)
#[must_use]
pub const fn flags_seen(misc: u32) -> u32 {
    let keyed = if misc & KEYED_11 == 0 { 0 } else { KEYED_10 };
    let gdi = if misc & GDI_11 == 0 { 0 } else { GDI_10 };
    (misc & (MISC_MIPS | SHARED | MISC_CUBE)) | keyed | gdi
}

/// D3D10 の面の GetDesc が書く語。
///
/// # 契約
/// - 後: バッファは歩幅の無い 5 語、テクスチャは D3D11 と同じ並びで末尾が D3D10 の旗 @test(sake::guests d3d10res::the_default_host_matches_windows) @test(tests::the_direct3d_10_description_of_a_resource)
#[must_use]
pub fn described<M>(resource: &Resource<M>) -> Vec<u32> {
    let words = match resource.shape {
        Shape::Buffer => resource.desc.get(..4),
        Shape::Line | Shape::Plane | Shape::Volume => resource.desc.split_last().map(|(_, rest)| rest),
    };
    words.absent_default(Absent::PastEnd).iter().copied().chain(core::iter::once(flags_seen(resource.misc))).collect()
}

/// 能力の段 `level` の D3D10 の装置が受けるシェーダの版の上限。
///
/// # 契約
/// - 後: 10.0 の装置は 4.0、10.1 の装置は 4.1 @test(sake::guests d3d10objects::the_default_host_matches_windows)
#[must_use]
pub const fn shader_model(level: u32) -> (u32, u32) {
    match Profile::of(level) {
        Some(Profile::Ten) => (4, 0),
        Some(Profile::TenOne | Profile::Emulated) | None => (4, 1),
    }
}

/// 機能の段 `level` の D3D10 の装置の、頂点のバッファの口の数。
///
/// # 契約
/// - 後: 10.0 は 16、ほかは 32 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[must_use]
pub const fn vertex_slots(level: u32) -> u32 {
    match Profile::of(level) {
        Some(Profile::Ten) => 16,
        Some(Profile::TenOne | Profile::Emulated) | None => 32,
    }
}

/// D3D10 の装置に無い形 (BC6H と BC7 の組) か。
///
/// # 契約
/// - 後: 0x5E から 0x63 なら真 @test(sake::guests d3d10pipe::the_default_host_matches_windows)
#[must_use]
pub const fn after_ten(format: u32) -> bool {
    format >= BC6H && format <= BC7
}

/// ある水準の装置が形に許す使い道。
#[derive(Clone, Copy, Debug)]
pub struct Support {
    /// DXGI_FORMAT の番号。
    pub format: u32,
    /// 装置の機能の水準。
    pub level: u32,
    /// D3D11 の装置の答える使い道の旗。
    pub uses: u32,
}

/// 機能の段 `level` の D3D10 の装置の CheckFormatSupport の旗。`support` は D3D11 の装置の旗。
///
/// D3D11 にだけある旗 (型付きの順序の無いアクセスと比べる集め) を落とす。集め (gather) は 10.0 に無く、10.1 では赤だけの形と動画の
/// 形にある。10.0 は符号付き正規化の形で混ぜられず、深さの形の標本を読み出せない。
///
/// # 契約
/// - 後: 上の規則の旗。D3D10 に無い形は 0 @test(sake::guests d3d10pipe::the_default_host_matches_windows) @test(tests::ten_formats_never_gain_uses)
#[must_use]
pub const fn format_support(asked: Support) -> u32 {
    let Support { format, level, uses: support } = asked;
    if after_ten(format) {
        return 0;
    }
    if format == SHARED_EXPONENT {
        return SHARED_EXPONENT_USES;
    }
    let kept = support & !(TYPED_UNORDERED | GATHER_COMPARE);
    match Profile::of(level) {
        Some(Profile::Ten) => {
            let lost = match format {
                // R16G16B16A16・R8G8B8A8・R16G16・R8G8・R16・R8 の SNORM
                13 | 31 | 37 | 51 | 58 | 63 => BLENDABLE,
                // D32_FLOAT_S8X24・D32_FLOAT・D24_UNORM_S8・D16 の深さの組
                21 | 22 | 46 | 47 => MULTISAMPLE_LOAD,
                _ => 0,
            };
            kept & !(GATHER | lost)
        }
        Some(Profile::TenOne | Profile::Emulated) | None => match format {
            21 | 41 | 46 | 54 | 56 | 58 | 61 | 63 | 100..=105 | 107..=109 => kept,
            _ => kept & !GATHER,
        },
    }
}

/// D3D11_FORMAT_SUPPORT_BLENDABLE。
const BLENDABLE: u32 = 0x8000;
/// D3D11_FORMAT_SUPPORT_MULTISAMPLE_LOAD。
const MULTISAMPLE_LOAD: u32 = 0x0040_0000;
/// D3D11_FORMAT_SUPPORT_SHADER_GATHER。
const GATHER: u32 = 0x0080_0000;
/// D3D11_FORMAT_SUPPORT_TYPED_UNORDERED_ACCESS_VIEW。
const TYPED_UNORDERED: u32 = 0x0200_0000;
/// D3D11_FORMAT_SUPPORT_SHADER_GATHER_COMPARISON。
const GATHER_COMPARE: u32 = 0x0400_0000;
/// D3D10 の装置の R9G9B9E5_SHAREDEXP の旗。
const SHARED_EXPONENT_USES: u32 = 0x0002_13F0;

#[cfg(test)]
mod tests;
