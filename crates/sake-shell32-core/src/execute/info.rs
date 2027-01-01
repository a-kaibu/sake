//! SHELLEXECUTEINFO の形と旗。番地とハンドルの欄は番地の幅で、後の欄の場所もずれる (guest/shellmask.golden・guest/x64shellmask.golden)。

use sake_save::Save;
use sake_winapi::word::Word;

#[cfg(test)]
mod tests;

/// SEE_MASK_NOCLOSEPROCESS。
const KEEP_PROCESS: u32 = 0x0000_0040;
/// SEE_MASK_NOASYNC。
const NO_ASYNC: u32 = 0x0000_0100;
/// SEE_MASK_DOENVSUBST。
const EXPAND: u32 = 0x0000_0200;
/// SEE_MASK_FLAG_NO_UI。
const NO_UI: u32 = 0x0000_0400;
/// SEE_MASK_ASYNCOK。
const ASYNC_OK: u32 = 0x0010_0000;
/// 起こし方を変えないと測った旗の残り: UNICODE・NO_CONSOLE・NOZONECHECKS・WAITFORINPUTIDLE・FLAG_LOG_USAGE。
const UNCHANGING: u32 = 0x0000_4000 | 0x0000_8000 | 0x0080_0000 | 0x0200_0000 | 0x0400_0000;
/// 測った旗の全部。
const MEASURED: u32 = KEEP_PROCESS | NO_ASYNC | EXPAND | NO_UI | ASYNC_OK | UNCHANGING;

/// cbSize の値 (構造体の大きさ)。
///
/// # 契約
/// - 後: 32 ビットは 60、x64 は 112 @test(prop_the_fields_are_read_from_their_places)
#[must_use]
pub const fn size(word: Word) -> u32 {
    match word {
        Word::Narrow => 60,
        Word::Wide => 112,
    }
}

/// 答え方を変える fMask の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Mask(u32);

impl Mask {
    /// hProcess に子のハンドルを残すか (無ければ NULL を書く)。起こし終える前に戻る ([`Mask::pending`]) ときは残さない。
    #[must_use]
    pub const fn keeps_process(self) -> bool {
        self.0 & KEEP_PROCESS != 0 && !self.pending()
    }

    /// lpFile と lpDirectory の `%名前%` を展開するか。
    #[must_use]
    pub const fn expands(self) -> bool {
        self.0 & EXPAND != 0
    }

    /// 失敗を窓で知らせないか。
    #[must_use]
    pub const fn quiet(self) -> bool {
        self.0 & NO_UI != 0
    }

    /// 起こせたときに最後のエラーが E_PENDING になるか (SEE_MASK_NOASYNC の無い SEE_MASK_ASYNCOK)。
    #[must_use]
    pub const fn pending(self) -> bool {
        self.0 & ASYNC_OK != 0 && self.0 & NO_ASYNC == 0
    }
}

/// 読む指定の欄 (番地は 0 が NULL)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Info {
    /// fMask。
    pub mask: Mask,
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

/// 読み分けた構造体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// cbSize が構造体の大きさでない。
    WrongSize,
    /// 起こす指定。
    Asked(Info),
}

/// 欄の位置。
struct Offsets {
    verb: usize,
    file: usize,
    parameters: usize,
    directory: usize,
    show: usize,
}

const fn offsets(word: Word) -> Offsets {
    match word {
        Word::Narrow => Offsets { verb: 12, file: 16, parameters: 20, directory: 24, show: 28 },
        Word::Wide => Offsets { verb: 16, file: 24, parameters: 32, directory: 40, show: 48 },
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

/// 構造体のバイトを読む。cbSize が違えば他の欄を見ない。hwnd と、旗を立てていないので読まれない欄 (lpIDList・lpClass・hkeyClass・
/// dwHotKey・hIcon) と、出力の hInstApp・hProcess は見ない。
///
/// # 契約
/// - 拒む: 読めない長さ、測っていない旗、4 GiB 以上の番地は `None`
/// - 後: cbSize が違えば [`Read::WrongSize`]、他は欄の値 (guest/shellmask.golden) @test(prop_the_fields_are_read_from_their_places)
#[must_use]
pub fn read(bytes: &[u8], word: Word) -> Option<Read> {
    if long(bytes, 0)? != size(word) {
        return Some(Read::WrongSize);
    }
    let mask = long(bytes, 4)?;
    if mask & !MEASURED != 0 {
        return None;
    }
    let at = offsets(word);
    Some(Read::Asked(Info {
        mask: Mask(mask),
        verb: address(bytes, at.verb, word)?,
        file: address(bytes, at.file, word)?,
        parameters: address(bytes, at.parameters, word)?,
        directory: address(bytes, at.directory, word)?,
        show: long(bytes, at.show)?,
    }))
}
