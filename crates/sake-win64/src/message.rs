//! ウィンドウのメッセージの LPARAM が指す物の、32 ビットと 64 ビットでの形。
//!
//! x64 の手続きと user32 の間では、LPARAM の指す構造体の並びが幅で変わる。形を知らないメッセージの番地は、そのまま渡すと中身が崩れるので、
//! 渡さずに断れるように [`Lparam::Unknown`] と答える。

use crate::call::{Arg, Copy};
use crate::types::{Direction, Kind};

/// メッセージの LPARAM。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lparam {
    /// 値か、どちらの幅でも同じ形の物 (文字列) を指す番地。
    Plain,
    /// 構造体を指す番地。同じ形の構造体なら [`Kind::Same`]。
    Pointed(Kind),
    /// 形を確かめていない。
    Unknown,
}

const WM_CREATE: u32 = 0x0001;
const WM_GETMINMAXINFO: u32 = 0x0024;
const WM_NCCREATE: u32 = 0x0081;
const WM_NCCALCSIZE: u32 = 0x0083;

/// システムのメッセージのうち、LPARAM が値かハンドルか文字列のもの。
const PLAIN: [(u32, u32); 17] = [
    (0x0000, 0x0000),
    (0x0002, 0x0003),
    (0x0005, 0x0008),
    (0x000A, 0x0010),
    (0x0012, 0x0012),
    (0x0014, 0x0015),
    (0x0018, 0x0018),
    (0x001C, 0x001C),
    (0x0020, 0x0021),
    (0x0082, 0x0082),
    (0x0084, 0x0086),
    (0x0100, 0x0109),
    (0x0111, 0x0113),
    (0x0200, 0x020E),
    (0x0281, 0x0282),
    // WM_APP の範囲と、登録したメッセージの範囲。番号の意味はアプリが決め、user32 は中身を読まない。
    (0x8000, 0xBFFF),
    (0xC000, 0xFFFF),
];

/// メッセージの番号と WPARAM。LPARAM の形はこの二つで決まる。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sent {
    /// 番号。
    pub message: u32,
    /// WPARAM。
    pub wparam: u32,
}

/// メッセージ `sent` の LPARAM。
///
/// # 契約
/// - 後: WM_CREATE と WM_NCCREATE は CREATESTRUCT、WM_GETMINMAXINFO と WPARAM が 0 の WM_NCCALCSIZE は同じ形の構造体、[`PLAIN`] の範囲は [`Lparam::Plain`]、他は [`Lparam::Unknown`] @test(sake-win64::message tests::the_shapes_are_in_the_type_table)
///
/// 篩型で絞らない: 番号はどの値でも (表と比べるだけ)
#[must_use]
pub fn lparam(sent: Sent) -> Lparam {
    let Sent { message, wparam } = sent;
    match message {
        WM_CREATE | WM_NCCREATE => Lparam::Pointed(Kind::Struct("CREATESTRUCTA")),
        WM_GETMINMAXINFO => Lparam::Pointed(Kind::Same(40)),
        WM_NCCALCSIZE if wparam == 0 => Lparam::Pointed(Kind::Same(16)),
        _ if PLAIN.iter().any(|(first, last)| (*first..=*last).contains(&message)) => Lparam::Plain,
        _ => Lparam::Unknown,
    }
}

/// メッセージを引数に受ける関数の、引数の中のメッセージの番号の位置。WPARAM と LPARAM はその後に続く。
const TAKING: [(&str, usize); 3] = [("DefWindowProcA", 1), ("PostMessageA", 1), ("SendMessageA", 1)];

/// x64 のコードが渡すメッセージの形を確かめられない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unshaped {
    /// メッセージの番号。
    pub message: u32,
}

/// 関数 `name` の引数 `args` (64 ビットの値は `values`) のメッセージの LPARAM が、幅で形の変わる構造体を指すなら、32 ビットの形の写しを渡す。
///
/// # 契約
/// - 拒む: 形を確かめていないメッセージの 0 でない LPARAM なら [`Unshaped`] @test(sake-win64::message tests::a_structure_is_copied_for_the_narrow_function)
/// - 後: メッセージを受けない関数と、LPARAM が 0 か値か同じ形の構造体なら変えない。形の変わる構造体なら読むだけの写し @test(sake-win64::message tests::a_structure_is_copied_for_the_narrow_function)
/// - 変える: args
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: 値はどれでも (合わなければ断る)
pub fn lower(name: &str, values: &[u64], args: &mut [Arg]) -> Result<(), Unshaped> {
    let Some((_, at)) = TAKING.iter().find(|(known, _)| *known == name) else { return Ok(()) };
    let after = |steps: usize| at.saturating_add(steps);
    let word = |index: usize| match args.get(index) {
        Some(Arg::Word(word)) => Some(*word),
        Some(Arg::Long(_) | Arg::Inline { .. } | Arg::Copy(_)) | None => None,
    };
    let (Some(message), Some(wparam)) = (word(*at), word(after(1))) else { return Ok(()) };
    if values.get(after(2)) == Some(&0) {
        return Ok(());
    }
    let Some(passed) = args.get_mut(after(2)) else { return Ok(()) };
    match lparam(Sent { message, wparam }) {
        Lparam::Plain => Ok(()),
        Lparam::Pointed(kind) if kind.sizes().is_some_and(|(narrow, wide)| narrow == wide) => Ok(()),
        Lparam::Pointed(kind) => {
            let Arg::Word(at) = *passed else { return Err(Unshaped { message }) };
            *passed = Arg::Copy(Copy { at, kind, count: 1, direction: Direction::Read });
            Ok(())
        }
        Lparam::Unknown => Err(Unshaped { message }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// WM_NCCREATE の CREATESTRUCT は写しを渡し、値の LPARAM はそのまま、知らないメッセージは断る。
    #[test]
    fn a_structure_is_copied_for_the_narrow_function() {
        let call = |message: u32, lparam: u64| {
            let mut args = [Arg::Word(1), Arg::Word(message), Arg::Word(0), Arg::Word(0x1000)];
            lower("DefWindowProcA", &[1, u64::from(message), 0, lparam], &mut args).map(|()| args[3])
        };
        assert_eq!(call(WM_NCCREATE, 0x1000), Ok(Arg::Copy(Copy { at: 0x1000, kind: Kind::Struct("CREATESTRUCTA"), count: 1, direction: Direction::Read })));
        assert_eq!(call(0x000C, 0x1000), Ok(Arg::Word(0x1000)));
        assert_eq!(call(0x0046, 0x1000), Err(Unshaped { message: 0x0046 }));
        assert_eq!(call(0x0046, 0), Ok(Arg::Word(0x1000)));
    }

    /// 形を答えるメッセージの構造体は型の表にあり、範囲の表は順に並んで重ならない。
    #[test]
    fn the_shapes_are_in_the_type_table() {
        for message in 0..=0x1_0000 {
            for wparam in [0, 1] {
                if let Lparam::Pointed(kind) = lparam(Sent { message, wparam }) {
                    let (narrow, wide) = kind.sizes().unwrap_or_else(|| panic!("{message:#x}"));
                    assert!(narrow != 0 && narrow <= wide, "{message:#x}");
                }
            }
        }
        assert!(PLAIN.windows(2).all(|pair| matches!(pair, [(first, last), (next, _)] if first <= last && last < next)));
        assert_eq!(lparam(Sent { message: WM_NCCALCSIZE, wparam: 1 }), Lparam::Unknown);
        assert_eq!(lparam(Sent { message: 0x0046, wparam: 0 }), Lparam::Unknown);
    }
}
