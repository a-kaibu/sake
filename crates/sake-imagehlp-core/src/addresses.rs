//! 番地からの問い: SymFromAddr、SymGetSymFromAddr64、SymGetLineFromAddr64、SymFunctionTableAccess64。動きは guest/dbgaddr.golden。

mod symbol64;
#[cfg(test)]
pub(crate) mod tests;

pub use symbol64::sym_get_sym_from_addr64;

use sake_num::{Absent, OrAbsent, host_len, len32};
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::LargeInteger;
use sake_winapi::step::{Answer, Halt};
use sake_winapi::word::Word;

use crate::cases::ImagehlpCase;
use crate::image::{Directory, Export, Loaded};
use crate::symbols::{Debugging, Located, guest, locate};

/// SYMBOL_INFO の大きさ。名前は 84 バイト目から。
const SYMBOL_SIZE: u32 = 88;
/// SYMFLAG_EXPORT。
const FLAG_EXPORT: u32 = 0x200;
/// SymTagPublicSymbol。
const PUBLIC_SYMBOL: u32 = 10;

/// 番地を含むシンボルと、次のシンボルまでの大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Nearest {
    export: Export,
    size: u32,
}

/// 位置が `rva` 以下で一番大きいシンボル。同じ位置なら名前の表の先のもの。大きさは次の位置のシンボルまで (最後は 0)。
fn nearest(exports: &[Export], rva: u32) -> Option<Nearest> {
    let mut found: Option<Export> = None;
    let mut next = None;
    for &export in exports {
        if export.rva > rva {
            if next.is_none_or(|nearer| export.rva < nearer) {
                next = Some(export.rva);
            }
        } else if found.is_none_or(|best| export.rva > best.rva) {
            found = Some(export);
        }
    }
    let export = found?;
    let size = next.map(|next| next.wrapping_sub(export.rva)).absent(Absent::NotFound, 0);
    Some(Nearest { export, size })
}

/// 像にシンボルのファイルがあれば断る。export だけからは、その答えを作れない。
pub(crate) fn exports_only(state: &mut impl Debugging, image: Loaded, search: &[u8]) -> Result<(), Halt> {
    let mut memory = guest(state);
    if image.coff_symbols(&mut memory)? != 0 {
        return Err(Halt::Refused(ImagehlpCase::CoffSymbols.into()));
    }
    let Some(pdb) = image.pdb(&mut memory)? else { return Ok(()) };
    if state.symbol_file(image.place(0).get(), &pdb, search)? {
        return Err(Halt::Refused(ImagehlpCase::SymbolFile.into()));
    }
    Ok(())
}

/// 番地のある像と、像の中の位置。
#[derive(Clone, Copy)]
struct Place {
    image: Loaded,
    rva: u32,
}

/// 番地のモジュール。無ければ失敗のエラー。
fn module(state: &mut impl Debugging, process: Handle, address: LargeInteger) -> Result<Result<Place, WinError>, Halt> {
    let (at, base, search) = match locate(state, process, address)? {
        Located::Unopened => return Ok(Err(WinError::INVALID_HANDLE)),
        Located::Nowhere => return Ok(Err(WinError::MOD_NOT_FOUND)),
        Located::Module { at, base, search } => {
            // ファイル名の形 (WTF-8) にして、シンボルのファイルを探す。
            (at, base, sake_text::Wtf8::from_units(&search).as_bytes().to_vec())
        }
    };
    let image = Loaded::at(&mut guest(state), base)?;
    exports_only(state, image, &search)?;
    Ok(Ok(Place { image, rva: at.wrapping_sub(base) }))
}

/// 番地を含むシンボル。
struct Found {
    /// シンボルの番地。
    at: u32,
    /// 次のシンボルまでの大きさ (最後は 0)。
    size: u32,
    /// export の表の順の番号。
    index: u32,
    name: Vec<u8>,
}

/// 番地の前の一番近い export。`displacement` が NULL でなければ番地とのずれ (シンボルが無ければ 0) を書く。
fn found(state: &mut impl Debugging, process: Handle, address: LargeInteger, displacement: Va) -> Result<Result<Found, WinError>, Halt> {
    let Place { image, rva } = match module(state, process, address)? {
        Ok(place) => place,
        Err(error) => return Ok(Err(error)),
    };
    let undecorates = state.sessions().undecorates();
    let mut memory = guest(state);
    let exports = image.exports(&mut memory)?;
    let nearest = nearest(&exports, rva);
    if displacement.get() != 0 {
        let from = nearest.map(|found| rva.wrapping_sub(found.export.rva)).absent(Absent::NotFound, 0);
        memory.write(displacement, &u64::from(from).to_le_bytes())?;
    }
    let Some(Nearest { export, size }) = nearest else { return Ok(Err(WinError::INVALID_ADDRESS)) };
    let name = image.name(&mut memory, export.name)?;
    if undecorates && name.first().is_some_and(|first| matches!(first, b'?' | b'_' | b'@')) {
        return Err(Halt::Refused(ImagehlpCase::DecoratedExport.into()));
    }
    Ok(Ok(Found { at: image.place(export.rva).get(), size, index: export.index, name }))
}

/// `SymFromAddr(プロセス, 番地, ずれ, SYMBOL_INFO)`: 番地の前の一番近い export のシンボル。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、互換層の DLL の番地、シンボルのファイルのある像、名前の無い export、飾られた名前を戻す指定の下の飾られた名前、名前を受ける長さ 0
/// - 後: SizeOfStruct が 88 でなければ ERROR_INVALID_PARAMETER、像に無ければ ERROR_MOD_NOT_FOUND、前にシンボルが無ければ ずれ 0 で ERROR_INVALID_ADDRESS
///   @test(sake::guests dbgaddr::the_default_host_matches_windows) @test(the_symbol_is_the_last_export_before_the_address)
///
/// # Errors
///
/// 上の拒むものと、触れない番地。
pub fn sym_from_addr<D: Debugging>(mut state: D, (process, address, displacement, symbol): (Handle, LargeInteger, Va, Va)) -> Result<Answer, Halt> {
    let [size] = guest(&mut state).words(symbol)?;
    if size != SYMBOL_SIZE {
        return Ok(Answer::fail(WinError::INVALID_PARAMETER, 0));
    }
    let Found { at, size, index, name } = match found(&mut state, process, address, displacement)? {
        Ok(found) => found,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    let mut memory = guest(&mut state);
    let [room] = memory.words(symbol.wrapping_add(80))?;
    if room == 0 {
        return Err(Halt::Refused(ImagehlpCase::EmptyNameBuffer.into()));
    }
    let room = host_len(room);
    let given = name.len().min(room);
    let written = len32(given).ok_or(Halt::Refused(ImagehlpCase::LongExportName.into()))?;
    let fields = [
        0,
        0,
        0,
        0,
        0,
        index,
        size,
        0,
        0,
        FLAG_EXPORT,
        0,
        0,
        0,
        at,
        0,
        0,
        0,
        PUBLIC_SYMBOL,
        written,
    ];
    memory.write_words(symbol.wrapping_add(4), &fields)?;
    memory.write(symbol.wrapping_add(84), name.get(..given).absent(Absent::PastEnd, &[]))?;
    if name.len() < room {
        memory.write(symbol.wrapping_add(84).wrapping_add(written), &[0])?;
    }
    Ok(Answer::fail(WinError::SUCCESS, 1))
}

/// `SymGetLineFromAddr64(プロセス, 番地, ずれ, 行)`。行の情報はシンボルのファイルにしか無い。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、互換層の DLL の番地、シンボルのファイルのある像
/// - 後: 何も書かず FALSE。始めていなければ ERROR_INVALID_HANDLE、像に無ければ ERROR_MOD_NOT_FOUND、あれば ERROR_INVALID_ADDRESS
///   @test(sake::guests dbgaddr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むもの。
pub fn sym_get_line_from_addr<D: Debugging>(mut state: D, (process, address, _, _): (Handle, LargeInteger, Va, Va)) -> Result<Answer, Halt> {
    Ok(match module(&mut state, process, address)? {
        Ok(_) => Answer::fail(WinError::INVALID_ADDRESS, 0),
        Err(error) => Answer::fail(error, 0),
    })
}

/// 番地の順に並んだ `.pdata` の、位置 `rva` を含む関数のレコード。
pub(crate) fn runtime_function(memory: &mut Guest<'_>, image: Loaded, rva: u32) -> Result<Option<[u8; 12]>, Halt> {
    let (table, size) = image.directory(memory, Directory::Exception)?;
    let (mut low, mut high) = (0_u32, size / 12);
    while low < high {
        let middle = low.midpoint(high);
        let record: [u8; 12] = memory.read(image.place(table).wrapping_add(middle.wrapping_mul(12)))?;
        let [b0, b1, b2, b3, e0, e1, e2, e3, ..] = record;
        if rva < u32::from_le_bytes([b0, b1, b2, b3]) {
            high = middle;
        } else if rva >= u32::from_le_bytes([e0, e1, e2, e3]) {
            low = middle.wrapping_add(1);
        } else {
            return Ok(Some(record));
        }
    }
    Ok(None)
}

/// dbghelp の記録の置き場。初めの一度だけ取る。
fn room(state: &mut impl Debugging) -> Result<u32, Halt> {
    if let Some(at) = state.sessions().record {
        return Ok(at);
    }
    let at = state.memory().take(12, false)?.ok_or(Halt::Refused(ImagehlpCase::NoRoomForRecord.into()))?;
    state.sessions().record = Some(at);
    Ok(at)
}

/// `SymFunctionTableAccess64(プロセス, 番地)`: x64 は番地の関数の RUNTIME_FUNCTION。32 ビットの FPO の記録はシンボルのファイルにしか無い。
///
/// # 契約
/// - 拒む: 現在のプロセスの他のハンドル、互換層の DLL の番地、シンボルのファイルのある像
/// - 後: 始めていなければ NULL で ERROR_INVALID_HANDLE、記録が無ければ NULL で ERROR_INVALID_ADDRESS、あれば最後のエラーは 0
///   @test(sake::guests dbgaddr::the_default_host_matches_windows)
///
/// # Errors
///
/// 上の拒むものと、触れない番地。
pub fn sym_function_table_access<D: Debugging>(mut state: D, (process, address): (Handle, LargeInteger)) -> Result<Answer, Halt> {
    let missing = Answer::fail(WinError::INVALID_ADDRESS, 0);
    let Place { image, rva } = match module(&mut state, process, address)? {
        Ok(place) => place,
        Err(WinError::INVALID_HANDLE) => return Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
        Err(_) => return Ok(missing),
    };
    if state.word() == Word::Narrow {
        return Ok(missing);
    }
    let found = runtime_function(&mut guest(&mut state), image, rva)?;
    Ok(match found {
        Some(record) => {
            let at = room(&mut state)?;
            guest(&mut state).write(Va::new(at), &record)?;
            Answer::fail(WinError::SUCCESS, at)
        }
        None => missing,
    })
}
