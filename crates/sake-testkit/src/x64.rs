//! x64 の Windows (PE32+) のゲスト (guest/x64/*.c)。

/// 4 GiB より上を望む実行ファイル。
pub const SHAPE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/x64/high/shape.exe"));
/// 4 GiB より下だけに置く実行ファイル。32 ビットの番地も持つ。
pub const SHAPE_LOW: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/x64/low/shape.exe"));
/// [`SHAPE`] と [`SHAPE_LOW`] が使う DLL (parts64.dll)。
pub const PARTS: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/x64/parts64.dll"));
