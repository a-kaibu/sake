//! 実行ファイルと、その PT_INTERP の指す動的リンカを読む。

use sake_files::{Files, LastLink, Path, store::Store};
use sake_files::Program as Reference;

use crate::abi::Abi;
use crate::elf::{self, ElfError, Program};

/// 対応づけに覚えた、写すファイルの番号。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sources {
    /// 実行ファイル。
    pub main: Option<u32>,
    /// 動的リンカ。
    pub interpreter: Option<u32>,
}

/// 読んだプログラムと、写すファイル。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Read {
    pub(crate) program: Program,
    pub(crate) sources: Sources,
}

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

/// 実行ファイル `reference` の内容 `code` と、その指す動的リンカを読む。動的リンカの PT_INTERP は見ない。
///
/// # 契約
/// - 拒む: どちらかを読めなければ、どちらが何で読めないか @test(dynamic_programs_start_like_linux)
/// - 後: 実行ファイルと、PT_INTERP があれば動的リンカと、写すファイルの番号 @test(dynamic_programs_start_like_linux) @test(processes_behave_like_linux)
/// - 失敗: 変えうる files — 読んだ時刻と、覚えた写すファイル
pub(crate) fn read<S: Store>(files: &mut Files<S>, reference: &Reference, code: &[u8], abi: Abi) -> Result<Read, Unreadable> {
    let main = elf::parse(code, abi).map_err(Unreadable::Program)?;
    let mut sources = Sources { main: Some(files.keep_mapped(reference).map_err(Unreadable::Open)?), interpreter: None };
    let interpreter = match &main.interpreter {
        None => None,
        Some(name) => {
            let found = files.executable(Path::here(name), LastLink::Follow).map_err(Unreadable::Open)?;
            let code = files.code(&found).map_err(Unreadable::Open)?;
            sources.interpreter = Some(files.keep_mapped(&found).map_err(Unreadable::Open)?);
            Some(elf::parse(&code, abi).map_err(Unreadable::Interpreter)?)
        }
    };
    Ok(Read { program: Program { main, interpreter }, sources })
}
