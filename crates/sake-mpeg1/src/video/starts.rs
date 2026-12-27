//! 開始コードを探す。


/// 開始符号の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Start {
    Picture,
    Slice(u8),
    Sequence,
    Group,
    End,
    /// 利用者のデータ・拡張など、読み飛ばす部分。
    Other,
}

impl Start {
    /// 開始符号の最後のバイトの種類。
    ///
    /// # 契約
    /// - 後: 表 (2.4.2.1 節) の種類 @test(a_stream_decodes_to_the_measured_pictures)
    pub(super) const fn of(code: u8) -> Start {
        match code {
            0x00 => Start::Picture,
            0x01..=0xaf => Start::Slice(code),
            0xb3 => Start::Sequence,
            0xb7 => Start::End,
            0xb8 => Start::Group,
            _ => Start::Other,
        }
    }
}

/// `data` の `from` 以後の最初の開始符号: 種類と、符号の後の位置。
///
/// # 契約
/// - 拒む: 無ければ `None`
/// - 後: 00 00 01 の後の 1 バイトの種類と、その次の位置 @test(a_stream_decodes_to_the_measured_pictures)
pub(super) fn next_start(data: &[u8], from: usize) -> Option<(Start, usize)> {
    let rest = data.get(from..)?;
    let at = rest.windows(4).position(|four| matches!(four, [0, 0, 1, _]))?;
    let code = rest.get(at.saturating_add(3))?;
    Some((Start::of(*code), from.saturating_add(at).saturating_add(4)))
}
