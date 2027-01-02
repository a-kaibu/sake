//! コールバックが箱へ送る BFFM_* のメッセージ。

use sake_winapi::encoding::Encoding;

/// 箱への指図。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    /// 状態の欄の文字 (lParam の文字列)。
    StatusText {
        /// 文字列の文字種。
        encoding: Encoding,
    },
    /// OK を使えるか (lParam が 0 でなければ使える)。
    EnableOk,
    /// 選ぶ項目 (wParam が 0 なら lParam は項目の一覧、他は道筋)。
    Select {
        /// 道筋の文字種。
        encoding: Encoding,
    },
    /// OK の文字 (lParam の UTF-16 の文字列)。
    OkText,
    /// 開く項目 (従来型は無視する)。
    Expand,
}

/// メッセージ `message` の指図。
///
/// # 契約
/// - 拒む: BFFM_* でないメッセージは `None`
/// - 後: A と W の番号は同じ指図の幅違い @test(tests::the_two_widths_ask_the_same)
#[must_use]
pub const fn request(message: u32) -> Option<Request> {
    Some(match message {
        0x0464 => Request::StatusText { encoding: Encoding::Ansi },
        0x0465 => Request::EnableOk,
        0x0466 => Request::Select { encoding: Encoding::Ansi },
        0x0467 => Request::Select { encoding: Encoding::Wide },
        0x0468 => Request::StatusText { encoding: Encoding::Wide },
        0x0469 => Request::OkText,
        0x046A => Request::Expand,
        _ => return None,
    })
}
