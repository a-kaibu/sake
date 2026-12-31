//! システムのコントロールの下位クラスの、様式と文字の計算。

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// BS_DEFPUSHBUTTON。
pub const BS_DEFPUSHBUTTON: u32 = 0x0001;

/// BM_SETSTYLE の頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Restyle {
    /// 今の様式。
    pub style: u32,
    /// WPARAM (新しい様式の下の語)。
    pub wparam: u32,
    /// LPARAM (描き直しを求めるか)。
    pub lparam: u32,
}

impl Restyle {
    /// BM_SETSTYLE の後の様式。
    ///
    /// # 契約
    /// - 拒む: BS_PUSHBUTTON と BS_DEFPUSHBUTTON の間の変化で、描き直しを求めるもの (guest/wizrich.ja-golden) でなければ `None`
    /// - 後: 下の語だけを替えた様式 @kani(user_button_restyled)
    #[must_use]
    pub const fn restyled(self) -> Option<u32> {
        let Self { style, wparam, lparam } = self;
        if lparam == 1 && wparam <= BS_DEFPUSHBUTTON && style & 0xFFFF == wparam ^ BS_DEFPUSHBUTTON { Some(style ^ BS_DEFPUSHBUTTON) } else { None }
    }
}

/// 改行が CR LF の組だけか (他の改行を含む文書の WM_GETTEXT は測っていない)。
///
/// # 契約
/// - 後: 一つだけの CR も LF も無ければ真 @test(only_paired_line_ends_are_read_back)
#[must_use]
pub fn paired_lines(text: &[u8]) -> bool {
    let mut previous = 0;
    for byte in text {
        if (*byte == b'\n') != (previous == b'\r') {
            return false;
        }
        previous = *byte;
    }
    previous != b'\r'
}

/// 一つだけの CR と LF を CR LF に数えた `text` の長さ (RichEdit20A の WM_GETTEXTLENGTH。guest/rich20.golden の second.text)。
///
/// # 契約
/// - 拒む: CR CR LF のある文書 (Windows で測っていない) は `None`
/// - 後: 長さに、一つだけの CR と LF の数を足す @test(only_paired_line_ends_are_read_back)
#[must_use]
pub fn length_with_pairs(text: &[u8]) -> Option<usize> {
    if text.windows(3).any(|three| three == b"\r\r\n") {
        return None;
    }
    let ends = text.iter().filter(|byte| matches!(byte, b'\r' | b'\n')).count();
    let paired = text.windows(2).filter(|two| *two == b"\r\n").count().checked_mul(2)?;
    text.len().checked_add(ends.checked_sub(paired)?)
}
