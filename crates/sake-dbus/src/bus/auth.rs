//! 接続の始めの認証 (「Authentication Protocol」)。身元はソケットの持ち主の利用者番号で、記述子の受け渡しは受けない。

use sake_num::{Absent, OrAbsent as _};

/// 一行の上限。
const LINE: usize = 16 * 1024;

/// 認証の進み。
#[derive(Clone, Copy, Debug)]
pub(super) enum Auth {
    /// 始めの 0 バイトを待つ。
    Nul,
    /// `AUTH` を待つ。
    Mechanism,
    /// `EXTERNAL` の `DATA` を待つ。
    Data,
    /// `BEGIN` を待つ。
    Begin,
}

/// 一行への応え。
pub(super) enum Step {
    /// 続きの行を待つ。
    Reply(Auth, String),
    /// 伝文が始まる。
    Done,
    /// 接続を切る。
    Refused,
}

/// 16 進の字句が `user` の 10 進の字句か。
fn claims(hex: &str, user: u32) -> bool {
    let digits = user.to_string();
    digits.len().checked_mul(2) == Some(hex.len())
        && digits.bytes().zip(hex.as_bytes().chunks(2)).all(|(byte, pair)| core::str::from_utf8(pair).is_ok_and(|pair| u8::from_str_radix(pair, 16) == Ok(byte)))
}

impl Auth {
    pub(super) fn line(self, line: &str, user: u32, guid: &str) -> Step {
        let accepted = || Step::Reply(Auth::Begin, format!("OK {guid}"));
        let rejected = || Step::Reply(Auth::Mechanism, "REJECTED EXTERNAL".to_owned());
        let (command, argument) = line.split_once(' ').absent(Absent::NotFound, (line, ""));
        // 受ける仕組みの 16 進でない引数は、誤りと答える。
        let data = match command {
            "AUTH" => argument.strip_prefix("EXTERNAL ").absent(Absent::NotFound, ""),
            "DATA" => argument,
            _ => "",
        };
        if data.len() % 2 != 0 || !data.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Step::Reply(self, "ERROR".to_owned());
        }
        match (self, command) {
            (Auth::Mechanism, "AUTH") => match argument.split_once(' ').absent(Absent::NotFound, (argument, "")) {
                ("EXTERNAL", "") => Step::Reply(Auth::Data, "DATA".to_owned()),
                ("EXTERNAL", claim) if claims(claim, user) => accepted(),
                _ => rejected(),
            },
            (Auth::Data, "DATA") if argument.is_empty() || claims(argument, user) => accepted(),
            (Auth::Begin, "BEGIN") => Step::Done,
            (_, "BEGIN") => Step::Refused,
            (Auth::Data, "DATA") | (Auth::Data | Auth::Begin, "CANCEL") | (_, "ERROR") => rejected(),
            _ => Step::Reply(self, "ERROR".to_owned()),
        }
    }

    /// 溜まったバイトから、次の一行 (`\r\n` を除く) の長さ。
    pub(super) fn end(pending: &[u8]) -> Result<Option<usize>, ()> {
        match pending.windows(2).position(|pair| pair == b"\r\n") {
            Some(at) => Ok(Some(at)),
            None if pending.len() > LINE => Err(()),
            None => Ok(None),
        }
    }
}
