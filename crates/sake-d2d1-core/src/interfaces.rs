//! Direct2D のインターフェイスの番号 (IID) と、オブジェクトの種類ごとの照会 (QueryInterface) の答え。
//!
//! 全て Windows 実機 (guest/d2dfact.golden と、guest/d2dtarget.golden・d2dbrush.golden・d2dbitmap.golden・d2ddevice.golden の <オブジェクト>.<インターフェイス> の行) で測った。答えるインターフェイスのポインタは、
//! 工場の ID2D1Multithread と、描画先の ID2D1DeviceContext・ID2D1GdiInteropRenderTarget の他は、オブジェクトに一つだけ。

use sake_save::Save;

use crate::Unmeasured;

#[cfg(test)]
mod tests;

/// 番号の四つの部分を、メモリの 16 バイトを下の桁から並べた数にする。数で比べれば、バイトを一つずつ比べない。
const fn known(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> u128 {
    let ([a, b, c, d], [e, f], [g, h], [i, j, k, l, m, n, o, p]) = (data1.to_le_bytes(), data2.to_le_bytes(), data3.to_le_bytes(), data4);
    u128::from_le_bytes([a, b, c, d, e, f, g, h, i, j, k, l, m, n, o, p])
}

/// IID_IUNKNOWN の数。
pub const UNKNOWN: u128 = known(0, 0, 0, [0xC0, 0, 0, 0, 0, 0, 0, 0x46]);

/// Direct2D 1.0 の IID の、初めの語の他の 12 バイト。
const fn first(data1: u32) -> u128 {
    known(data1, 0x12E2, 0x11DC, [0x9F, 0xED, 0x00, 0x11, 0x43, 0xA0, 0x55, 0xF9])
}

/// IID_ID2D1Factory。
const FACTORY: u128 = known(0x0615_2247, 0x6F50, 0x465A, [0x92, 0x45, 0x11, 0x8B, 0xFD, 0x3B, 0x60, 0x07]);
/// IID_ID2D1Factory1。
const FACTORY1: u128 = known(0xBB12_D362, 0xDAEE, 0x4B9A, [0xAA, 0x1D, 0x14, 0xBA, 0x40, 0x1C, 0xFA, 0x1F]);
/// IID_ID2D1Factory2。
const FACTORY2: u128 = known(0x94F8_1A73, 0x9212, 0x4376, [0x9C, 0x58, 0xB1, 0x6A, 0x3A, 0x0D, 0x39, 0x92]);
/// IID_ID2D1PathGeometry1。
const PATH1: u128 = known(0x62BA_A2D2, 0xAB54, 0x41B7, [0xB8, 0x72, 0x78, 0x7E, 0x01, 0x06, 0xA4, 0x21]);
/// IID_ID2D1StrokeStyle1。
const STROKE1: u128 = known(0x10A7_2A66, 0xE91C, 0x43F4, [0x99, 0x3F, 0xDD, 0xF4, 0xB8, 0x2B, 0x0B, 0x4A]);
/// IID_ID2D1DrawingStateBlock1。
const BLOCK1: u128 = known(0x689F_1F85, 0xC72E, 0x4E33, [0x8F, 0x19, 0x85, 0x75, 0x4E, 0xFD, 0x5A, 0xCE]);
/// IID_ID2D1Multithread。
pub const MULTITHREAD: u128 = known(0x31E6_E7BC, 0xE0FF, 0x4D46, [0x8C, 0x64, 0xA0, 0xA8, 0xC4, 0x1C, 0x15, 0xD3]);
/// IID_ID2D1Image。
const IMAGE: u128 = known(0x6501_9F75, 0x8DA2, 0x497C, [0xB3, 0x2C, 0xDF, 0xA3, 0x4E, 0x48, 0xED, 0xE6]);
/// IID_ID2D1DrawingStateBlock。
const BLOCK: u128 = known(0x2850_6E39, 0xEBF6, 0x46A1, [0xBB, 0x47, 0xFD, 0x85, 0x56, 0x5A, 0xB9, 0x57]);
/// IID_ID2D1Resource。
const RESOURCE: u128 = first(0x2CD9_0691);
/// IID_ID2D1RenderTarget。
const TARGET: u128 = first(0x2CD9_0694);
/// IID_ID2D1StrokeStyle。
const STROKE: u128 = first(0x2CD9_069D);
/// IID_ID2D1SimplifiedGeometrySink。
const SIMPLIFIED_SINK: u128 = first(0x2CD9_069E);
/// IID_ID2D1GeometrySink。
const SINK: u128 = first(0x2CD9_069F);
/// IID_ID2D1Geometry。
const GEOMETRY: u128 = first(0x2CD9_06A1);
/// IID_ID2D1RectangleGeometry。
const RECTANGLE: u128 = first(0x2CD9_06A2);
/// IID_ID2D1RoundedRectangleGeometry。
const ROUNDED: u128 = first(0x2CD9_06A3);
/// IID_ID2D1EllipseGeometry。
const ELLIPSE: u128 = first(0x2CD9_06A4);
/// IID_ID2D1PathGeometry。
const PATH: u128 = first(0x2CD9_06A5);
/// IID_ID2D1GeometryGroup。
const GROUP: u128 = first(0x2CD9_06A6);
/// IID_ID2D1TransformedGeometry。
const TRANSFORMED: u128 = first(0x2CD9_06BB);
/// IID_ID2D1TessellationSink。
const TESSELLATION_SINK: u128 = first(0x2CD9_06C1);
/// IID_ID2D1Mesh。
const MESH: u128 = first(0x2CD9_06C2);
/// IID_ID2D1BitmapRenderTarget。
const BITMAP_TARGET: u128 = first(0x2CD9_0695);
/// IID_ID2D1HwndRenderTarget。
const WINDOW_TARGET: u128 = first(0x2CD9_0698);
/// IID_ID2D1Layer。
const LAYER: u128 = first(0x2CD9_069B);
/// IID_ID2D1GradientStopCollection。
const STOPS: u128 = first(0x2CD9_06A7);
/// IID_ID2D1Brush。
const BRUSH: u128 = first(0x2CD9_06A8);
/// IID_ID2D1SolidColorBrush。
const SOLID: u128 = first(0x2CD9_06A9);
/// IID_ID2D1BitmapBrush。
const BITMAP_BRUSH: u128 = first(0x2CD9_06AA);
/// IID_ID2D1LinearGradientBrush。
const LINEAR: u128 = first(0x2CD9_06AB);
/// IID_ID2D1RadialGradientBrush。
const RADIAL: u128 = first(0x2CD9_06AC);
/// IID_ID2D1Bitmap。
const BITMAP: u128 = known(0xA229_6057, 0xEA42, 0x4099, [0x98, 0x3B, 0x53, 0x9F, 0xB6, 0x50, 0x54, 0x26]);
/// IID_ID2D1Bitmap1。
const BITMAP1: u128 = known(0xA898_A84C, 0x3873, 0x4588, [0xB0, 0x8B, 0xEB, 0xBF, 0x97, 0x8D, 0xF0, 0x41]);
/// IID_ID2D1DCRenderTarget。
const DC_TARGET: u128 = known(0x1C51_BC64, 0xDE61, 0x46FD, [0x98, 0x99, 0x63, 0xA5, 0xD8, 0xF0, 0x39, 0x50]);
/// IID_ID2D1DeviceContext。
pub const CONTEXT: u128 = known(0xE8F7_FE7A, 0x191C, 0x466D, [0xAD, 0x95, 0x97, 0x56, 0x78, 0xBD, 0xA9, 0x98]);
/// IID_ID2D1GdiInteropRenderTarget。
pub const INTEROP: u128 = known(0xE0DB_51C3, 0x6F77, 0x4BAE, [0xB3, 0xD5, 0xE4, 0x75, 0x09, 0xB3, 0x58, 0x38]);
/// IID_ID2D1Device。
const DEVICE: u128 = known(0x47DD_575D, 0xAC05, 0x4CDD, [0x80, 0x49, 0x9B, 0x02, 0xCD, 0x16, 0xF4, 0x4C]);
/// IID_ID2D1Device1。
const DEVICE1: u128 = known(0xD217_68E1, 0x23A4, 0x4823, [0xA1, 0x4B, 0x7C, 0x3E, 0xBA, 0x85, 0xD6, 0x58]);
/// IID_ID2D1DeviceContext1。
const CONTEXT1: u128 = known(0xD37F_57E4, 0x6908, 0x459F, [0xA1, 0x99, 0xE7, 0x2F, 0x24, 0xF7, 0x99, 0x87]);
/// IID_IDXGIDevice。
const DXGI_DEVICE: u128 = known(0x54EC_77FA, 0x1377, 0x44E6, [0x8C, 0x32, 0x88, 0xFD, 0x5F, 0x44, 0xC8, 0x4C]);
/// IID_IDXGISurface。
const DXGI_SURFACE: u128 = known(0xCAFC_B56C, 0x6AC3, 0x4889, [0xBF, 0x47, 0x9E, 0x23, 0xBB, 0xD2, 0x60, 0xEC]);
/// どのインターフェイスの番号でもない、測った IID。
const NOTHING: u128 = known(0x1234_5678, 0x5678, 0x1234, [0x78, 0x56, 0x34, 0x12, 0x78, 0x56, 0x34, 0x12]);

/// 測った全ての IID。
pub const MEASURED: [u128; 25] = [
    UNKNOWN, FACTORY, FACTORY1, FACTORY2, PATH1, STROKE1, BLOCK1, MULTITHREAD, RESOURCE, IMAGE, STROKE, SIMPLIFIED_SINK, SINK, TESSELLATION_SINK, GEOMETRY, RECTANGLE, ROUNDED,
    ELLIPSE, PATH, GROUP, TRANSFORMED, MESH, TARGET, BLOCK, NOTHING,
];

/// 描画先と、描画先の作った物だけで測った IID。
pub const DEVICE_MEASURED: [u128; 14] = [
    BITMAP_TARGET, WINDOW_TARGET, LAYER, STOPS, BRUSH, SOLID, BITMAP_BRUSH, LINEAR, RADIAL, BITMAP, BITMAP1, DC_TARGET, CONTEXT, INTEROP,
];

/// 装置と描画先で測った IID。
pub const OWNER_MEASURED: [u128; 5] = [DEVICE, DEVICE1, CONTEXT1, DXGI_DEVICE, DXGI_SURFACE];

/// 照会に答えるオブジェクトの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub enum Class {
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
    /// 装置。
    Device,
    /// ウィンドウの描画先。
    WindowTarget,
    /// 合わせた描画先。
    BitmapTarget,
    /// 装置の文脈。
    Context,
    /// ビットマップ。
    Bitmap,
    /// 単色のブラシ。
    Solid,
    /// 線形グラデーションのブラシ。
    Linear,
    /// 色の並び。
    Stops,
    /// レイアウトを描くときに渡す描き手 (IDWriteTextRenderer)。照会は描き手が自分で答える。
    Renderer,
}

impl Class {
    /// 描画先か、描画先の作った物か。
    ///
    /// # 契約
    /// - 後: 工場の直に作る物の他は `true` @kani(d2d_interfaces)
    const fn belongs_to_device(self) -> bool {
        match self {
            Class::Device | Class::WindowTarget | Class::BitmapTarget | Class::Context | Class::Bitmap | Class::Solid | Class::Linear | Class::Stops => true,
            Class::Factory | Class::Rectangle | Class::Rounded | Class::Ellipse | Class::Group | Class::Transformed | Class::Path | Class::Sink | Class::Stroke | Class::Block | Class::Renderer => false,
        }
    }

    /// 描画先か。
    ///
    /// # 契約
    /// - 後: ウィンドウの描画先と、合わせた描画先と、文脈は `true` @kani(d2d_interfaces)
    #[must_use]
    pub const fn is_target(self) -> bool {
        matches!(self, Class::WindowTarget | Class::BitmapTarget | Class::Context)
    }
}

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Face {
    /// 作ったときのポインタ。
    #[save(1)]
    Main,
    /// 工場の ID2D1Multithread。
    #[save(2)]
    Multithread,
    /// 描画先の ID2D1DeviceContext。
    #[save(3)]
    Context,
    /// 描画先の ID2D1GdiInteropRenderTarget。
    #[save(4)]
    Interop,
}

/// 照会の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// このポインタ。
    Face(Face),
    /// E_NOINTERFACE。
    Refused,
}

/// 種類 `class` のオブジェクトが、IUnknown の他に作ったときのポインタで答える IID。
///
/// # 契約
/// - 後: 種類のインターフェイスとその親の IID @kani(d2d_interfaces)
#[must_use]
pub const fn answered(class: Class) -> &'static [u128] {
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
        Class::Device => &[RESOURCE, DEVICE, DEVICE1],
        Class::WindowTarget => &[RESOURCE, TARGET, WINDOW_TARGET],
        Class::BitmapTarget => &[RESOURCE, TARGET, BITMAP_TARGET],
        Class::Context => &[RESOURCE, TARGET, CONTEXT, CONTEXT1],
        Class::Bitmap => &[RESOURCE, IMAGE, BITMAP, BITMAP1],
        Class::Solid => &[RESOURCE, BRUSH, SOLID],
        Class::Linear => &[RESOURCE, BRUSH, LINEAR],
        Class::Stops => &[RESOURCE, STOPS],
        Class::Renderer => &[],
    }
}

/// 種類 `class` のオブジェクトが IID `iid` に答えるもの。
///
/// # 契約
/// - 拒む: 測っていない IID は `Unmeasured::Interface` (実機のオブジェクトは新しい版のインターフェイスも持つ)
/// - 後: IUnknown と、その種類のインターフェイスとその親は `Main`、工場の ID2D1Multithread は `Multithread`、描画先の ID2D1DeviceContext と ID2D1DeviceContext1 は `Context`、ID2D1GdiInteropRenderTarget は `Interop`、測った他の IID は `Refused` @kani(d2d_interfaces) @test(sake-d2d1-core interfaces::tests) @test(sake::guests d2dfact::the_default_host_matches_windows)
///
/// 篩型で絞らない: IID はどのバイト列でも (比べるだけ)
pub fn wanted(class: Class, iid: [u8; 16]) -> Result<Wanted, Unmeasured> {
    let iid = u128::from_le_bytes(iid);
    if iid == UNKNOWN || answered(class).contains(&iid) {
        return Ok(Wanted::Face(Face::Main));
    }
    if iid == MULTITHREAD && class == Class::Factory {
        return Ok(Wanted::Face(Face::Multithread));
    }
    if class.is_target() && (iid == CONTEXT || iid == CONTEXT1) {
        return Ok(Wanted::Face(Face::Context));
    }
    if class.is_target() && iid == INTEROP {
        return Ok(Wanted::Face(Face::Interop));
    }
    let measured = MEASURED.contains(&iid) || (class.belongs_to_device() && DEVICE_MEASURED.contains(&iid)) || ((class == Class::Device || class.is_target()) && OWNER_MEASURED.contains(&iid));
    if measured { Ok(Wanted::Refused) } else { Err(Unmeasured::Interface) }
}
