//! Direct2D のインターフェイスの番号 (IID) と、オブジェクトの種類ごとの照会 (QueryInterface) の答え。
//!
//! 全て Windows 実機 (guest/d2dfact.golden の <オブジェクト>.<インターフェイス> の行) で測った。答えるインターフェイスのポインタは、
//! 工場の ID2D1Multithread の他は、オブジェクトに一つだけ。

use crate::win::cases::D2d1Case;
use crate::win::ole32::com::{IID_IUNKNOWN, guid};

/// Direct2D 1.0 の IID の、初めの語の他の 12 バイト。
///
/// # 契約
/// - 後: `data1` で始まる IID
///
/// 篩型で絞らない: 語はどの値でも (並べるだけ)
#[flux_rs::spec(fn(u32) -> [u8; 16])]
const fn first(data1: u32) -> [u8; 16] {
    guid(data1, 0x12E2, 0x11DC, [0x9F, 0xED, 0x00, 0x11, 0x43, 0xA0, 0x55, 0xF9])
}

/// IID_ID2D1Factory。
const FACTORY: [u8; 16] = guid(0x0615_2247, 0x6F50, 0x465A, [0x92, 0x45, 0x11, 0x8B, 0xFD, 0x3B, 0x60, 0x07]);
/// IID_ID2D1Factory1。
const FACTORY1: [u8; 16] = guid(0xBB12_D362, 0xDAEE, 0x4B9A, [0xAA, 0x1D, 0x14, 0xBA, 0x40, 0x1C, 0xFA, 0x1F]);
/// IID_ID2D1Factory2。
const FACTORY2: [u8; 16] = guid(0x94F8_1A73, 0x9212, 0x4376, [0x9C, 0x58, 0xB1, 0x6A, 0x3A, 0x0D, 0x39, 0x92]);
/// IID_ID2D1PathGeometry1。
const PATH1: [u8; 16] = guid(0x62BA_A2D2, 0xAB54, 0x41B7, [0xB8, 0x72, 0x78, 0x7E, 0x01, 0x06, 0xA4, 0x21]);
/// IID_ID2D1StrokeStyle1。
const STROKE1: [u8; 16] = guid(0x10A7_2A66, 0xE91C, 0x43F4, [0x99, 0x3F, 0xDD, 0xF4, 0xB8, 0x2B, 0x0B, 0x4A]);
/// IID_ID2D1DrawingStateBlock1。
const BLOCK1: [u8; 16] = guid(0x689F_1F85, 0xC72E, 0x4E33, [0x8F, 0x19, 0x85, 0x75, 0x4E, 0xFD, 0x5A, 0xCE]);
/// IID_ID2D1Multithread。
pub(super) const MULTITHREAD: [u8; 16] = guid(0x31E6_E7BC, 0xE0FF, 0x4D46, [0x8C, 0x64, 0xA0, 0xA8, 0xC4, 0x1C, 0x15, 0xD3]);
/// IID_ID2D1Image。
const IMAGE: [u8; 16] = guid(0x6501_9F75, 0x8DA2, 0x497C, [0xB3, 0x2C, 0xDF, 0xA3, 0x4E, 0x48, 0xED, 0xE6]);
/// IID_ID2D1DrawingStateBlock。
const BLOCK: [u8; 16] = guid(0x2850_6E39, 0xEBF6, 0x46A1, [0xBB, 0x47, 0xFD, 0x85, 0x56, 0x5A, 0xB9, 0x57]);
/// IID_ID2D1Resource。
const RESOURCE: [u8; 16] = first(0x2CD9_0691);
/// IID_ID2D1RenderTarget。
const TARGET: [u8; 16] = first(0x2CD9_0694);
/// IID_ID2D1StrokeStyle。
const STROKE: [u8; 16] = first(0x2CD9_069D);
/// IID_ID2D1SimplifiedGeometrySink。
const SIMPLIFIED_SINK: [u8; 16] = first(0x2CD9_069E);
/// IID_ID2D1GeometrySink。
const SINK: [u8; 16] = first(0x2CD9_069F);
/// IID_ID2D1Geometry。
const GEOMETRY: [u8; 16] = first(0x2CD9_06A1);
/// IID_ID2D1RectangleGeometry。
const RECTANGLE: [u8; 16] = first(0x2CD9_06A2);
/// IID_ID2D1RoundedRectangleGeometry。
const ROUNDED: [u8; 16] = first(0x2CD9_06A3);
/// IID_ID2D1EllipseGeometry。
const ELLIPSE: [u8; 16] = first(0x2CD9_06A4);
/// IID_ID2D1PathGeometry。
const PATH: [u8; 16] = first(0x2CD9_06A5);
/// IID_ID2D1GeometryGroup。
const GROUP: [u8; 16] = first(0x2CD9_06A6);
/// IID_ID2D1TransformedGeometry。
const TRANSFORMED: [u8; 16] = first(0x2CD9_06BB);
/// IID_ID2D1TessellationSink。
const TESSELLATION_SINK: [u8; 16] = first(0x2CD9_06C1);
/// IID_ID2D1Mesh。
const MESH: [u8; 16] = first(0x2CD9_06C2);
/// どのインターフェイスの番号でもない、測った IID。
const NOTHING: [u8; 16] = guid(0x1234_5678, 0x5678, 0x1234, [0x78, 0x56, 0x34, 0x12, 0x78, 0x56, 0x34, 0x12]);

/// 測った全ての IID。
pub(super) const MEASURED: [[u8; 16]; 25] = [
    IID_IUNKNOWN, FACTORY, FACTORY1, FACTORY2, PATH1, STROKE1, BLOCK1, MULTITHREAD, RESOURCE, IMAGE, STROKE, SIMPLIFIED_SINK, SINK, TESSELLATION_SINK, GEOMETRY, RECTANGLE, ROUNDED,
    ELLIPSE, PATH, GROUP, TRANSFORMED, MESH, TARGET, BLOCK, NOTHING,
];

/// 照会に答えるオブジェクトの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Class {
    /// 工場。
    Factory,
    /// 長方形。
    Rectangle,
    /// 角の丸い長方形。
    Rounded,
    /// 楕円。
    Ellipse,
    /// 図形の集まり。
    Group,
    /// 変換した図形。
    Transformed,
    /// 道。
    Path,
    /// 道の口。
    Sink,
    /// 線の書式。
    Stroke,
    /// 描画の状態。
    Block,
}

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Face {
    /// 作ったときのポインタ。
    Main,
    /// 工場の ID2D1Multithread。
    Multithread,
}

/// 照会の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wanted {
    /// このポインタ。
    Face(Face),
    /// E_NOINTERFACE。
    Refused,
}

/// 種類 `class` のオブジェクトが、IUnknown の他に作ったときのポインタで答える IID。
///
/// # 契約
/// - 後: 種類のインターフェイスとその親の IID @kani(d2d_interfaces)
#[flux_rs::spec(fn(Class) -> &[[u8; 16]])]
pub(super) const fn answered(class: Class) -> &'static [[u8; 16]] {
    match class {
        Class::Factory => &[FACTORY, FACTORY1, FACTORY2],
        Class::Rectangle => &[RESOURCE, GEOMETRY, RECTANGLE],
        Class::Rounded => &[RESOURCE, GEOMETRY, ROUNDED],
        Class::Ellipse => &[RESOURCE, GEOMETRY, ELLIPSE],
        Class::Group => &[RESOURCE, GEOMETRY, GROUP],
        Class::Transformed => &[RESOURCE, GEOMETRY, TRANSFORMED],
        Class::Path => &[RESOURCE, GEOMETRY, PATH, PATH1],
        Class::Sink => &[SIMPLIFIED_SINK, SINK],
        Class::Stroke => &[RESOURCE, STROKE, STROKE1],
        Class::Block => &[RESOURCE, BLOCK, BLOCK1],
    }
}

/// 種類 `class` のオブジェクトが IID `iid` に答えるもの。
///
/// # 契約
/// - 拒む: 測っていない IID は `UnmeasuredInterface` (実機のオブジェクトは新しい版のインターフェイスも持つ)
/// - 後: IUnknown と、その種類のインターフェイスとその親は `Main`、工場の ID2D1Multithread は `Multithread`、測った他の IID は `Refused` @kani(d2d_interfaces) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
#[flux_rs::spec(fn(Class, [u8; 16]) -> Result<Wanted, D2d1Case>)]
pub(super) fn wanted(class: Class, iid: [u8; 16]) -> Result<Wanted, D2d1Case> {
    if iid == IID_IUNKNOWN || answered(class).contains(&iid) {
        return Ok(Wanted::Face(Face::Main));
    }
    if iid == MULTITHREAD && class == Class::Factory {
        return Ok(Wanted::Face(Face::Multithread));
    }
    if MEASURED.contains(&iid) { Ok(Wanted::Refused) } else { Err(D2d1Case::UnmeasuredInterface) }
}
