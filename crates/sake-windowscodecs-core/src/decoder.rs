//! IWICBitmapDecoder と IWICBitmapFrameDecode。
//!
//! 全て Windows 実機 (guest/wicdecoder.golden・guest/wicframe.golden) で測った。
//! - デコーダーの GetPreview と GetColorContexts は引数が NULL でも WINCODEC_ERR_UNSUPPORTEDOPERATION、GetThumbnail は
//!   WINCODEC_ERR_CODECNOTHUMBNAIL。
//! - 絵の GetThumbnail は、JPEG でなければ WINCODEC_ERR_CODECNOTHUMBNAIL。

pub mod calls;
pub mod frames;
pub mod idat;
pub mod state;
#[cfg(kani)]
mod proofs;
