//! 実機の Windows で測った読みの並びを持つ試験の道具。一行に一つのファイルで、`名前 中身 読み HRESULT`。

/// 一行。
pub(super) struct Measured<'a> {
    /// ファイルの名前。
    pub(super) name: &'a str,
    /// 読み手に渡すバイト。
    pub(super) data: Vec<u8>,
    /// 読みの `(位置, 大きさ)` の並び。
    pub(super) reads: Vec<(u32, u32)>,
    /// 失敗の HRESULT。
    pub(super) failure: Option<u32>,
}

/// 16 進の列のバイト。
fn unhex(text: &str) -> Vec<u8> {
    text.as_bytes().chunks(2).filter_map(|pair| core::str::from_utf8(pair).ok().and_then(|pair| u8::from_str_radix(pair, 16).ok())).collect()
}

/// `text` の行。
pub(super) fn lines(text: &str) -> impl Iterator<Item = Measured<'_>> {
    text.lines().filter_map(|line| {
        let mut fields = line.split(' ');
        let (name, data, trace, result) = (fields.next()?, fields.next()?, fields.next()?, fields.next()?);
        let reads = trace
            .split(',')
            .filter_map(|read| read.split_once(':'))
            .filter_map(|(at, len)| at.parse().ok().zip(len.parse().ok()))
            .collect();
        let failure = u32::from_str_radix(result.trim_start_matches("0x"), 16).ok().filter(|&result| result != 0);
        Some(Measured { name, data: unhex(data), reads, failure })
    })
}
