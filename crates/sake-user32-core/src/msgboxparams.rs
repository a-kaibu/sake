//! MessageBoxIndirectA・W の MSGBOXPARAMS (32 ビットの 40 バイトの構造体) の読み方。
//!
//! Windows 実機 (guest/msgboxex.golden) では、cbSize が 0・36・44 でも同じ箱が出る。lpszIcon は MB_USERICON、dwContextHelpId と
//! lpfnMsgBoxCallback は MB_HELP のときだけ使い、どちらの旗も箱の扱わない旗である。英語版の Windows では dwLanguageId を変えても
//! ボタンは英語のまま。

#[cfg(test)]
mod tests;

use sake_winapi::guest::Va;

/// MSGBOXPARAMS の大きさ。
pub const SIZE: usize = 40;

/// 文字列の引数: 番地か、HIWORD が 0 の文字列の資源の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// NULL。
    Null,
    /// 文字列の資源の番号 (MAKEINTRESOURCE)。
    Resource(u16),
    /// 文字列の番地。
    Text(Va),
}

/// MSGBOXPARAMS のうち、箱を作るのに使う欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Params {
    /// hwndOwner。
    pub owner: u32,
    /// hInstance。
    pub instance: u32,
    /// lpszText。
    pub text: Source,
    /// lpszCaption。
    pub caption: Source,
    /// dwStyle。
    pub style: u32,
}

/// 文字列の引数の語 `word` の指すもの。
fn source(word: u32) -> Source {
    match u16::try_from(word) {
        Ok(0) => Source::Null,
        Ok(id) => Source::Resource(id),
        Err(_) => Source::Text(Va::new(word)),
    }
}

/// 構造体のバイト `bytes` の欄。
#[must_use]
pub fn params(bytes: &[u8; SIZE]) -> Params {
    let mut words = [0u32; SIZE / 4];
    for (word, chunk) in words.iter_mut().zip(bytes.as_chunks::<4>().0) {
        for (shift, byte) in [0u32, 8, 16, 24].into_iter().zip(chunk) {
            *word |= u32::from(*byte) << shift;
        }
    }
    let [_, owner, instance, text, caption, style, ..] = words;
    Params { owner, instance, text: source(text), caption: source(caption), style }
}
