//! ディレクトリの名前を読む関数 (kernel32 の `GetCurrentDirectory`・`GetWindowsDirectory`・
//! `GetSystemWindowsDirectory`・`GetSystemDirectory`・`GetSystemWow64DirectoryA`・`GetTempPath` の A 版と W 版)。
//!
//! 大きさと長さは文字の形の単位で数える。名前と終わりの 0 が収まれば書いて名前の長さを返し、収まらなければ何も
//! 書かずに終わりの 0 を含めた長さを返す (guest/curdir.golden・guest/windir.golden・guest/volinfo.golden・
//! guest/wideenv.golden)。最後のエラーは変えない。
//!
//! `GetTempPathW` は入れ物の全体を書く (guest/temppathw.golden): 名前の後ろを 0 で埋め、収まらなければ全てを 0 にするか、
//! 終わりの区切りだけが収まらない名前を区切り無しで書く ([`temp_answer`])。

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::counts::{Cells, Grown, Room};
use sake_kernel32_core::environ::Environment;
use sake_kernel32_core::files::fullpath::{Full, fold};
use sake_kernel32_core::files::names::NamePage;
use sake_kernel32_core::memory::regions::Region;
use sake_num::host_len;
use sake_text::Wtf8;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::path::{BACKSLASH, PathError, current_name, current_units, decode, encode_units, terminated};

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// Windows のディレクトリの名前 (`C:\\Windows`、CI の Windows 実機と同じ、guest/windir.golden)。
pub const WINDOWS: &str = "Windows";
/// Windows のディレクトリの下の 32 ビットのシステムのディレクトリの名前 (guest/wow64dir.golden)。
pub const SYSTEM_WOW64: &str = "SysWOW64";
/// Windows のディレクトリの下のシステムのディレクトリの名前 (32 ビットのプロセスの `GetSystemDirectoryA` も
/// `C:\Windows\system32` を返す。guest/windir.golden の sys.*)。
const SYSTEM: &str = "system32";

/// GetTempPathA が順に読む環境変数 (Windows 実機 guest/temppath.golden: TMP、無ければ TEMP、無ければ USERPROFILE)。
const TEMP_VARIABLES: [&[u8]; 3] = [b"TMP", b"TEMP", b"USERPROFILE"];

/// GetTempPathW が一度に書くバイト数 (環境変数の名前の上限 32767 単位より長い)。
const ZEROED: usize = 0x1_0000;

/// 関数の触る所。
pub trait Directories {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;
    /// 現在のディレクトリ。
    fn current_dir(&self) -> &HostPath;
    /// プロセスの環境変数。
    fn environment(&self) -> &Environment;
}

/// 名前を書く入れ物 (関数ごとに引数の順が違う: GetCurrentDirectoryA は大きさが先、GetWindowsDirectoryA は
/// 入れ物が先。名前のある欄で取り違えを防ぐ)。
#[derive(Clone, Copy, Debug)]
pub struct Out {
    /// 入れ物の番地。
    pub buffer: Va,
    /// 入れ物の大きさ (名前の文字の形の単位)。
    pub size: u32,
}

/// 長さ `length` の名前を大きさ `size` の入れ物へ書くか、返す値。
///
/// # 契約
/// - 後: 名前と終わりの 0 が収まれば (書く, 名前の長さ)、収まらなければ (書かない, 終わりの 0 を含めた長さ) @test(sake::guests windir::the_default_host_matches_windows) @kani(directory_name_answer)
const fn directory_answer(length: u32, size: u32) -> (bool, u32) {
    if length >= size { (false, length.saturating_add(1)) } else { (true, length) }
}

/// NULL の入れ物に 0 でない大きさを渡していれば拒む。
fn refuse_null(out: Out) -> Result<(), Halt> {
    if out.buffer.get() == 0 && out.size != 0 {
        return Err(Halt::Refused(Kernel32Case::NullBufferNonzeroSize.into()));
    }
    Ok(())
}

/// 長さ `length` 文字の名前を `out` へ書く。`text` は名前と終わりの 0 のバイト。
///
/// # 契約
/// - 拒む: NULL の入れ物と 0 でない大きさ。書けなければ例外
/// - 後: 名前と終わりの 0 が収まれば書いて名前の長さを返す。収まらなければ (NULL と大きさ 0 も) 何も書かずに終わりの 0 を含めた長さを返す。どちらも最後のエラーは変えない @test(sake::guests curdir::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows) @test(sake::guests wideenv::the_default_host_matches_windows)
///
/// # Errors
/// 上の拒むものと書けない入れ物。
pub fn write_name(mut guest: Guest<'_>, out: Out, length: usize, text: &[u8]) -> Result<Answer, Halt> {
    refuse_null(out)?;
    let length = u32::try_from(length).map_err(|_| broken("ディレクトリの名前の長さ"))?;
    let (writes, returned) = directory_answer(length, out.size);
    if writes {
        guest.write(out.buffer, text)?;
    }
    Ok(Answer::new(returned))
}

/// 起こらないはずの状態。
const fn broken(message: &'static str) -> Halt {
    Halt::Broken(sake_core::end::Broken::State(message))
}

/// 名前をバイトや文字にできなかった理由。
fn refused(error: PathError) -> Halt {
    match error {
        PathError::Unsupported(case) => Halt::Refused(case.into()),
        PathError::Guest(_) => broken("名前を変換するだけの関数の、ゲストへ返すエラー"),
    }
}

/// UTF-16 の名前 `units` を UTF-16 で書く。
fn write_units(guest: Guest<'_>, out: Out, units: &[u16]) -> Result<Answer, Halt> {
    write_name(guest, out, units.len(), &terminated(units))
}

/// ANSI のバイトの名前 `name` を書く。
fn write_bytes(guest: Guest<'_>, out: Out, name: &[u8]) -> Result<Answer, Halt> {
    write_name(guest, out, name.len(), &[name, &[0]].concat())
}

/// C: の根からの部分 `parts` の名前の単位。
fn under_root(parts: &[&str]) -> Vec<u16> {
    current_units(&HostPath::new(parts.iter().map(|part| Wtf8::from(*part)).collect()))
}

/// `parts` のシステムのディレクトリの名前を ANSI のバイトで書く。
fn system_a(state: &mut dyn Directories, parts: &[&str], out: Out) -> Result<Answer, Halt> {
    let name = encode_units(&under_root(parts), state.code_page()).map_err(refused)?;
    write_bytes(state.guest(), out, &name)
}

/// `parts` のシステムのディレクトリの名前を UTF-16 で書く。
fn system_w(state: &mut dyn Directories, parts: &[&str], out: Out) -> Result<Answer, Halt> {
    write_units(state.guest(), out, &under_root(parts))
}

/// `GetCurrentDirectoryA(size, buffer)`: 現在のディレクトリの名前を書く (guest/curdir.golden の get.*)。
///
/// # Errors
/// [`write_name`] と [`current_name`] の拒むもの。
pub fn get_current_directory_a(state: &mut dyn Directories, (size, buffer): (DataLength, Va)) -> Result<Answer, Halt> {
    let name = current_name(state.current_dir(), state.code_page()).map_err(refused)?;
    write_bytes(state.guest(), Out { buffer, size: size.0 }, &name)
}

/// `GetCurrentDirectoryW(size, buffer)`: [`get_current_directory_a`] の UTF-16 版 (guest/wideenv.golden の dir.*)。
///
/// # Errors
/// [`write_name`] の拒むもの。
pub fn get_current_directory_w(state: &mut dyn Directories, (size, buffer): (DataLength, Va)) -> Result<Answer, Halt> {
    let name = current_units(state.current_dir());
    write_units(state.guest(), Out { buffer, size: size.0 }, &name)
}

/// `GetWindowsDirectoryA(buffer, size)` と `GetSystemWindowsDirectoryA`: `C:\Windows` を書く
/// (sake の機械は利用者ごとの Windows のディレクトリを持たない)。
///
/// # Errors
/// [`write_name`] の拒むもの。
pub fn get_windows_directory_a(state: &mut dyn Directories, (buffer, size): (Va, DataLength)) -> Result<Answer, Halt> {
    system_a(state, &[WINDOWS], Out { buffer, size: size.0 })
}

/// [`get_windows_directory_a`] の UTF-16 版。
///
/// # Errors
/// [`write_name`] の拒むもの。
pub fn get_windows_directory_w(state: &mut dyn Directories, (buffer, size): (Va, DataLength)) -> Result<Answer, Halt> {
    system_w(state, &[WINDOWS], Out { buffer, size: size.0 })
}

/// `GetSystemDirectoryA(buffer, size)`: `C:\Windows\system32` を書く。
///
/// # Errors
/// [`write_name`] の拒むもの。
pub fn get_system_directory_a(state: &mut dyn Directories, (buffer, size): (Va, DataLength)) -> Result<Answer, Halt> {
    system_a(state, &[WINDOWS, SYSTEM], Out { buffer, size: size.0 })
}

/// [`get_system_directory_a`] の UTF-16 版。
///
/// # Errors
/// [`write_name`] の拒むもの。
pub fn get_system_directory_w(state: &mut dyn Directories, (buffer, size): (Va, DataLength)) -> Result<Answer, Halt> {
    system_w(state, &[WINDOWS, SYSTEM], Out { buffer, size: size.0 })
}

/// `GetSystemWow64DirectoryA(buffer, size)`: `C:\Windows\SysWOW64` を書く。
///
/// # Errors
/// [`write_name`] の拒むもの。
pub fn get_system_wow64_directory_a(state: &mut dyn Directories, (buffer, size): (Va, DataLength)) -> Result<Answer, Halt> {
    system_a(state, &[WINDOWS, SYSTEM_WOW64], Out { buffer, size: size.0 })
}

/// [`get_system_wow64_directory_a`] の UTF-16 版。
///
/// # Errors
/// [`write_name`] の拒むもの。
pub fn get_system_wow64_directory_w(state: &mut dyn Directories, (buffer, size): (Va, DataLength)) -> Result<Answer, Halt> {
    system_w(state, &[WINDOWS, SYSTEM_WOW64], Out { buffer, size: size.0 })
}

/// 一時のディレクトリの名前の元。
struct TempName {
    /// 環境変数の値の単位。変数が無ければ `full` と同じ。
    raw: Vec<u16>,
    /// 値の完全な名前 (区切りを `\\` にし、名前の書いたドライブの文字を保つ。終わりの区切りは足さない)。
    full: Vec<u16>,
}

/// 一時のディレクトリの名前の元を探す。
///
/// # 契約
/// - 拒む: 空の値、完全な名前にできない値
/// - 後: TMP・TEMP・USERPROFILE の順に最初にある変数の値とその完全な名前、どれも無ければ Windows のディレクトリの名前。存在しないディレクトリでもそのまま (guest/temppath.golden) @test(sake::guests temppath::the_default_host_matches_windows) @test(sake::guests temppathw::the_default_host_matches_windows)
fn temp_name(state: &dyn Directories) -> Result<TempName, Halt> {
    let code_page = state.code_page();
    let mut found = None;
    for name in TEMP_VARIABLES {
        found = state.environment().value(name, code_page).map_err(broken)?;
        if found.is_some() {
            break;
        }
    }
    let Some(value) = found else {
        let full = under_root(&[WINDOWS]);
        return Ok(TempName { raw: full.clone(), full });
    };
    if value.is_empty() {
        return Err(Halt::Refused(Kernel32Case::TempPathEmptyValue.into()));
    }
    let raw = decode(&value, NamePage::ansi(code_page)).map_err(refused)?;
    let Some(Full { bytes: full, .. }) = fold(&raw, &current_units(state.current_dir())) else {
        return Err(Halt::Refused(Kernel32Case::TempPathInvalidName.into()));
    };
    Ok(TempName { raw, full })
}

/// `GetTempPathA(size, buffer)`: 一時のディレクトリの完全な名前を、区切りで終わらせて書く (guest/temppath.golden)。
///
/// # Errors
/// [`write_name`] の拒むもの、空の値と完全な名前にできない値。
pub fn get_temp_path_a(state: &mut dyn Directories, (size, buffer): (DataLength, Va)) -> Result<Answer, Halt> {
    let mut units = temp_name(state)?.full;
    if units.last() != Some(&BACKSLASH) {
        units.push(BACKSLASH);
    }
    let name = encode_units(&units, state.code_page()).map_err(refused)?;
    write_bytes(state.guest(), Out { buffer, size: size.0 }, &name)
}

/// 名前の長さと、`\\` で終わるか。
#[derive(Clone, Copy)]
struct Shape {
    /// 単位の数。
    len: u32,
    /// `\\` で終わる。
    closed: bool,
}

impl Shape {
    /// 名前 `units` の形。
    ///
    /// # 契約
    /// - 拒む: 長さが 32 ビットを超える名前
    /// - 後: 単位の数と、最後の単位が `\\` か @test(sake::guests temppathw::the_default_host_matches_windows)
    fn of(units: &[u16]) -> Result<Shape, Halt> {
        Ok(Shape { len: u32::try_from(units.len()).map_err(|_| broken("一時のディレクトリの名前の長さ"))?, closed: units.last() == Some(&BACKSLASH) })
    }

    /// 終わりの区切りを足した長さ。
    ///
    /// # 契約
    /// - 後: 区切りで終わればその長さ、他は 1 を足した長さ @kani(temp_path_answers)
    const fn ended(self) -> u32 {
        if self.closed { self.len } else { self.len.saturating_add(1) }
    }
}

/// GetTempPathW が入れ物に書くもの (後ろは全て 0)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum TempText {
    /// 区切りで終わる名前。
    Ended,
    /// 終わりの区切りを足していない完全な名前。
    Bare,
    /// 何も (全て 0)。
    Zeros,
}

/// 値の形が `raw`、完全な名前の形が `full` のとき、大きさ `size` 単位の入れ物に書くものと返す値。
///
/// # 契約
/// - 拒む: 値は収まるが完全な名前が収まらなければ `None` (値より長くなる相対の名前。測っていない)
/// - 後: 値が終わりの 0 と一緒に収まらなければ全て 0 と、値に区切りを足して 0 を含めた長さ。収まれば、区切りで終わる名前も収まるなら書いてその長さ、完全な名前だけが収まるならそれと、区切りと 0 を含めた長さ @kani(temp_path_answers) @test(sake::guests temppathw::the_default_host_matches_windows)
const fn temp_answer(raw: Shape, full: Shape, size: u32) -> Option<(TempText, u32)> {
    if raw.len >= size {
        return Some((TempText::Zeros, raw.ended().saturating_add(1)));
    }
    if full.ended() < size {
        Some((TempText::Ended, full.ended()))
    } else if full.len < size {
        Some((TempText::Bare, full.ended().saturating_add(1)))
    } else {
        None
    }
}

/// `GetTempPathW(size, buffer)`: [`temp_answer`] の名前を書き、入れ物の残りを 0 で埋める (guest/temppathw.golden)。
///
/// # Errors
/// NULL の入れ物と 0 でない大きさ、測っていない形、書けない入れ物。
pub fn get_temp_path_w(state: &mut dyn Directories, (size, buffer): (DataLength, Va)) -> Result<Answer, Halt> {
    refuse_null(Out { buffer, size: size.0 })?;
    let TempName { raw, mut full } = temp_name(state)?;
    let (text, returned) = temp_answer(Shape::of(&raw)?, Shape::of(&full)?, size.0).ok_or_else(|| Halt::Refused(Kernel32Case::TempPathGrows.into()))?;
    match text {
        TempText::Zeros => full.clear(),
        TempText::Ended if full.last() != Some(&BACKSLASH) => full.push(BACKSLASH),
        TempText::Ended | TempText::Bare => {}
    }
    if size.0 != 0 {
        let mut bytes: Vec<u8> = full.iter().flat_map(|unit| unit.to_le_bytes()).collect();
        // 名前の後の 0 は区切って書く: 大きさはゲストの渡す値で、メモリの終わりより先まで求められても、書けない所で止まる。
        let whole = Cells { count: host_len(size.0), width: 2 }.bytes();
        bytes.resize(whole.min(ZEROED), 0);
        let mut written = 0_usize;
        let mut guest = state.guest();
        while written < whole {
            let at = u32::try_from(written).ok().and_then(|written| (Region { base: buffer.get(), len: written }).end()).ok_or_else(|| broken("書ける所の終わり"))?;
            guest.write(Va::new(at), &bytes)?;
            written = Grown { len: written, more: bytes.len() }.total();
            bytes = vec![0; Room { capacity: whole, used: written }.left().min(ZEROED)];
        }
    }
    Ok(Answer::new(returned))
}
