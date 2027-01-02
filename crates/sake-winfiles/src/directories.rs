//! ディレクトリの名前を読む関数 (kernel32 の `GetCurrentDirectory`・`GetWindowsDirectory`・
//! `GetSystemWindowsDirectory`・`GetSystemDirectory`・`GetSystemWow64DirectoryA`・`GetTempPath` の A 版と W 版)。
//!
//! 大きさと長さは文字の形の単位で数える。名前と終わりの 0 が収まれば書いて名前の長さを返し、収まらなければ何も
//! 書かずに終わりの 0 を含めた長さを返す (guest/curdir.golden・guest/windir.golden・guest/volinfo.golden・
//! guest/wideenv.golden)。最後のエラーは変えない。

pub mod sole;

use sake_host::HostPath;
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::environ::Environment;
use sake_kernel32_core::files::names::NamePage;
use sake_text::Wtf8;
use sake_winapi::args::DataLength;
use sake_winapi::guest::{Guest, Short, Va};
use sake_winapi::step::{Answer, Halt};

use crate::path::{PathError, current_name, current_units, encode_units, terminated};

#[cfg(kani)]
mod proofs;
mod fullnames;
mod temp;
#[cfg(test)]
mod tests;

pub use self::fullnames::{full_name, full_units, get_full_path_name_a, get_full_path_name_w};
pub use self::temp::{get_temp_path_a, get_temp_path_w, get_temp_path2_a, get_temp_path2_w};

/// Windows のディレクトリの名前 (`C:\\Windows`、CI の Windows 実機と同じ、guest/windir.golden)。
pub const WINDOWS: &str = "Windows";
/// Windows のディレクトリの下の 32 ビットのシステムのディレクトリの名前 (guest/wow64dir.golden)。
pub const SYSTEM_WOW64: &str = "SysWOW64";
/// Windows のディレクトリの下のシステムのディレクトリの名前 (32 ビットのプロセスの `GetSystemDirectoryA` も
/// `C:\Windows\system32` を返す。guest/windir.golden の sys.*)。
const SYSTEM: &str = "system32";

/// 関数の触る所。
pub trait Directories {
    /// 呼んだプログラムのメモリ。
    fn guest(&mut self) -> Guest<'_>;
    /// 0 で終わる ANSI の道筋の名前を読む。`limit` バイトの中に 0 が無ければ `None`。
    ///
    /// # Errors
    /// 終端か上限までに読めない番地があればその失敗。
    fn ansi_path_name(&mut self, name: Va, limit: usize) -> Result<Option<Short<u8>>, Halt> {
        self.guest().short_c_string(name, limit)
    }
    /// 既定の ANSI コードページ。
    fn code_page(&self) -> CodePage;
    /// 現在のディレクトリ。
    fn current_dir(&self) -> &HostPath;
    /// 名前のバイトを読むコードページと文字の形 (`SetFileApisToOEM` で変わる)。
    fn name_page(&self) -> NamePage;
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
