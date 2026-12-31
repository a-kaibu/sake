//! SHELLEXECUTEINFO の形。番地とハンドルの欄は番地の幅で、後の欄の場所もずれる (guest/shellrun.golden・guest/x64shellrun.golden)。

use sake_winapi::word::Word;

#[cfg(test)]
mod tests;

/// 測った fMask。
const MEASURED_MASK: u32 = 0x0080_0540;

/// cbSize の値 (構造体の大きさ)。
///
/// # 契約
/// - 後: 32 ビットは 60、x64 は 112 @test(prop_only_the_measured_shape_is_read)
#[must_use]
pub const fn size(word: Word) -> u32 {
    match word {
        Word::Narrow => 60,
        Word::Wide => 112,
    }
}

/// 読む指定の欄 (番地は 0 が NULL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// lpVerb。
    pub verb: u32,
    /// lpFile。
    pub file: u32,
    /// lpParameters。
    pub parameters: u32,
    /// lpDirectory。
    pub directory: u32,
    /// nShow。
    pub show: u32,
}

/// 欄の位置。
struct Offsets {
    verb: usize,
    file: usize,
    parameters: usize,
    directory: usize,
    show: usize,
    /// 0 でなければならない欄 (hInstApp・lpIDList・lpClass・hkeyClass・dwHotKey・hIcon) の位置と長さ。
    empty: [(usize, usize); 6],
}

const fn offsets(word: Word) -> Offsets {
    match word {
        Word::Narrow => Offsets { verb: 12, file: 16, parameters: 20, directory: 24, show: 28, empty: [(32, 4), (36, 4), (40, 4), (44, 4), (48, 4), (52, 4)] },
        Word::Wide => Offsets { verb: 16, file: 24, parameters: 32, directory: 40, show: 48, empty: [(56, 8), (64, 8), (72, 8), (80, 8), (88, 4), (96, 8)] },
    }
}

/// `at` からの 4 バイトの小さい端の値。
fn long(bytes: &[u8], at: usize) -> Option<u32> {
    let field = bytes.get(at..)?.first_chunk::<4>()?;
    Some(u32::from_le_bytes(*field))
}

/// `at` の番地の欄。4 GiB 以上なら `None`。
fn address(bytes: &[u8], at: usize, word: Word) -> Option<u32> {
    match word {
        Word::Narrow => long(bytes, at),
        Word::Wide => u32::try_from(u64::from_le_bytes(*bytes.get(at..)?.first_chunk::<8>()?)).ok(),
    }
}

/// 構造体のバイトを読む。測った形 (cbSize が構造体の大きさ、fMask 0x800540、lpIDList・lpClass・hkeyClass・dwHotKey・hIcon と
/// hInstApp が 0) でないか、番地が 4 GiB 以上なら `None`。hwnd は起こせるかに関わらず、hProcess は出力なので見ない。
///
/// # 契約
/// - 後: 上の形なら欄の値 @test(prop_only_the_measured_shape_is_read)
#[must_use]
pub fn read(bytes: &[u8], word: Word) -> Option<Info> {
    let at = offsets(word);
    let measured = long(bytes, 0)? == size(word)
        && long(bytes, 4)? == MEASURED_MASK
        && at.empty.iter().all(|&(from, len)| bytes.get(from..).and_then(|rest| rest.get(..len)).is_some_and(|field| field.iter().all(|&byte| byte == 0)));
    if !measured {
        return None;
    }
    Some(Info {
        verb: address(bytes, at.verb, word)?,
        file: address(bytes, at.file, word)?,
        parameters: address(bytes, at.parameters, word)?,
        directory: address(bytes, at.directory, word)?,
        show: long(bytes, at.show)?,
    })
}
