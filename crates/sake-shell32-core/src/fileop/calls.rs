//! ファイルとディレクトリの操作 (`SHFileOperationA`・`SHFileOperationW`) と、名前の対応表を放す `SHFreeNameMappings`。
//!
//! 旗の読み取り、元と行き先の組み合わせ、新しい名前は [`super`]、操作の手順は [`run`]。規則は guest/shfileop.golden と
//! guest/shfileop2.golden。

mod change;
mod codes;
mod rename;
mod run;
#[cfg(test)]
mod tests;
mod transfer;

use sake_num::{Absent, OrAbsent as _};
use sake_winapi::args::Handle;
use sake_winapi::encoding::Encoding;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::FileOpAt;
use sake_winapi::step::{Answer, Halt, refuse_fault};
use sake_winapi::word::Word;
use sake_winfiles::arranging::read_names;
use sake_winfiles::path::current_units;

use self::run::{Run, Stop};
use super::layout::{Renamed, field, layout, mapping_block, mapping_size, pointer};
use super::{Flags, Function, Question};
use crate::cases::Shell32Case;
use crate::shell::{Shell, guest, refused};

/// `SHFileOperationA(操作)` (名前は既定の ANSI コードページ)。
///
/// # Errors
/// [`operate`] の拒むもの。
pub fn sh_file_operation_a(state: &mut dyn Shell, (operation,): (FileOpAt,)) -> Result<Answer, Halt> {
    operate(state, operation, Encoding::Ansi)
}

/// `SHFileOperationW(操作)` (名前は UTF-16)。
///
/// # Errors
/// [`operate`] の拒むもの。
pub fn sh_file_operation_w(state: &mut dyn Shell, (operation,): (FileOpAt,)) -> Result<Answer, Halt> {
    operate(state, operation, Encoding::Wide)
}

/// 読んだ操作を行い、操作の番号を返す。
///
/// # 契約
/// - 拒む: 読めないか書けない構造体、窓を出して尋ねるか知らせる場面の操作、開いているファイルの衝突でない断られた操作
/// - 後: 元の無い (NULL) 呼び出しと知らない機能は 0x57 で最後のエラーを変えない。他は aborted を 0 にし、mappings を避けて作った名前の
///   対応表か 0 にし、最後のエラーを 0 にして操作の番号を返す @test(an_unknown_function_only_clears_the_answers)
///   @test(sake::guests shfileop2::the_default_host_matches_windows)
fn operate(state: &mut dyn Shell, operation: FileOpAt, encoding: Encoding) -> Result<Answer, Halt> {
    let (word, layout) = (operation.width(), layout(operation.width()));
    let mut bytes = vec![0_u8; layout.size];
    refuse_fault(guest(state).read_into(operation.at(), &mut bytes), Shell32Case::UnreadableFileOperation)?;
    let [from, to] = [layout.from, layout.to].map(|at| pointer(&bytes, at, word));
    let [low, high, ..] = field(&bytes, layout.flags).to_le_bytes();
    if from == 0 {
        return Ok(Answer::new(codes::INVALID));
    }
    let written = layout.written(operation.at().get()).map(Va::new);
    let Some(function) = Function::of(field(&bytes, layout.function)) else {
        answer(state, written, word, 0)?;
        return Ok(Answer::new(codes::INVALID));
    };
    let from = read_names(state.files(), Va::new(from), encoding)?;
    let to = if function == Function::Delete || to == 0 { None } else { Some(read_names(state.files(), Va::new(to), encoding)?) };
    let mut run = Run::new(Flags::of(u16::from_le_bytes([low, high])));
    let code = match run.run(state.files(), function, &from, to.as_deref()) {
        Ok(code) | Err(Stop::Refused(code)) => code,
        Err(Stop::Halt(halt)) => return Err(halt),
    };
    let table = if code == 0 {
        mappings(state, &run, word)?
    } else {
        run.ask(Question::Failure)?;
        0
    };
    answer(state, written, word, table)?;
    Ok(Answer::fail(WinError::SUCCESS, code))
}

/// 避けた名前の対応表をヒープに作り、その番地を返す。求められていないか避けていなければ 0。
fn mappings(state: &mut dyn Shell, run: &Run, word: Word) -> Result<u32, Halt> {
    if !run.flags.want_mappings() || run.renamed.is_empty() {
        return Ok(0);
    }
    let mut renamed = Vec::with_capacity(run.renamed.len());
    for avoided in &run.renamed {
        renamed.push(Renamed { old: current_units(&avoided.from), new: current_units(&avoided.to) });
    }
    let Some(block) = state.heap().take(mapping_size(word, &renamed), false)? else { return Err(refused(Shell32Case::HeapExhausted)) };
    guest(state).write(Va::new(block), &mapping_block(word, block, &renamed))?;
    Ok(block)
}

/// fAnyOperationsAborted に 0 を、hNameMappings に `table` を書く。
fn answer(state: &mut dyn Shell, [aborted, mappings]: [Va; 2], word: Word, table: u32) -> Result<(), Halt> {
    let pointer = u64::from(table).to_le_bytes();
    let length = match word {
        Word::Narrow => 4,
        Word::Wide => 8,
    };
    for (at, bytes) in [(aborted, [0; 4].as_slice()), (mappings, pointer.get(..length).absent_default(Absent::PastEnd))] {
        refuse_fault(guest(state).write(at, bytes), Shell32Case::UnwritableFileOperation)?;
    }
    Ok(())
}

/// `SHFreeNameMappings(対応表)`。
///
/// # 契約
/// - 後: NULL なら何もしない。他はブロックを放す @test(avoided_names_are_answered_in_a_table) @test(sake::guests shfileop2::the_default_host_matches_windows)
///
/// # Errors
/// NULL でもブロックでもない番地 (Windows で測っていない)。
pub fn sh_free_name_mappings(state: &mut dyn Shell, (table,): (Handle,)) -> Result<Answer, Halt> {
    if table.0 != 0 && !state.heap().give(table.0)? {
        return Err(refused(Shell32Case::ForeignNameMappings));
    }
    Ok(Answer::new(0))
}
