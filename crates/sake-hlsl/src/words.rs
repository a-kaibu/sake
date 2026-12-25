//! 語の分類: 予約された語・型の名前・はじめから決まっている名前。

use sake_shader::preprocess::Kind as Lexeme;
use crate::kinds::{Class, Kind, Number, Object, Scalar, Shape, Type};

/// 名前に使えない語。型の名前になる語は [`object`] と [`builtin`] にある。
const RESERVED: [&str; 96] = [
    "NULL", "asm", "asm_fragment", "auto", "break", "case", "catch", "cbuffer", "centroid", "class", "column_major", "compile",
    "compile_fragment", "CompileShader", "const", "const_cast", "continue", "decl", "default", "delete", "discard", "do",
    "dynamic_cast", "else", "enum", "explicit", "export", "extern", "false", "for", "friend", "fxgroup", "goto", "groupshared", "if",
    "in", "inline", "inout", "interface", "line", "lineadj", "linear", "matrix", "mutable", "namespace", "new", "NULL", "nointerpolation",
    "noperspective", "operator", "out", "packoffset", "pass", "point", "private", "protected", "public", "register",
    "reinterpret_cast", "return", "row_major", "sampler_state", "shared", "signed", "sizeof", "snorm", "stateblock_state", "static",
    "static_cast", "string", "String", "struct", "switch", "tbuffer", "technique10", "technique11", "template", "throw", "triangle",
    "triangleadj", "true", "try", "typedef", "typename", "uniform", "union", "unorm", "unsigned", "using", "vector", "virtual", "void",
    "volatile", "while", "technique", "texture",
];

/// 大文字と小文字を区別しない予約された語。
const FREE: [&str; 4] = ["asm", "decl", "technique", "pass"];

/// 物の種類の名前。
const OBJECTS: [(&str, Class); 57] = [
    ("Buffer", Class::Buffer),
    ("ByteAddressBuffer", Class::Bytes),
    ("StructuredBuffer", Class::Structured),
    ("AppendStructuredBuffer", Class::Append),
    ("ConsumeStructuredBuffer", Class::Consume),
    ("RWBuffer", Class::RwBuffer),
    ("RWByteAddressBuffer", Class::RwBytes),
    ("RWStructuredBuffer", Class::RwStructured),
    ("Texture1D", Class::Texture1),
    ("Texture1DArray", Class::Texture1Array),
    ("Texture2D", Class::Texture2),
    ("Texture2DArray", Class::Texture2Array),
    ("Texture2DMS", Class::Texture2Ms),
    ("Texture2DMSArray", Class::Texture2MsArray),
    ("Texture3D", Class::Texture3),
    ("TextureCube", Class::Cube),
    ("TextureCubeArray", Class::CubeArray),
    ("texture1D", Class::Texture1),
    ("texture2D", Class::Texture2),
    ("texture3D", Class::Texture3),
    ("textureCUBE", Class::Cube),
    ("RWTexture1D", Class::RwTexture1),
    ("RWTexture1DArray", Class::RwTexture1Array),
    ("RWTexture2D", Class::RwTexture2),
    ("RWTexture2DArray", Class::RwTexture2Array),
    ("RWTexture3D", Class::RwTexture3),
    ("RasterizerOrderedBuffer", Class::RovBuffer),
    ("RasterizerOrderedByteAddressBuffer", Class::RovBytes),
    ("RasterizerOrderedStructuredBuffer", Class::RovStructured),
    ("RasterizerOrderedTexture1D", Class::RovTexture1),
    ("RasterizerOrderedTexture1DArray", Class::RovTexture1Array),
    ("RasterizerOrderedTexture2D", Class::RovTexture2),
    ("RasterizerOrderedTexture2DArray", Class::RovTexture2Array),
    ("RasterizerOrderedTexture3D", Class::RovTexture3),
    ("texture", Class::Texture),
    ("sampler", Class::Sampler),
    ("SamplerState", Class::Sampler),
    ("SamplerComparisonState", Class::Comparison),
    ("sampler1D", Class::Sampler1),
    ("sampler2D", Class::Sampler2),
    ("sampler3D", Class::Sampler3),
    ("samplerCUBE", Class::SamplerCube),
    ("InputPatch", Class::InputPatch),
    ("OutputPatch", Class::OutputPatch),
    ("PointStream", Class::Points),
    ("LineStream", Class::Lines),
    ("TriangleStream", Class::Triangles),
    ("BlendState", Class::Blend),
    ("DepthStencilState", Class::Depth),
    ("RasterizerState", Class::Raster),
    ("VertexShader", Class::Vertex),
    ("PixelShader", Class::Pixel),
    ("GeometryShader", Class::Geometry),
    ("HullShader", Class::Hull),
    ("DomainShader", Class::Domain),
    ("ComputeShader", Class::Compute),
    ("RenderTargetView", Class::Target),
];

/// 物の種類の名前。同じ種類の別の名前。
const OTHERS: [(&str, Class); 7] = [
    ("pixelfragment", Class::Pixel),
    ("vertexfragment", Class::Vertex),
    ("geometryfragment", Class::Geometry),
    ("DepthStencilView", Class::DepthView),
    ("stateblock", Class::StateBlock),
    ("pixelshader", Class::Pixel),
    ("vertexshader", Class::Vertex),
];

/// 数の元の型の名前。
const SCALARS: [(&str, Scalar); 12] = [
    ("min16float", Scalar::Min16Float),
    ("min10float", Scalar::Min10Float),
    ("min16int", Scalar::Min16Int),
    ("min12int", Scalar::Min12Int),
    ("min16uint", Scalar::Min16Uint),
    ("bool", Scalar::Bool),
    ("int", Scalar::Int),
    ("uint", Scalar::Uint),
    ("half", Scalar::Half),
    ("float", Scalar::Float),
    ("double", Scalar::Double),
    ("dword", Scalar::Uint),
];

/// 語 `word` が指す物の種類。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 語 `word` が指す物の種類 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> Option<Class>)]
pub(super) fn object(word: &[u8]) -> Option<Class> {
    OBJECTS.iter().chain(&OTHERS).find(|(name, _)| name.as_bytes() == word).map(|&(_, class)| class)
}

/// 名前に使えない語か。
///
/// # 契約
/// - 後: 名前に使えない語なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(super) fn reserved(word: &[u8]) -> bool {
    object(word).is_some()
        || RESERVED.iter().any(|own| own.as_bytes() == word)
        || FREE.iter().any(|own| own.as_bytes().eq_ignore_ascii_case(word))
}

/// 1から4までの数字。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 1から4までの数字 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(u8) -> Option<u8>)]
const fn digit(byte: u8) -> Option<u8> {
    match byte {
        b'1'..=b'4' => Some(byte.wrapping_sub(b'0')),
        _ => None,
    }
}

/// 数の型の名前なら、その型。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 数の型の名前なら、その型 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> Option<Type>)]
pub(super) fn number(word: &[u8]) -> Option<Type> {
    let (scalar, rest) = SCALARS.iter().find_map(|&(name, scalar)| word.strip_prefix(name.as_bytes()).map(|rest| (scalar, rest)))?;
    let shape = match *rest {
        [] => Shape::One,
        [count] if !word.starts_with(b"dword") => Shape::Vector(digit(count)?),
        [rows, b'x', columns] if !word.starts_with(b"dword") => Shape::Matrix(digit(rows)?, digit(columns)?),
        _ => return None,
    };
    Some(Kind::Number(Number::new(scalar, shape)).into())
}

/// 大文字と小文字を区別せずに、はじめから決まっている型の名前。
///
/// # 契約
/// - 拒む: 当てはまるものが無ければ `None`
/// - 後: 大文字と小文字を区別せずに、はじめから決まっている型の名前 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> Option<Type>)]
pub(super) fn builtin(word: &[u8]) -> Option<Type> {
    let four = Type::number(Scalar::Float, Shape::Vector(4));
    let own: [(&str, Type); 8] = [
        ("dword", Type::number(Scalar::Uint, Shape::One)),
        ("float", Type::number(Scalar::Float, Shape::One)),
        ("matrix", Type::number(Scalar::Float, Shape::Matrix(4, 4))),
        ("vector", four),
        ("string", Kind::Text.into()),
        ("texture", Object::plain(Class::Texture)),
        ("pixelshader", Object::plain(Class::Pixel)),
        ("vertexshader", Object::plain(Class::Vertex)),
    ];
    own.into_iter().find(|(name, _)| name.as_bytes().eq_ignore_ascii_case(word)).map(|(_, kind)| kind)
}

/// `technique` の語か。
///
/// # 契約
/// - 後: `technique` の語なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(super) fn technique(word: &[u8]) -> bool {
    word.eq_ignore_ascii_case(b"technique") || word == b"technique10" || word == b"technique11"
}

/// `pass` の語か。
///
/// # 契約
/// - 後: `pass` の語なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(Lexeme, &[u8]) -> bool)]
pub(super) fn pass(kind: Lexeme, word: &[u8]) -> bool {
    kind == Lexeme::Word && word.eq_ignore_ascii_case(b"pass")
}

/// 型の頭になるが、値を作る式の頭にはならない語か。
///
/// # 契約
/// - 後: 型の頭になるが、値を作る式の頭にはならない語なら真 @test(sake::guests d3dcompile::the_default_host_matches_windows)
///
/// 篩型で絞らない: シェーダーの文はどの形でも (誤りは書き残す)
#[flux_rs::spec(fn(&[u8]) -> bool)]
pub(super) const fn heads(word: &[u8]) -> bool {
    matches!(word, b"struct" | b"class" | b"interface" | b"unsigned" | b"snorm" | b"unorm" | b"row_major" | b"column_major" | b"const")
}
