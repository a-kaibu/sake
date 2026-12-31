//! Direct2D のインターフェイスの番号 (IID) と、オブジェクトの種類ごとの照会 (QueryInterface) の答え。
//!
//! 全て Windows 実機 (guest/d2dfact.golden と、guest/d2dtarget.golden・d2dbrush.golden・d2dbitmap.golden・d2ddevice.golden の <オブジェクト>.<インターフェイス> の行) で測った。答えるインターフェイスのポインタは、
//! 工場の ID2D1Multithread と、描画先の ID2D1DeviceContext・ID2D1GdiInteropRenderTarget の他は、オブジェクトに一つだけ。

use sake_save::Save;

use crate::Unmeasured;

#[cfg(test)]
mod tests;

pub(crate) mod iids;

use iids::{FACTORY, FACTORY1, FACTORY2, PATH1, STROKE1, BLOCK1, IMAGE, BLOCK, RESOURCE, TARGET, STROKE, SIMPLIFIED_SINK, SINK, GEOMETRY, RECTANGLE, ROUNDED, ELLIPSE, PATH, GROUP, TRANSFORMED, TESSELLATION_SINK, MESH, BITMAP_TARGET, WINDOW_TARGET, LAYER, COMMAND_LIST, EFFECT, PROPERTIES, STOPS, STOPS1, BRUSH, SOLID, BITMAP_BRUSH, BITMAP_BRUSH1, IMAGE_BRUSH, LINEAR, RADIAL, BITMAP, BITMAP1, DC_TARGET, DEVICE, DEVICE1, CONTEXT1, DXGI_DEVICE, DXGI_SURFACE, FACTORY3, FACTORY4, FACTORY5, FACTORY6, FACTORY7, FACTORY8, DEVICE2, DEVICE3, DEVICE4, DEVICE5, DEVICE6, DEVICE7, CONTEXT2, CONTEXT3, CONTEXT4, CONTEXT5, CONTEXT6, CONTEXT7, NOTHING};
pub use iids::{UNKNOWN, MULTITHREAD, CONTEXT, INTEROP};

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

/// 工場と装置と文脈と描画先で測った、新しい版の IID。
pub const NEWER_MEASURED: [u128; 18] = [
    FACTORY3, FACTORY4, FACTORY5, FACTORY6, FACTORY7, FACTORY8, DEVICE2, DEVICE3, DEVICE4, DEVICE5, DEVICE6, DEVICE7, CONTEXT2, CONTEXT3, CONTEXT4, CONTEXT5, CONTEXT6, CONTEXT7,
];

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
    /// DC の描画先。
    DcTarget,
    /// 装置の文脈。
    Context,
    /// ビットマップ。
    Bitmap,
    /// 単色のブラシ。
    Solid,
    /// 線形グラデーションのブラシ。
    Linear,
    /// 円形グラデーションのブラシ。
    Radial,
    /// ビットマップのブラシ。
    BitmapBrush,
    /// 画像のブラシ。
    ImageBrush,
    /// 色の並び。
    Stops,
    /// WIC のビットマップの描画先。
    WicTarget,
    /// レイヤー。
    Layer,
    /// 描画命令の記録。
    CommandList,
    /// エフェクト。出力の画像は別のポインタ。
    Effect,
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
            Class::Device | Class::WindowTarget | Class::BitmapTarget | Class::DcTarget | Class::Context | Class::Bitmap | Class::Solid | Class::Linear | Class::Radial | Class::BitmapBrush | Class::ImageBrush | Class::Stops | Class::WicTarget | Class::Layer | Class::CommandList | Class::Effect => true,
            Class::Factory | Class::Rectangle | Class::Rounded | Class::Ellipse | Class::Group | Class::Transformed | Class::Path | Class::Sink | Class::Stroke | Class::Block | Class::Renderer => false,
        }
    }

    /// 描画先か。
    ///
    /// # 契約
    /// - 後: ウィンドウの描画先と、合わせた描画先と、文脈は `true` @kani(d2d_interfaces)
    #[must_use]
    pub const fn is_target(self) -> bool {
        matches!(self, Class::WindowTarget | Class::BitmapTarget | Class::DcTarget | Class::WicTarget | Class::Context)
    }
}

/// オブジェクトのポインタの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
pub enum Face {
    /// 作ったときのポインタ。
    Main,
    /// 工場の ID2D1Multithread。
    Multithread,
    /// 描画先の ID2D1DeviceContext。
    Context,
    /// 描画先の ID2D1GdiInteropRenderTarget。
    Interop,
    /// エフェクトの出力の ID2D1Image。
    Output,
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
        Class::Factory => &[FACTORY, FACTORY1, FACTORY2, FACTORY3, FACTORY4, FACTORY5, FACTORY6, FACTORY7, FACTORY8],
        Class::Rectangle => &[RESOURCE, GEOMETRY, RECTANGLE],
        Class::Rounded => &[RESOURCE, GEOMETRY, ROUNDED],
        Class::Ellipse => &[RESOURCE, GEOMETRY, ELLIPSE],
        Class::Group => &[RESOURCE, GEOMETRY, GROUP],
        Class::Transformed => &[RESOURCE, GEOMETRY, TRANSFORMED],
        Class::Path => &[RESOURCE, GEOMETRY, PATH, PATH1],
        Class::Sink => &[SIMPLIFIED_SINK, SINK],
        Class::Stroke => &[RESOURCE, STROKE, STROKE1],
        Class::Block => &[RESOURCE, BLOCK, BLOCK1],
        Class::Device => &[RESOURCE, DEVICE, DEVICE1, DEVICE2, DEVICE3, DEVICE4, DEVICE5, DEVICE6, DEVICE7],
        Class::WindowTarget => &[RESOURCE, TARGET, WINDOW_TARGET],
        Class::BitmapTarget => &[RESOURCE, TARGET, BITMAP_TARGET],
        Class::DcTarget => &[RESOURCE, TARGET, DC_TARGET],
        Class::Context | Class::WicTarget => &[RESOURCE, TARGET, CONTEXT, CONTEXT1, CONTEXT2, CONTEXT3, CONTEXT4, CONTEXT5, CONTEXT6, CONTEXT7],
        Class::Bitmap => &[RESOURCE, IMAGE, BITMAP, BITMAP1],
        Class::Solid => &[RESOURCE, BRUSH, SOLID],
        Class::Linear => &[RESOURCE, BRUSH, LINEAR],
        Class::Radial => &[RESOURCE, BRUSH, RADIAL],
        Class::BitmapBrush => &[RESOURCE, BRUSH, BITMAP_BRUSH, BITMAP_BRUSH1],
        Class::ImageBrush => &[RESOURCE, BRUSH, IMAGE_BRUSH],
        Class::Stops => &[RESOURCE, STOPS, STOPS1],
        Class::Layer => &[RESOURCE, LAYER],
        Class::CommandList => &[RESOURCE, IMAGE, COMMAND_LIST],
        Class::Effect => &[EFFECT, PROPERTIES],
        Class::Renderer => &[],
    }
}

/// 種類 `class` のオブジェクトが IID `iid` に答えるもの。
///
/// # 契約
/// - 拒む: 測っていない IID は `Unmeasured::Interface` (実機のオブジェクトは新しい版のインターフェイスも持つ)
/// - 後: IUnknown と、その種類のインターフェイスとその親は `Main`、工場の ID2D1Multithread は `Multithread`、描画先の ID2D1DeviceContext と ID2D1DeviceContext1〜7 は `Context` (WIC の描画先は作ったときのポインタが文脈なので `Main`)、ID2D1GdiInteropRenderTarget は `Interop`、測った他の IID は `Refused` @kani(d2d_interfaces) @kani(d2d_target_interfaces) @test(sake-d2d1-core interfaces::tests) @test(sake::guests d2dfact::the_default_host_matches_windows) @test(sake::guests d2dnewiid::the_default_host_matches_windows) @test(sake::guests d2dwictarget::the_default_host_matches_windows)
pub fn wanted(class: Class, iid: [u8; 16]) -> Result<Wanted, Unmeasured> {
    let iid = u128::from_le_bytes(iid);
    // エフェクトの ID2D1Image と ID2D1Resource は、出力の画像のポインタが答える (guest/d2deffect.golden)。
    if class == Class::Effect && matches!(iid, IMAGE | RESOURCE) {
        return Ok(Wanted::Face(Face::Output));
    }
    if iid == UNKNOWN || answered(class).contains(&iid) {
        return Ok(Wanted::Face(Face::Main));
    }
    if iid == MULTITHREAD && class == Class::Factory {
        return Ok(Wanted::Face(Face::Multithread));
    }
    if class.is_target() && answered(Class::Context).contains(&iid) && !matches!(iid, RESOURCE | TARGET) {
        return Ok(Wanted::Face(Face::Context));
    }
    if class.is_target() && iid == INTEROP {
        return Ok(Wanted::Face(Face::Interop));
    }
    let measured = MEASURED.contains(&iid) || ((class == Class::Factory || class.belongs_to_device()) && DEVICE_MEASURED.contains(&iid))
        || ((matches!(class, Class::Factory | Class::Device) || class.is_target()) && OWNER_MEASURED.contains(&iid));
    let newer = (matches!(class, Class::Factory | Class::Device) || class.is_target()) && NEWER_MEASURED.contains(&iid);
    if measured || newer { Ok(Wanted::Refused) } else { Err(Unmeasured::Interface) }
}
