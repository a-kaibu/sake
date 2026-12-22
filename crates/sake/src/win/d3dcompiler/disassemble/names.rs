//! 逆アセンブルの文の中の、レジスタの種類・資源の次元と型・決まった意味・精度の名前。

/// 番号の並べ方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Order {
    /// 名前に続けて全部。
    Joined,
    /// 一つなら名前に続け、二つより多ければ全部 `[]` の中。
    Boxed,
    /// 先頭は名前に続け、残りは `[]` の中。
    Array,
    /// 一つなら `[]` の中、二つより多ければ [`Order::Array`]。
    This,
}

/// レジスタの種類 `kind` の名前と番号の並べ方。
///
/// # 契約
/// - 拒む: 無い種類と、即値 (4 と 5) なら `None`
/// - 後: 種類の名前 @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 種類はどの値でも (無い種類は拒む)
#[flux_rs::spec(fn(u32) -> Option<(&str, Order)>)]
pub(super) const fn register(kind: u32) -> Option<(&'static str, Order)> {
    Some(match kind {
        0x00 => ("r", Order::Joined),
        0x01 => ("v", Order::Boxed),
        0x02 => ("o", Order::Boxed),
        0x03 => ("x", Order::Array),
        0x06 => ("s", Order::Array),
        0x07 => ("t", Order::Array),
        0x08 => ("cb", Order::Array),
        0x09 => ("icb", Order::Joined),
        0x0A => ("label", Order::Joined),
        0x0B => ("vPrim", Order::Joined),
        0x0C => ("oDepth", Order::Joined),
        0x0D => ("null", Order::Joined),
        0x0E => ("rasterizer", Order::Joined),
        0x0F => ("oMask", Order::Joined),
        0x10 => ("m", Order::Joined),
        0x11 => ("fb", Order::Joined),
        0x12 => ("ft", Order::Joined),
        0x13 => ("fp", Order::Array),
        0x14 => ("iv", Order::Array),
        0x15 => ("ov", Order::Array),
        0x16 => ("vOutputControlPointID", Order::Joined),
        0x17 => ("vForkInstanceID", Order::Joined),
        0x18 => ("vJoinInstanceID", Order::Joined),
        0x19 => ("vicp", Order::Boxed),
        0x1A => ("vocp", Order::Boxed),
        0x1B => ("vpc", Order::Joined),
        0x1C => ("vDomain", Order::Joined),
        0x1D => ("this", Order::This),
        0x1E => ("u", Order::Array),
        0x1F => ("g", Order::Joined),
        0x20 => ("vThreadID", Order::Joined),
        0x21 => ("vThreadGroupID", Order::Joined),
        0x22 => ("vThreadIDInGroup", Order::Joined),
        0x23 => ("vCoverage", Order::Joined),
        0x24 => ("vThreadIDInGroupFlattened", Order::Joined),
        0x25 => ("vGSInstanceID", Order::Joined),
        0x26 => ("oDepthGE", Order::Joined),
        0x27 => ("oDepthLE", Order::Joined),
        0x28 => ("vCycleCounter", Order::Joined),
        0x29 => ("oStencilRef", Order::Joined),
        0x2A => ("vInnerCoverage", Order::Joined),
        _ => return None,
    })
}

/// 資源の次元 `number` の名前。
///
/// # 契約
/// - 後: 次元の名前。無い番号は `<unknown dimension>` @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn dimension(number: u32) -> &'static str {
    match number {
        1 => "buffer",
        2 => "texture1d",
        3 => "texture2d",
        4 => "texture2dms",
        5 => "texture3d",
        6 => "texturecube",
        7 => "texture1darray",
        8 => "texture2darray",
        9 => "texture2dmsarray",
        10 => "texturecubearray",
        11 => "raw_buffer",
        12 => "structured_buffer",
        _ => "<unknown dimension>",
    }
}

/// 資源の要素の型 `number` (4 ビット) の名前。
///
/// # 契約
/// - 後: 型の名前。無い番号は `<unknown resource return type>` @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn component(number: u32) -> &'static str {
    match number {
        1 => "unorm",
        2 => "snorm",
        3 => "sint",
        4 => "uint",
        5 => "float",
        6 => "mixed",
        7 => "double",
        8 => "<continued>",
        9 => "<unused>",
        _ => "<unknown resource return type>",
    }
}

/// 4 要素の型の並び `types` (下から 4 ビットずつ) の字。
///
/// # 契約
/// - 後: `(` と `)` の間に `,` で区切った 4 つの [`component`] @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも
#[flux_rs::spec(fn(u32) -> String)]
pub(super) fn components(types: u32) -> String {
    let [x, y, z, w] = [types & 0xF, types >> 4 & 0xF, types >> 8 & 0xF, types >> 12 & 0xF].map(component);
    format!("({x},{y},{z},{w})")
}

/// 最小の精度 `number` の名前。
///
/// # 契約
/// - 後: 精度の名前。0 と無い番号は `def32` @test(sake::guests d3dasm::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn precision(number: u32) -> &'static str {
    match number {
        1 => "min16f",
        2 => "min2_8f",
        4 => "min16i",
        5 => "min16u",
        _ => "def32",
    }
}

/// 決まった意味 `number` の名前。
///
/// # 契約
/// - 後: 意味の名前。無い番号は空 @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) fn meaning(number: u32) -> &'static str {
    const MEANINGS: [&str; 23] = [
        "undefined",
        "position",
        "clip_distance",
        "cull_distance",
        "rendertarget_array_index",
        "viewport_array_index",
        "vertex_id",
        "primitive_id",
        "instance_id",
        "is_front_face",
        "sampleIndex",
        "finalQuadUeq0EdgeTessFactor",
        "finalQuadVeq0EdgeTessFactor",
        "finalQuadUeq1EdgeTessFactor",
        "finalQuadVeq1EdgeTessFactor",
        "finalQuadUInsideTessFactor",
        "finalQuadVInsideTessFactor",
        "finalTriUeq0EdgeTessFactor",
        "finalTriVeq0EdgeTessFactor",
        "finalTriWeq0EdgeTessFactor",
        "finalTriInsideTessFactor",
        "finalLineDetailTessFactor",
        "finalLineDensityTessFactor",
    ];
    usize::try_from(number).ok().and_then(|number| MEANINGS.get(number)).copied().unwrap_or_default()
}

/// 補間 `number` の名前。
///
/// # 契約
/// - 後: 補間の名前。無い番号は `???` @test(sake::guests d3dasmdcl::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn interpolation(number: u32) -> &'static str {
    match number {
        0 => "undefined",
        1 => "constant",
        2 => "linear",
        3 => "linear centroid",
        4 => "linear noperspective",
        5 => "linear noperspective centroid",
        6 => "linear sample",
        7 => "linear noperspective sample",
        _ => "???",
    }
}

/// 旗の並び `bits` の、立っているビットの名前。`names` はビットの番号と名前の表。
///
/// # 契約
/// - 後: 表の順の名前。表に無いビットは飛ばす @test(sake::guests d3dasmdcl::the_default_host_matches_windows) @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32, &[(u32, &str)]) -> Vec<&str>)]
pub(super) fn raised(bits: u32, names: &[(u32, &'static str)]) -> Vec<&'static str> {
    let mut found = Vec::new();
    for &(bit, name) in names {
        if bits.checked_shr(bit).is_some_and(|rest| rest & 1 != 0) {
            found.push(name);
        }
    }
    found
}
