//! `SymLoadModule64` と `SymGetModuleInfo64`。動きは guest/dbgmodinfo.golden。

#[cfg(test)]
mod tests;

use sake_num::{Absent, OrAbsent};
use sake_winapi::args::{Capacity, Handle};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt};

use crate::cases::ImagehlpCase;
use crate::image::Loaded;
use crate::symbols::{Debugging, Invaded, Located, guest, locate, own};

/// IMAGEHLP_MODULE64 の大きさと、MachineType の無い古い版の大きさ。
const SIZE: u32 = 1680;
const OLD_SIZE: u32 = 1672;
/// ERROR_NO_MORE_FILES。
const NO_MORE_FILES: WinError = WinError::code::<18>();
/// SymExport。
const SYMBOLS_FROM_EXPORTS: u32 = 4;
/// ModuleName と名前の欄の長さ。
const MODULE_NAME: usize = 32;
const PATH_NAME: usize = 256;

/// パスの末尾のファイル名。
fn file_name(path: &[u8]) -> &[u8] {
    path.rsplit(|&byte| byte == b'\\' || byte == b'/').next().absent(Absent::NotFound, path)
}

/// `SymLoadModule64(プロセス, ファイル, 像の名前, モジュールの名前, 基底, 大きさ)`: 読み込んだ像をモジュールに加える。
///
/// モジュールの名前と大きさは、像から決まるので使わない (guest/dbgmodinfo.golden の named)。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、ファイルのハンドル、像の名前なし、像の基底でない番地の在るファイル、像と違う名前
/// - 後: 加えれば基底、既にあれば 0 で最後のエラー 0。始めていなければ ERROR_INVALID_HANDLE、無いファイルは ERROR_NO_MORE_FILES
///   @test(sake::guests dbgmodinfo::the_default_host_matches_windows) @test(a_module_is_added_once)
///
/// # Errors
///
/// 上の拒むもの。
pub fn sym_load_module64<D: Debugging>(mut state: D, (process, file, image, _, base, _): (Handle, Handle, Va, Va, LargeInteger, Capacity)) -> Result<Answer, Halt> {
    let process = own(process)?;
    if !state.sessions().opened.contains_key(&process) {
        return Ok(Answer::wide(Some(WinError::INVALID_HANDLE), 0));
    }
    if file.0 != 0 || image.get() == 0 {
        return Err(Halt::Refused(ImagehlpCase::LoadedModuleBase.into()));
    }
    let path = guest(&mut state).c_string(image, PATH_NAME)?.ok_or(Halt::Refused(ImagehlpCase::LoadedModuleName.into()))?;
    let at = u32::try_from(base.0).map_err(|_| Halt::Refused(ImagehlpCase::LoadedModuleBase.into()))?;
    let Some(loaded) = state.module_path(at).filter(|_| state.base_at(at) == Some(at)) else {
        if state.file_exists(&path)? {
            return Err(Halt::Refused(ImagehlpCase::LoadedModuleBase.into()));
        }
        return Ok(Answer::wide(Some(NO_MORE_FILES), 0));
    };
    if !file_name(&path).eq_ignore_ascii_case(file_name(&loaded)) {
        return Err(Halt::Refused(ImagehlpCase::LoadedModuleName.into()));
    }
    let Some(session) = state.sessions().opened.get_mut(&process) else { return Ok(Answer::wide(Some(WinError::INVALID_HANDLE), 0)) };
    if session.invaded == Invaded::Loaded || session.added.contains_key(&at) {
        return Ok(Answer::wide(Some(WinError::SUCCESS), 0));
    }
    session.added.insert(at, path);
    Ok(Answer::wide(Some(WinError::SUCCESS), base.0))
}

/// IMAGEHLP_MODULE64 の中身を作る値。
struct Module<'a> {
    base: u32,
    image_size: u32,
    time: u32,
    checksum: u32,
    symbols: u32,
    machine: u32,
    path: &'a [u8],
}

/// `size` バイトの IMAGEHLP_MODULE64 (SizeOfStruct を除く)。
fn record(module: &Module<'_>, size: u32) -> Vec<u8> {
    let mut bytes = vec![0_u8; sake_num::host_len(size.min(SIZE))];
    let mut put = |at: usize, value: &[u8]| {
        if let Some(slot) = bytes.get_mut(at..at.saturating_add(value.len())) {
            slot.copy_from_slice(value);
        }
    };
    put(8, &u64::from(module.base).to_le_bytes());
    for (at, value) in [(16, module.image_size), (20, module.time), (24, module.checksum), (28, module.symbols), (32, SYMBOLS_FROM_EXPORTS), (1672, module.machine)] {
        put(at, &value.to_le_bytes());
    }
    let name = file_name(module.path);
    let stem = name.iter().rposition(|&byte| byte == b'.').and_then(|dot| name.get(..dot)).absent(Absent::NotFound, name);
    put(36, stem.get(..stem.len().min(MODULE_NAME - 1)).absent(Absent::PastEnd, &[]));
    put(68, module.path);
    put(324, module.path);
    bytes
}

/// 像の見出しと export から [`Module`] を作る。シンボルのファイルを持つ像は断る。
fn describe<'a>(state: &mut impl Debugging, base: u32, search: &[u16], path: &'a [u8]) -> Result<Module<'a>, Halt> {
    let image = Loaded::at(&mut guest(state), base)?;
    crate::addresses::exports_only(state, image, sake_text::Wtf8::from_units(search).as_bytes())?;
    let mut memory = guest(state);
    if image.pdb(&mut memory)?.is_some() {
        return Err(Halt::Refused(ImagehlpCase::CodeViewModule.into()));
    }
    let symbols = sake_num::len32(image.exports(&mut memory)?.len()).ok_or(Halt::Refused(ImagehlpCase::UnnamedExports.into()))?;
    let (machine, time, checksum) = image.stamp(&mut memory)?;
    Ok(Module { base, image_size: image.size, time, checksum, symbols, machine, path })
}

/// `SymGetModuleInfo64(プロセス, 番地, IMAGEHLP_MODULE64)`: 番地を含むモジュールの像の情報。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、互換層の DLL の番地、1672 と 1680 以上と 0 と 576 の他の大きさ、シンボルのファイルか CodeView の記録を持つ像
/// - 後: 始めていなければ ERROR_INVALID_HANDLE、大きさ 0 と 576 は ERROR_INVALID_PARAMETER、モジュールに無ければ ERROR_MOD_NOT_FOUND で FALSE。あれば欄を書いて TRUE
///   @test(sake::guests dbgmodinfo::the_default_host_matches_windows) @test(the_record_holds_the_module)
///
/// # Errors
///
/// 上の拒むものと、触れない番地。
pub fn sym_get_module_info64<D: Debugging>(mut state: D, (process, address, info): (Handle, LargeInteger, Va)) -> Result<Answer, Halt> {
    let located = locate(&mut state, process, address)?;
    if matches!(located, Located::Unopened) {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let [size] = guest(&mut state).words(info)?;
    if size == 0 || size == 576 {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    if size != OLD_SIZE && size < SIZE {
        return Err(Halt::Refused(ImagehlpCase::ModuleInfoSize.into()));
    }
    let Located::Module { base, search, .. } = located else { return Ok(Answer::fail(WinError::MOD_NOT_FOUND, 0)) };
    let given = state.sessions().opened.get(&own(process)?).and_then(|session| session.added.get(&base).cloned());
    let path = match given {
        Some(path) => path,
        None => state.module_path(base).ok_or(Halt::Refused(ImagehlpCase::LoadedModuleName.into()))?,
    };
    if path.len() >= PATH_NAME {
        return Err(Halt::Refused(ImagehlpCase::LoadedModuleName.into()));
    }
    let bytes = record(&describe(&mut state, base, &search, &path)?, size);
    let after = bytes.get(4..).absent(Absent::PastEnd, &[]);
    guest(&mut state).write(info.wrapping_add(4), after)?;
    Ok(Answer::fail(WinError::SUCCESS, 1))
}
