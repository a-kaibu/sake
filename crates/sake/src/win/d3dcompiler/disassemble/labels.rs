//! 見出しの表の、番号の名前。

use super::super::signature::Parameter;
use super::names;

/// 構造体の種類の番号 (D3D_SVC_STRUCT)。
pub(super) const STRUCT: u32 = 5;
/// インターフェイスの種類の番号 (D3D_SVC_INTERFACE_POINTER)。
pub(super) const POINTER: u32 = 7;
/// インターフェイスのバッファの種類の番号 (D3D_CT_INTERFACE_POINTERS)。
pub(super) const INTERFACES: u32 = 2;
/// レジスタに載らない要素の、レジスタの番号。
const NOWHERE: u32 = u32::MAX;

/// 署名の向き。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Side {
    /// 入力。
    Input,
    /// 出力。
    Output,
    /// 読むパッチの定数。
    PatchRead,
    /// 書くパッチの定数。
    PatchWritten,
}

/// 要る機能 `bits` (D3D_SHADER_REQUIRES) の説明。
///
/// # 契約
/// - 後: 立っているビットの順の説明。説明の無いビットは飛ばす @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの値でも
#[flux_rs::spec(fn(u32) -> Vec<&str>)]
pub(super) fn features(bits: u32) -> Vec<&'static str> {
    const FEATURES: [(u32, &str); 14] = [
        (0, "Double-precision floating point"),
        (1, "Early depth-stencil"),
        (2, "UAVs at every shader stage"),
        (3, "64 UAV slots"),
        (4, "Minimum-precision data types"),
        (5, "Double-precision extensions for 11.1"),
        (6, "Shader extensions for 11.1"),
        (7, "Comparison filtering for feature level 9"),
        (8, "Tiled resources"),
        (9, "PS Output Stencil Ref"),
        (10, "PS Inner Coverage"),
        (11, "Typed UAV Load Additional Formats"),
        (12, "Raster Ordered UAVs"),
        (13, "SV_RenderTargetArrayIndex or SV_ViewportArrayIndex from any shader feeding rasterizer"),
    ];
    names::raised(bits, &FEATURES)
}

/// 定数バッファの種類 `kind` の、名前の前の字。
///
/// # 契約
/// - 後: 種類の字と空白。無い番号は `<unknown buffer type> ` @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn buffer(kind: u32) -> &'static str {
    match kind {
        0 => "cbuffer ",
        1 => "tbuffer ",
        INTERFACES => "interfaces ",
        3 => "Resource bind info for ",
        _ => "<unknown buffer type> ",
    }
}

/// 要素の型 `kind` (D3D_SHADER_VARIABLE_TYPE) の名前。
///
/// # 契約
/// - 後: 型の名前。無い番号は `UNKNOWN` @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn base(kind: u32) -> &'static str {
    match kind {
        0 => "void",
        1 => "bool",
        2 => "int",
        3 => "float",
        4 => "string",
        5 => "Texture",
        6 => "Texture1D",
        7 => "Texture2D",
        8 => "Texture3D",
        9 => "TextureCube",
        10 => "SamplerState",
        11 => "sampler1D",
        12 => "sampler2D",
        13 => "sampler3D",
        14 => "samplerCUBE",
        15 => "PixelShader",
        16 => "VertexShader",
        17 => "pixelfragment",
        18 => "vertexfragment",
        19 => "uint",
        20 => "byte",
        21 => "GeometryShader",
        22 => "RasterizerState",
        23 => "DepthStencilState",
        24 => "BlendState",
        25 => "Buffer",
        28 => "Texture1DArray",
        29 => "Texture2DArray",
        30 => "RenderTargetView",
        31 => "DepthStencilView",
        32 => "Texture2DMS",
        33 => "Texture2DMSArray",
        34 => "TextureCubeArray",
        35 => "HullShader",
        36 => "DomainShader",
        37 => "interface",
        38 => "ComputeShader",
        39 => "double",
        52 => "min8float",
        53 => "min10float",
        54 => "min16float",
        55 => "min12int",
        56 => "min16int",
        57 => "min16uint",
        _ => "UNKNOWN",
    }
}

/// 決まった意味 `system` (D3D_NAME) の、表の字。
///
/// # 契約
/// - 後: 表の字。無い番号は `NONE` @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
const fn system(system: u32) -> &'static str {
    match system {
        1 => "POS",
        2 => "CLIPDST",
        3 => "CULLDST",
        4 => "RTINDEX",
        5 => "VPINDEX",
        6 => "VERTID",
        7 => "PRIMID",
        8 => "INSTID",
        9 => "FFACE",
        10 => "SAMPLE",
        11 => "QUADEDGE",
        12 => "QUADINT",
        13 => "TRIEDGE",
        14 => "TRIINT",
        15 => "LINEDET",
        16 => "LINEDEN",
        64 => "TARGET",
        65 => "DEPTH",
        66 => "COVERAGE",
        67 => "DEPTHGE",
        68 => "DEPTHLE",
        69 => "STENCILREF",
        70 => "INNERCOV",
        _ => "NONE",
    }
}

/// レジスタに載らない要素の、レジスタの欄の字。
///
/// # 契約
/// - 後: 名前の決めるレジスタの名前。無ければ、決まった意味が PRIMID なら `primID`、他は `special` @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前も番号もどの値でも
#[flux_rs::spec(fn(&[u8], u32) -> &str)]
fn place(name: &[u8], system: u32) -> &'static str {
    const PLACES: [(&[u8], &str); 5] = [
        (b"SV_Depth", "oDepth"),
        (b"SV_Coverage", "oMask"),
        (b"SV_DepthGreaterEqual", "oDepthGE"),
        (b"SV_DepthLessEqual", "oDepthLE"),
        (b"SV_StencilRef", "   oStencilRef"),
    ];
    let other = if system == 7 { "primID" } else { "special" };
    PLACES.iter().find(|(known, _)| name.eq_ignore_ascii_case(known)).map_or(other, |&(_, place)| place)
}

/// 要素の字の並び `mask`。
///
/// # 契約
/// - 後: 下の 4 ビットの、立っていれば `x`・`y`・`z`・`w`、他は空白の 4 字 @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 並びはどの値でも (下の 4 ビットだけを見る)
#[flux_rs::spec(fn(u8) -> String)]
fn components(mask: u8) -> String {
    [(1, 'x'), (2, 'y'), (4, 'z'), (8, 'w')].map(|(bit, name)| if mask & bit == 0 { ' ' } else { name }).into_iter().collect()
}

/// 署名の要素 `parameter` の、名前の後ろの字。
///
/// # 契約
/// - 後: 番号・要素・レジスタ・決まった意味・型・使う要素。書く側の使う要素は、いつも書かない要素の残り。レジスタに載らない要素は使うかだけ @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 要素はどの値でも
#[flux_rs::spec(fn(Side, &Parameter) -> String)]
pub(super) fn parameter(side: Side, parameter: &Parameter) -> String {
    let [mask, always] = parameter.masks.to_le_bytes();
    let read = matches!(side, Side::Input | Side::PatchRead);
    let format = match (parameter.component, parameter.precision) {
        (1, 5) => "min16u",
        (2, 4) => "min16i",
        (3, 1) => "min16f",
        (3, 2) => "min2_8f",
        (1, _) => "uint",
        (2, _) => "int",
        (3, _) => "float",
        _ => "unknown",
    };
    let (mask, register, used) = if parameter.register == NOWHERE {
        (" N/A".to_owned(), place(&parameter.name.text, parameter.system).to_owned(), if !read || mask & always != 0 { " YES" } else { "  NO" }.to_owned())
    } else {
        (components(mask), parameter.register.to_string(), components(if read { always } else { !always }))
    };
    format!(" {:>5}   {mask} {register:>8} {:>8} {format:>7}   {used}", parameter.index, system(parameter.system))
}

/// テッセレーションの領域 `kind` の名前。
///
/// # 契約
/// - 後: 領域の名前。無い番号は `<internal error>` @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn domain(kind: u32) -> &'static str {
    match kind {
        0 => "Undefined",
        1 => "Isoline",
        2 => "Triangle",
        3 => "Quadrilateral",
        _ => "<internal error>",
    }
}

/// テッセレーションの出力の図形 `kind` の名前。
///
/// # 契約
/// - 後: 図形の名前。無い番号は `<internal error>` @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn output(kind: u32) -> &'static str {
    match kind {
        0 => "Undefined",
        1 => "Point",
        2 => "Line",
        3 => "Clockwise Triangles",
        4 => "Counter-Clockwise Triangles",
        _ => "<internal error>",
    }
}

/// テッセレーションの分け方 `kind` の名前。
///
/// # 契約
/// - 後: 分け方の名前。無い番号は `<internal error>` @test(sake::guests d3dasmhead::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも
#[flux_rs::spec(fn(u32) -> &str)]
pub(super) const fn partitioning(kind: u32) -> &'static str {
    match kind {
        0 => "Undefined",
        1 => "Integer",
        2 => "Integer Power of 2",
        3 => "Odd Fractional",
        4 => "Even Fractional",
        _ => "<internal error>",
    }
}
