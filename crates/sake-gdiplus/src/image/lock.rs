//! 絵の画素の貸し出しと返却の表。処理は [`sake_gdiplus_core::image::lock`]。

use sake::win::api::{Api, api};
use sake_gdiplus_core::image::lock;

use crate::image::view;

/// 貸し出しの関数。
pub static APIS: [Api; 2] = [
    api!(Gdiplus, "GdipBitmapLockBits", narrow step(view) lock::LockBits),
    api!(Gdiplus, "GdipBitmapUnlockBits", narrow step(view) lock::UnlockBits),
];
