//! 工場を通さずに呼ぶ関数: 画素の形式の変換、工場の作り手、共有メモリの上のビットマップ。
//!
//! 全て Windows 実機 (guest/wicflat.golden・guest/wicsection.golden) で測った。

use super::info::greeting;
use sake_windowscodecs_core::factory::components;
use sake_windowscodecs_core::factory::section;
use super::factory::created::bitmaps;
use super::converter;
use super::objects::counting;
use sake::win::api::{Api, api};

/// 関数の表。
pub static APIS: [Api; 4] = [
    api!(Windowscodecs, "WICConvertBitmapSource", narrow step(counting) converter::ConvertBitmapSource),
    api!(Windowscodecs, "WICCreateBitmapFromSection", narrow step(bitmaps) section::CreateBitmapFromSection),
    api!(Windowscodecs, "WICCreateBitmapFromSectionEx", narrow step(bitmaps) section::CreateBitmapFromSectionEx),
    api!(Windowscodecs, "WICCreateImagingFactory_Proxy", narrow step(greeting) components::CreateImagingFactory),
];
