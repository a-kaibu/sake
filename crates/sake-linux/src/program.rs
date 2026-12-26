//! 実行ファイルと、その PT_INTERP の指す動的リンカを読む。

use sake_files::{Files, LastLink, Path, store::Store};

use crate::abi::Abi;
use crate::elf::{self, ElfError, Program};

/// 読めないプログラム。
#[derive(Debug)]
pub(crate) enum Unreadable {
    /// 実行ファイル。
    Program(ElfError),
    /// 動的リンカを開けないか読めない。
    Open(sake_files::Failure),
    /// 動的リンカの中身。
    Interpreter(ElfError),
}

/// 実行ファイルの内容 `code` と、その指す動的リンカを読む。動的リンカの PT_INTERP は見ない。
///
/// # 契約
/// - 拒む: どちらかを読めなければ、どちらが何で読めないか @test(dynamic_programs_start_like_linux)
/// - 後: 実行ファイルと、PT_INTERP があれば動的リンカ @test(dynamic_programs_start_like_linux)
/// - 変える: files
/// - 失敗: 変えうる files — 読んだ時刻だけ
pub(crate) fn read<S: Store>(files: &mut Files<S>, code: &[u8], abi: Abi) -> Result<Program, Unreadable> {
    let main = elf::parse(code, abi).map_err(Unreadable::Program)?;
    let interpreter = match &main.interpreter {
        None => None,
        Some(name) => {
            let found = files.executable(Path::here(name), LastLink::Follow).map_err(Unreadable::Open)?;
            let code = files.code(&found).map_err(Unreadable::Open)?;
            Some(elf::parse(&code, abi).map_err(Unreadable::Interpreter)?)
        }
    };
    Ok(Program { main, interpreter })
}
