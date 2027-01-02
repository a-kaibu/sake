//! libz と libiconv のホストの呼び出し。

/// 圧縮と文字コードの変換。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Codec {
    /// `zlibVersion`
    ZlibVersion,
    /// `crc32`
    Crc32,
    /// `inflateInit_`
    InflateInit,
    /// `inflate`
    Inflate,
    /// `inflateEnd`
    InflateEnd,
    /// `deflateInit_`
    DeflateInit,
    /// `deflate`
    Deflate,
    /// `deflateEnd`
    DeflateEnd,
    /// `iconv_open`
    IconvOpen,
    /// `iconv`
    Iconv,
    /// `iconv_close`
    IconvClose,
}
