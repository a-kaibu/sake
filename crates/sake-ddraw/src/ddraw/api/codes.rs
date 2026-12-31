//! DirectDraw の戻り値と旗の値。

pub(in crate::ddraw) use sake_ddraw_core::drivers::DD_OK;
pub(in crate::ddraw) const E_NOTIMPL: u32 = 0x8000_4001;
pub(in crate::ddraw) use sake_ddraw_core::drivers::DDERR_INVALIDPARAMS;
pub(in crate::ddraw) const DDERR_SURFACEBUSY: u32 = 0x8876_01AE;

pub(in crate::ddraw) use sake_ddraw_core::codes::{DDERR_NOTFOUND, E_INVALIDARG};
pub(in crate::ddraw) use sake_ddraw_core::codes::{DDERR_NOPALETTEATTACHED};
