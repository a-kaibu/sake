//! execve(2) と execveat(2)、`#!` で始まるファイルの読み手。

use crate::thread::Crowding;
use std::ffi::CString;

use sake_num::{Absent, OrAbsent as _};
use sake_mem::guest::len64;
use sake_core::host::{Clock, Console, Control};
use sake_files::store::Store;
use sake_files::{LastLink, Path};
use sake_guestmem::region::Region;

use crate::calls::files::{AT_CURRENT, AT_EMPTY_PATH, failure, start};
use crate::calls::stat::NO_FOLLOW;
use crate::calls::{Address, Outcome, Service};
use crate::elf::{ElfError, Feature, Malformed};
use crate::end::{Case, End, Signal, Unsupported, state};
use crate::errno::Errno;
use crate::input::Input;
use crate::mman::Failure;
use crate::program::{self, Unreadable};
use crate::stack::{Room, STRING_LIMIT};

/// カーネルが種類を見分けるために読む、ファイルの始めの長さ (BINPRM_BUF_SIZE)。
const HEAD: usize = 256;
/// 読み手を替えてよい回数。
const READERS: u32 = 5;

/// 入れ替わる実行ファイルと、それに渡すもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Loaded {
    /// 置くプログラム。
    pub(crate) program: program::Read,
    /// 呼ばれた名前 (AT_EXECFN)。
    pub(crate) path: CString,
    /// 引数。
    pub(crate) arguments: Vec<CString>,
    /// 環境。
    pub(crate) environment: Vec<CString>,
}

/// `#!` の行の、読み手の名前と引数。
type Reader = (Vec<u8>, Option<Vec<u8>>);

/// `code` の始めの `#!` の行の読み手。
///
/// # 契約
/// - 拒む: `#!` で始まらないか、読み手の名前が無いか、[`HEAD`] バイトまでに名前の終わりが無ければ `None`
/// - 後: 名前は初めの空白か 0 まで、引数は残りの全て (両端の空白を除き、0 まで) @test(sake-linux calls::execute::tests::the_first_line_names_its_reader) @test(scripts_run_as_on_linux)
fn reader(code: &[u8]) -> Option<Reader> {
    // (短いファイルの後ろは 0 として読む)
    let mut head = code.get(..HEAD).absent(Absent::PastEnd, code).to_vec();
    head.resize(HEAD, 0);
    let from = head.strip_prefix(b"#!").map(|_| 2_usize)?;
    let blank = |at: usize| matches!(head.get(at), Some(b' ' | b'\t'));
    // `at` から `last` までの、初めの空白でない所と、初めの空白か 0。
    let text = |at: usize, last: usize| (at..=last).find(|at| !blank(*at));
    let stop = |at: usize, last: usize| (at..=last).find(|at| blank(*at) || head.get(*at) == Some(&0));
    let mut end = match head.iter().position(|byte| matches!(byte, b'\n' | 0)).filter(|at| head.get(*at) == Some(&b'\n')) {
        Some(end) => end,
        // (行の終わりが無ければ、名前の終わりが見えるときだけ読む)
        None => stop(text(from, HEAD - 1)?, HEAD - 1).map(|_| HEAD - 1)?,
    };
    while end > from && blank(end.saturating_sub(1)) {
        end = end.saturating_sub(1);
    }
    let name = text(from, end).filter(|at| *at != end)?;
    let stop = stop(name, end);
    let argument = stop.filter(|at| blank(*at)).and_then(|at| text(at, end));
    let argument = argument.and_then(|at| head.get(at..end)?.split(|byte| *byte == 0).next());
    Some((head.get(name..stop.absent(Absent::NotFound, end))?.to_vec(), argument.map(<[u8]>::to_vec)))
}

/// ゲストの文字列を、終わりの 0 のある形にする。
fn owned(text: Vec<u8>) -> Result<CString, Failure> {
    CString::new(text).map_err(|_| state("0 までを読んだ文字列の途中に 0 がある").into())
}

/// 引数と環境が長すぎる。
const TOO_LONG: Failure = Failure::Errno(Errno::ArgumentsTooLong);

impl<R: Region, H: Clock + Console + Control, I: Input, S: Store> Service<'_, R, H, I, S> {
    /// 0 で終わる、文字列の番地の並び。
    ///
    /// # 契約
    /// - 拒む: 終わりより先に触れられない番地に当たれば EFAULT
    /// - 後: 終わりの 0 を含まない番地。`at` が 0 なら空 @test(running_programs_match_linux)
    /// - 失敗: 変えうる self.memory — スタックを伸ばした後で断る
    #[flux_rs::spec(fn(&mut Self, Address) -> Result<Vec<u64>, Failure>)]
    fn addresses(&mut self, at: Address) -> Result<Vec<u64>, Failure> {
        let mut found = Vec::new();
        if at == 0 {
            return Ok(found);
        }
        let abi = self.abi;
        let mut from = at;
        loop {
            let mut word = vec![0; abi.word()];
            if self.memory.copy_in(from, &mut word)? < word.len() {
                return Err(Errno::BadAddress.into());
            }
            match abi.decode(&word).first() {
                Some(0) | None => return Ok(found),
                Some(address) => found.push(*address),
            }
            from = from.wrapping_add(len64(word.len()));
        }
    }

    /// 番地の並び `addresses` の指す文字列を、`room` に入れながら読む。
    ///
    /// # 契約
    /// - 拒む: 触れられない番地なら EFAULT、`room` に入らなければ E2BIG
    /// - 後: 番地の順の文字列 @test(running_programs_match_linux)
    /// - 失敗: 変えうる room, self.memory — 途中まで読んだ後で断る
    /// - 順序: 後ろの文字列から読む (Linux の断る理由の順)
    #[flux_rs::spec(fn(&mut Self, &[u64], &mut Room) -> Result<Vec<CString>, Failure>)]
    fn texts(&mut self, addresses: &[u64], room: &mut Room) -> Result<Vec<CString>, Failure> {
        let mut texts = Vec::with_capacity(addresses.len());
        for at in addresses.iter().rev() {
            let text = owned(self.text_at(*at, STRING_LIMIT)?.ok_or(TOO_LONG)?)?;
            room.take(&text).ok_or(TOO_LONG)?;
            texts.push(text);
        }
        texts.reverse();
        Ok(texts)
    }

    /// execveat(2)。
    ///
    /// # 契約
    /// - 拒む: 知らない旗なら EINVAL、名前と権限と種類が許さなければその理由、書けるように開いたファイルなら ETXTBSY、触れられない番地なら EFAULT、引数と環境が長すぎれば E2BIG、実行ファイルの形でなければ ENOEXEC、読み手が深すぎれば ELOOP。空の名前の記述子そのものと、本物なら動かせる他の形の実行ファイルは扱わない使い方
    /// - 後: 動いているプログラム・記述子・シグナル・スレッドを、新しいプログラムのものにして、置くイメージを返す。置けない区画なら、戻れない所を過ぎているので SIGSEGV で終わる @test(running_programs_match_linux) @test(scripts_run_as_on_linux)
    /// - 失敗: 変えうる self.disk, self.host, self.memory — 読んだ時刻と、伸ばしたスタックだけ
    #[flux_rs::spec(fn(&mut Self, u32, Address, Address, Address, u32) -> Result<Outcome, Failure>)]
    pub(super) fn execute(&mut self, from: u32, name: Address, arguments: Address, environment: Address, flags: u32) -> Result<Outcome, Failure> {
        self.tick();
        let name = self.name_at(name)?;
        // (上限を超えた利用者に替わったプロセスは、超えている間は実行するファイルを入れ替えられない)
        match self.thread.crowding {
            Crowding::Flagged { over: true } => return Err(Errno::Again.into()),
            Crowding::Flagged { over: false } => self.thread.crowding = Crowding::Within,
            Crowding::Within => {}
        }
        if flags & !(NO_FOLLOW | AT_EMPTY_PATH) != 0 {
            return Err(Errno::Invalid.into());
        }
        if name.is_empty() && flags & AT_EMPTY_PATH != 0 {
            return Err(Failure::Unsupported(Case::EmptyPath));
        }
        let link = if flags & NO_FOLLOW != 0 { LastLink::Refuse } else { LastLink::Follow };
        let mut program = self.disk.files.executable(Path { from: start(from), name: &name }, link).map_err(failure)?;
        // 記述子から引いた名前は、その記述子を通した名前で見せる。閉じてしまう記述子なら、読み手はそれを開けない。
        let through = from != AT_CURRENT && !name.starts_with(b"/");
        let closed = through && self.disk.files.closes_on_exec(from.cast_signed()).map_err(failure)?;
        let path = owned(if through { [format!("/dev/fd/{}/", from.cast_signed()).as_bytes(), &name].concat() } else { name })?;

        let arguments = self.addresses(arguments)?;
        let environment = self.addresses(environment)?;
        let mut room = Room::new(arguments.len(), environment.len(), self.process.limits.stack()).ok_or(TOO_LONG)?;
        room.take(&path).ok_or(TOO_LONG)?;
        let environment = self.texts(&environment, &mut room)?;
        let mut arguments = self.texts(&arguments, &mut room)?;
        // (引数の無いプログラムには、空の名前を渡す)
        if arguments.is_empty() {
            let empty = CString::default();
            room.take(&empty).ok_or(TOO_LONG)?;
            arguments.push(empty);
        }

        let mut called = path.clone();
        let mut readers = 0_u32;
        let code = loop {
            let code = self.disk.files.code(&program).map_err(failure)?;
            let Some((name, argument)) = reader(&code) else { break code };
            self.disk.files.probed(&program).map_err(failure)?;
            if closed {
                return Err(Errno::NoEntry.into());
            }
            // (空の名前は今のディレクトリで、実行できない)
            if name.is_empty() {
                return Err(Errno::Access.into());
            }
            let name = owned(name)?;
            let mut added = vec![name.clone()];
            added.extend(argument.map(owned).transpose()?);
            added.push(called);
            // (先頭の引数を、読み手の名前と引数と、読ませるファイルの名前に替える)
            let first = arguments.splice(..1, added.iter().cloned()).next();
            if let Some(first) = first {
                room.give_back(&first);
            }
            for text in added.iter().rev() {
                room.take(text).ok_or(TOO_LONG)?;
            }
            program = self.disk.files.executable(Path::here(name.as_bytes()), LastLink::Follow).map_err(failure)?;
            called = name;
            readers = readers.saturating_add(1);
            if readers > READERS {
                return Err(Errno::TooManyLinks.into());
            }
        };
        let loaded = match program::read(&mut self.disk.files, &program, &code, self.abi) {
            Ok(loaded) => loaded,
            Err(Unreadable::Program(ElfError::Unsupported(feature)) | Unreadable::Interpreter(ElfError::Unsupported(feature @ Feature::PastEndOfFile))) => {
                return Err(Failure::End(End::Unsupported(Unsupported::Image(feature))));
            }
            Err(Unreadable::Program(ElfError::Malformed(Malformed::Magic | Malformed::Machine | Malformed::ProgramHeaders | Malformed::Interpreter))) => {
                self.disk.files.probed(&program).map_err(failure)?;
                return Err(Errno::NotExecutable.into());
            }
            Err(Unreadable::Open(error)) => return Err(failure(error)),
            // (x86-64 の動的リンカは、動かす CPU のものではない)
            Err(Unreadable::Interpreter(ElfError::Unsupported(Feature::X64) | ElfError::Malformed(Malformed::Magic | Malformed::Machine | Malformed::ProgramHeaders | Malformed::Interpreter))) => {
                return Err(Errno::BadLibrary.into());
            }
            Err(Unreadable::Program(ElfError::Malformed(Malformed::Segment)) | Unreadable::Interpreter(ElfError::Malformed(Malformed::Segment))) => return Ok(Outcome::Killed(Signal::SEGMENTATION)),
            Err(Unreadable::Program(ElfError::Malformed(Malformed::Overlap)) | Unreadable::Interpreter(ElfError::Malformed(Malformed::Overlap))) => return Err(Failure::End(End::BadImage(Malformed::Overlap))),
        };
        self.disk.files.run(program).map_err(failure)?;
        self.process.execute();
        self.signals.execute();
        self.thread.execute(&path);
        Ok(Outcome::Execute(Box::new(Loaded { program: loaded, path, arguments, environment })))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_line_names_its_reader() {
        let read = |code: &[u8]| reader(code).map(|(name, argument)| (String::from_utf8(name).unwrap(), argument.map(|text| String::from_utf8(text).unwrap())));
        let named = |name: &str| Some((name.to_owned(), None));
        let with = |name: &str, argument: &str| Some((name.to_owned(), Some(argument.to_owned())));
        assert_eq!([read(b""), read(b"#"), read(b"!#a\n"), read(b"#!\n"), read(b"#! \t \n")], [None, None, None, None, None]);
        assert_eq!([read(b"#!a"), read(b"#!/bin/a\nrest"), read(b"#! \ta \t\n"), read(b"#!a\0b\n")], [named("a"), named("/bin/a"), named("a"), named("a")]);
        assert_eq!([read(b"#!a  b c\t\n"), read(b"#!a b\0c"), read(b"#!a b")], [with("a", "b c"), with("a", "b"), with("a", "b")]);
        // 名前の無い、行の終わりの無いファイルの読み手は、空の名前 (今のディレクトリ)。
        assert_eq!(read(b"#!"), named(""));
        // 名前が読む長さで切れていれば断り、引数は切れたまま渡す。
        let long = [b"#!", &[b'x'; 300][..]].concat();
        assert_eq!(read(&long), None);
        let long = [b"#!a ", &[b'x'; 300][..]].concat();
        assert_eq!(read(&long), with("a", &"x".repeat(251)));
    }
}
