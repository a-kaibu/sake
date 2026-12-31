//! 道筋の先を調べる関数 (PathIsDirectory・PathFileExists)。

use sake_winapi::encoding::Encoding;
use core::marker::PhantomData;

use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer as Reply, Ask, Halt, Operation, Step};


#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;

/// FILE_ATTRIBUTE_DIRECTORY。
const DIRECTORY: u32 = 0x10;
/// TRUE。
const TRUE: u32 = 1;
/// FALSE。
const FALSE: u32 = 0;

/// 名前の属性を kernel32 の GetFileAttributes と同じ見方で調べる頼み。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probe {
    /// 頼んだ関数の名前。
    pub api: &'static str,
    /// 名前の番地。
    pub name: u32,
    /// UTF-16 の名前。
    pub wide: bool,
}

impl Ask for Probe {
    /// 有れば属性、無ければ最後のエラー。
    type Reply = Result<u32, WinError>;
}

/// 何を答えるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// PathIsDirectory。
    Directory,
    /// PathFileExists。
    Exists,
}

/// PathIsDirectory の答え: 属性の FILE_ATTRIBUTE_DIRECTORY のビット (真でも 1 でなく 0x10)。
///
/// # 契約
/// - 後: ディレクトリなら 0x10、他は 0 @kani(path_look_answers) @test(sake::guests pathjoin::the_default_host_matches_windows)
#[must_use]
pub const fn directory_answer(bits: u32) -> u32 {
    if bits & DIRECTORY == 0 { 0 } else { DIRECTORY }
}

/// 属性 `bits` を持つ名前への答え。
const fn answered(question: Question, bits: u32) -> u32 {
    match question {
        Question::Directory => directory_answer(bits),
        Question::Exists => TRUE,
    }
}

/// 調べる関数の一つ。
pub trait Look {
    /// 関数の名前。
    const API: &'static str;
    /// 引数の文字列の族。
    const FAMILY: Encoding;
    /// 何を答えるか。
    const QUESTION: Question;
}

macro_rules! look {
    ($name:ident, $api:literal, $family:ident, $question:ident) => {
        #[doc = concat!("`", $api, "(道筋)`。")]
        pub struct $name;

        impl Look for $name {
            const API: &'static str = $api;
            const FAMILY: Encoding = Encoding::$family;
            const QUESTION: Question = Question::$question;
        }
    };
}

look!(PathIsDirectoryA, "PathIsDirectoryA", Ansi, Directory);
look!(PathIsDirectoryW, "PathIsDirectoryW", Wide, Directory);
look!(PathFileExistsA, "PathFileExistsA", Ansi, Exists);
look!(PathFileExistsW, "PathFileExistsW", Wide, Exists);

/// 道筋の先を調べる関数の本体。
///
/// # 契約
/// - 拒む: 読めない名前はアクセス違反
/// - 後: NULL なら最後のエラーを変えずに FALSE。属性があれば問いの答え、無ければ GetFileAttributes の最後のエラーで FALSE @test(sake-shlwapi-core::path::calls::look tests::the_attributes_decide_the_answer) @test(sake::guests pathjoin::the_default_host_matches_windows) @test(sake::guests pathjoinw::the_default_host_matches_windows)
pub struct LookOp<L>(PhantomData<L>);

/// 調べた後に覚えること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Looking;

impl<L: Look> Operation for LookOp<L> {
    type Args = (Va,);
    type State<'a> = Guest<'a>;
    type Ask = Probe;
    type Next = Looking;

    fn start(mut guest: Guest<'_>, (name,): (Va,)) -> Result<Step<Probe, Looking>, Halt> {
        if name.get() == 0 {
            return Ok(Step::Done(Reply::new(FALSE)));
        }
        // 読めない名前は、調べる前にアクセス違反になる。
        match L::FAMILY {
            Encoding::Ansi => drop(guest.c_string(name, usize::MAX)?),
            Encoding::Wide => drop(guest.wide_string(name, usize::MAX)?),
        }
        Ok(Step::Ask(Probe { api: L::API, name: name.get(), wide: L::FAMILY == Encoding::Wide }, Looking))
    }

    fn resume(_: Guest<'_>, Looking: Looking, seen: Result<u32, WinError>) -> Result<Step<Probe, Looking>, Halt> {
        Ok(Step::Done(match seen {
            Ok(bits) => Reply::new(answered(L::QUESTION, bits)),
            Err(error) => Reply::fail(error, FALSE),
        }))
    }
}
