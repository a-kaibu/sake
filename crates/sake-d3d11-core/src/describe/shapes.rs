//! バッファとテクスチャの説明を確かめる。
use super::*;

/// D3D11_BUFFER_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない旗は `Unmeasured`
/// - 後: 定数のバッファは 16 の倍数だけの大きさで他の結び先と組まない。構造の歩幅は STRUCTURED のときだけ残る @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn buffer(desc: [u32; 6]) -> Result<Resource<()>, Refused> {
    let [size, usage, bind, cpu, misc, stride] = desc;
    let usage = Access { usage, bind, cpu }.usage().ok_or(Refused::Bad)?;
    // バッファは NT ハンドルで共有できない (guest/d3d11nthandle.golden の buffer)。
    if misc & MISC_SHARED_NT != 0 {
        return Err(Refused::Bad);
    }
    if bind & !(0x4FF) != 0 || misc & !(MISC_INDIRECT | MISC_RAW | MISC_STRUCTURED | MISC_SHARING) != 0 {
        return Err(Refused::Unmeasured(Unmeasured::BufferFlags));
    }
    let structured = misc & MISC_STRUCTURED != 0;
    let views = bind & (BIND_SHADER | BIND_UNORDERED) != 0;
    let odd = size == 0
        || bind & BIND_DEPTH != 0
        || (bind & BIND_CONSTANT != 0 && (bind != BIND_CONSTANT || !size.is_multiple_of(16)))
        || (usage == Usage::Default && cpu != 0)
        || misc & MISC_SHARING == MISC_SHARING
        || (usage == Usage::Dynamic && misc & MISC_SHARING != 0)
        || (structured && (stride == 0 || !stride.is_multiple_of(4) || stride > 2048 || !size.is_multiple_of(stride) || misc & MISC_RAW != 0))
        || (misc & MISC_RAW != 0 && !views);
    if odd {
        return Err(Refused::Bad);
    }
    let stride = if structured { stride } else { 0 };
    let unit = Unit { bytes: 1, block: Block::Texel };
    let level = Level { offset: 0, row: size, slice: size, size: [size, 1, 1] };
    Ok(Resource {
        shape: Shape::Buffer, desc: vec![size, desc[1], bind, cpu, misc, stride], format: 0, unit, mips: 1, array: 1, samples: 1,
        usage, bind, cpu, misc, priority: NORMAL, floor: 0, levels: vec![level], memory: (),
        layout: 0,
        opened: BTreeMap::new(),
    })
}

/// 寸法 `size` の段の数。0 は 1x1x1 までの全ての段。
///
/// # 契約
/// - 拒む: 全ての段より多ければ `None`
/// - 後: 0 なら一番長い辺を 1 になるまで半分にした数、他は渡した数 @test(sake::guests d3d11make::the_default_host_matches_windows) @kani(d3d11_mip_counts)
#[must_use]
pub const fn mips(size: [u32; 3], asked: u32) -> Option<u32> {
    let [width, height, depth] = size;
    let whole = 32u32.saturating_sub((width | height | depth).leading_zeros());
    match asked {
        0 => Some(whole),
        asked if asked <= whole => Some(asked),
        _ => None,
    }
}

/// テクスチャの説明の、どの次元にも共通の欄。
#[derive(Clone, Copy, Debug)]
pub(super) struct Texels {
    /// 幅・高さ・奥行き。
    size: [u32; 3],
    /// 段の数。
    mips: u32,
    /// 枚の数。
    array: u32,
    /// DXGI_FORMAT。
    format: u32,
    /// 標本の数。
    samples: u32,
    /// 使い方。
    access: Access,
    /// その他の旗。
    misc: u32,
}

/// 結び先 `bind` を形 `format` が受けるか。
///
/// # 契約
/// - 後: どの結び先にも、形の使い道の旗がある。旗が無くても、B8G8R8X8_TYPELESS と 2D の sRGB の二つの形は順番の無い見え方の、2D の R10G10B10_XR_BIAS_A2 は深さの他の全ての結び先を受ける @test(sake::guests d3d11make::the_default_host_matches_windows) @test(sake::guests d3d11lines::the_default_host_matches_windows)
pub(super) fn bound(shape: Shape, format: u32, bind: u32) -> bool {
    let spare = match (shape, format) {
        (_, BGRX_TYPELESS) | (Shape::Plane, RGBA_SRGB | BGRA_SRGB) => BIND_UNORDERED,
        (Shape::Plane, XR_BIAS) => BIND_SHADER | BIND_TARGET | BIND_UNORDERED,
        _ => 0,
    };
    [(BIND_SHADER, SHADER), (BIND_TARGET, TARGET), (BIND_DEPTH, DEPTH), (BIND_UNORDERED, UNORDERED)]
        .iter()
        .all(|(flag, bits)| bind & flag == 0 || serves(format, Uses(*bits)) || spare & flag != 0)
}

/// NT ハンドルの旗の付いたテクスチャの形。
#[derive(Clone, Copy, Debug)]
struct Sharing {
    shape: Shape,
    bind: u32,
    usage: Usage,
    samples: u32,
    misc: u32,
}

/// NT ハンドルの旗の付いたテクスチャを受けるか。
///
/// # 契約
/// - 拒む: 共有の旗の無い組、2D でない形、標本が幾つもある組、立方体、深さの結び先、動的と読み返し用は `Bad`。書き換えない使い方と他の旗は `Unmeasured`
/// - 後: 他は受ける @test(sake::guests d3d11nthandle::the_default_host_matches_windows)
fn nt_shared(Sharing { shape, bind, usage, samples, misc }: Sharing) -> Result<(), Refused> {
    let plain = shape == Shape::Plane && samples == 1 && misc & MISC_CUBE == 0 && bind & BIND_DEPTH == 0;
    if misc & MISC_SHARING == 0 || !plain || matches!(usage, Usage::Dynamic | Usage::Staging) {
        return Err(Refused::Bad);
    }
    if usage == Usage::Immutable || misc & !(MISC_SHARED_NT | MISC_SHARING) != 0 {
        return Err(Refused::Unmeasured(Unmeasured::TextureFlags));
    }
    Ok(())
}

/// 共通の欄を確かめ、資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 段の数を数え直した資源 (中身は空) @test(sake::guests d3d11make::the_default_host_matches_windows)
pub(super) fn texture(shape: Shape, texels: Texels, room: u32) -> Result<Resource<()>, Refused> {
    let Texels { size, mips: asked, array, format, samples, access, misc } = texels;
    if support(format) & room == 0 {
        return Err(Refused::Bad);
    }
    let unit = unit(format).ok_or(Refused::Unmeasured(Unmeasured::VideoFormat))?;
    let usage = access.usage().ok_or(Refused::Bad)?;
    let Access { bind, cpu, .. } = access;
    let count = mips(size, asked).ok_or(Refused::Bad)?;
    let [width, height, _] = size;
    let [wide, high] = unit.block.edges();
    let known = BIND_SHADER | BIND_TARGET | BIND_DEPTH | BIND_UNORDERED;
    let odd = size.contains(&0)
        || array == 0
        || bind & (BIND_VERTEX | BIND_INDEX | BIND_CONSTANT | BIND_STREAM) != 0
        || (bind & BIND_DEPTH != 0 && bind & (BIND_TARGET | BIND_UNORDERED) != 0)
        || !bound(shape, format, bind)
        || !width.is_multiple_of(wide)
        || !height.is_multiple_of(high)
        || misc & MISC_SHARING == MISC_SHARING
        || (usage == Usage::Dynamic && (count != 1 || array != 1 || misc & MISC_SHARING != 0))
        || (samples > 1 && (count != 1 || usage != Usage::Default || cpu != 0));
    if odd {
        return Err(Refused::Bad);
    }
    if bind & !known != 0 || cpu & !(CPU_WRITE | CPU_READ) != 0 || misc & !(MISC_MIPS | MISC_CUBE | MISC_CLAMP | MISC_SHARING | MISC_SHARED_NT) != 0 {
        return Err(Refused::Unmeasured(Unmeasured::TextureFlags));
    }
    if misc & MISC_MIPS != 0 && (bind & (BIND_TARGET | BIND_SHADER) != BIND_TARGET | BIND_SHADER || !serves(format, Uses(TARGET))) {
        return Err(Refused::Bad);
    }
    if misc & MISC_SHARED_NT != 0 {
        nt_shared(Sharing { shape, bind, usage, samples, misc })?;
    }
    let (levels, _) = layout(unit, Chain { size, mips: count, array }).ok_or(Refused::TooBig)?;
    Ok(Resource { shape, desc: Vec::new(), format, unit, mips: count, array, samples, usage, bind, cpu, misc, priority: NORMAL, floor: 0, levels, memory: (), layout: 0, opened: BTreeMap::new() })
}

/// D3D11_TEXTURE1D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 幅は 16384、枚は 2048 まで。立方体にはならない @test(sake::guests d3d11lines::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn linear(desc: [u32; 8]) -> Result<Resource<()>, Refused> {
    let [width, asked, array, format, usage, bind, cpu, misc] = desc;
    if width >= LONGEST || array > MOST_SLICES || misc & MISC_CUBE != 0 {
        return Err(Refused::Bad);
    }
    let texels = Texels { size: [width, 1, 1], mips: asked, array, format, samples: 1, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Line, texels, TEXTURE_1D)?;
    Ok(Resource { desc: vec![width, made.mips, array, format, usage, bind, cpu, misc], ..made })
}

/// D3D11_TEXTURE2D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 立方体は正方形で枚が 6 の倍数、標本の数は形が受けて質が 0 @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn plane(desc: [u32; 11]) -> Result<Resource<()>, Refused> {
    let [width, height, asked, array, format, samples, grade, usage, bind, cpu, misc] = desc;
    if width > LONGEST || height > LONGEST {
        return Err(Refused::Unmeasured(Unmeasured::HugeTexture));
    }
    let cube = misc & MISC_CUBE != 0 && (width != height || !array.is_multiple_of(6));
    let sampled = samples.is_power_of_two() && samples <= 16 && quality(table(format), samples).is_ok_and(|levels| grade < levels);
    if cube || !sampled || array > MOST_SLICES {
        return Err(Refused::Bad);
    }
    let texels = Texels { size: [width, height, 1], mips: asked, array, format, samples, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Plane, texels, TEXTURE_2D)?;
    Ok(Resource { desc: vec![width, height, made.mips, array, format, samples, grade, usage, bind, cpu, misc], ..made })
}

/// D3D11_TEXTURE2D_DESC1 (版0の語の後に並べ方) から資源を組む。
///
/// # 契約
/// - 拒む: 既定の使い方で 0 でない並べ方は `Bad`。他は [`plane`] と同じ
/// - 後: CPU から触る使い方と書き換えない使い方は、並べ方をどの値でも受けて覚える @test(sake::guests d3d11planes::the_default_host_matches_windows) @test(tests::a_default_texture_takes_no_layout)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn plane1(desc: [u32; 12]) -> Result<Resource<()>, Refused> {
    let [a, b, c, d, e, f, g, h, i, j, k, layout] = desc;
    laid(plane([a, b, c, d, e, f, g, h, i, j, k])?, layout)
}

/// D3D11_TEXTURE3D_DESC1 (版0の語の後に並べ方) から資源を組む。
///
/// # 契約
/// - 拒む: 既定の使い方で 0 でない並べ方は `Bad`。他は [`volume`] と同じ
/// - 後: CPU から触る使い方と書き換えない使い方は、並べ方をどの値でも受けて覚える @test(sake::guests d3d11planes::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn volume1(desc: [u32; 10]) -> Result<Resource<()>, Refused> {
    let [a, b, c, d, e, f, g, h, i, layout] = desc;
    laid(volume([a, b, c, d, e, f, g, h, i])?, layout)
}

/// 並べ方 `layout` を付ける。
///
/// # 契約
/// - 拒む: 既定の使い方で 0 でない並べ方は `Bad`
/// - 後: 並べ方だけを変えた資源 @test(tests::a_default_texture_takes_no_layout)
pub(super) fn laid(made: Resource<()>, layout: u32) -> Result<Resource<()>, Refused> {
    if made.usage == Usage::Default && layout != 0 {
        return Err(Refused::Bad);
    }
    Ok(Resource { layout, ..made })
}

/// D3D11_TEXTURE3D_DESC から資源を組む。
///
/// # 契約
/// - 拒む: 実機の拒む組は `Bad`、測っていない組は `Unmeasured`、大きさがあふれれば `TooBig`
/// - 後: 深さの面にはならず、一辺は 2048 まで @test(sake::guests d3d11make::the_default_host_matches_windows)
///
/// # Errors
/// 実機が拒むか、答えを測っていない説明。
pub fn volume(desc: [u32; 9]) -> Result<Resource<()>, Refused> {
    let [width, height, depth, asked, format, usage, bind, cpu, misc] = desc;
    if [width, height, depth].iter().any(|edge| *edge > DEEPEST) || bind & BIND_DEPTH != 0 || misc & MISC_CUBE != 0 {
        return Err(Refused::Bad);
    }
    let texels = Texels { size: [width, height, depth], mips: asked, array: 1, format, samples: 1, access: Access { usage, bind, cpu }, misc };
    let made = texture(Shape::Volume, texels, TEXTURE_3D)?;
    Ok(Resource { desc: vec![width, height, depth, made.mips, format, usage, bind, cpu, misc], ..made })
}
