//! 二つの文字を一つにする組。macOS 26 が合成する組をそのまま持つ (Unicode の正準合成より少ない)。
//!
//! ハングルの音節は算術で作り、ほかは記録 (kikizake の mac/objc/iconvcomposing) から写した表を引く。

/// 表の一行: 前の文字、後ろの文字、合わせた文字 (どれも 2 バイトの大きい桁から)。前の二つの順に並ぶ。
const PAIRS: &[u8] = include_bytes!("pairs.bin");
/// 一行のバイト数。
const ROW: usize = 6;

/// 隣り合う二つの文字。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Adjacent {
    /// 前の文字。
    pub first: u32,
    /// 後ろの文字。
    pub second: u32,
}

/// `pair` を合わせた文字。
///
/// # 契約
/// - 後: 記録の組の文字と、ハングルの音節だけ @test(composes_what_macos_composes)
#[must_use]
pub fn compose(pair: Adjacent) -> Option<u32> {
    syllable(pair).or_else(|| listed(pair))
}

/// ハングルの初声と中声、終声の無い音節と終声を合わせた音節。
fn syllable(pair: Adjacent) -> Option<u32> {
    let Adjacent { first, second } = pair;
    let initial = first.checked_sub(0x1100).filter(|at| *at < 19);
    let vowel = second.checked_sub(0x1161).filter(|at| *at < 21);
    if let (Some(initial), Some(vowel)) = (initial, vowel) {
        return Some(0xAC00_u32.saturating_add(initial.saturating_mul(21).saturating_add(vowel).saturating_mul(28)));
    }
    let open = first.checked_sub(0xAC00).is_some_and(|at| at < 11_172 && at % 28 == 0);
    let last = second.checked_sub(0x11A7).filter(|at| (1..28).contains(at));
    last.filter(|_| open).map(|last| first.saturating_add(last))
}

/// 表の組の文字。
fn listed(pair: Adjacent) -> Option<u32> {
    let Adjacent { first, second } = pair;
    let key = (u16::try_from(first).ok()?, u16::try_from(second).ok()?);
    let (rows, _) = PAIRS.as_chunks::<ROW>();
    let cells = |row: &[u8; ROW]| {
        let [a, b, c, d, e, f] = *row;
        ((u16::from_be_bytes([a, b]), u16::from_be_bytes([c, d])), u16::from_be_bytes([e, f]))
    };
    let at = rows.binary_search_by_key(&key, |row| cells(row).0).ok()?;
    rows.get(at).map(|row| u32::from(cells(row).1))
}
