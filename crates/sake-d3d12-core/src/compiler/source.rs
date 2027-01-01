//! ゲストの関数を呼びながら進む d3dcompiler_47 の仕事: ファイルの読み書きは kernel32 の関数で、取り込みは呼び手の手続きで行う。
//!
//! 呼び出し・ヒープ・ID3DBlob・最後のエラーは殻に [`Work`] で頼み、届いた [`Got`] で [`Job`] を進める。

use sake_core::end::Broken;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned, Slot};
use sake_winapi::portable::WordOut;
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Ask, Halt, Step};

pub mod compile;
pub mod disassemble;
pub mod files;
pub mod preprocessing;
mod reading;
mod running;
#[cfg(test)]
mod tests;

pub use self::preprocessing::Preprocessing;

/// S_OK。
pub(crate) const S_OK: u32 = 0;
/// E_INVALIDARG。
pub(crate) const E_INVALIDARG: u32 = 0x8007_0057;

/// 番地の幅のあるゲスト。
pub struct Program<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// プログラムの番地の幅。
    pub word: Word,
}

/// 仕事が殻に頼むこと。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Work {
    /// kernel32 の関数を名前で呼ぶ。
    Kernel(&'static str, Vec<Argument>),
    /// 番地のゲストの関数を呼ぶ。
    At(u32, Vec<Argument>),
    /// ヒープのブロックを取る。
    Alloc(u32),
    /// ヒープのブロックを返す。
    Free(u32),
    /// 呼んだスレッドの最後のエラーを読む。
    LastError,
    /// 呼んだスレッドの最後のエラーを 0 にする。
    ClearError,
    /// この中身の ID3DBlob を作る。
    Blob(Vec<u8>),
}

/// [`Work`] の答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Got {
    /// 呼んだ関数の戻り。
    Returned(Returned),
    /// ヒープのブロック (取れなければ `None`)、最後のエラー、ID3DBlob のポインタ。
    Word(Option<u32>),
    /// 答えの無い頼みが済んだ。
    Done,
}

impl Ask for Work {
    type Reply = Got;
}

impl Got {
    /// 呼んだ関数の戻り。
    pub(crate) fn returned(self) -> Result<Returned, Halt> {
        match self {
            Self::Returned(returned) => Ok(returned),
            Self::Word(_) | Self::Done => Err(broken("関数の戻りを待っていた")),
        }
    }

    /// 語の答え。
    pub(crate) fn word(self) -> Result<Option<u32>, Halt> {
        match self {
            Self::Word(word) => Ok(word),
            Self::Returned(_) | Self::Done => Err(broken("語の答えを待っていた")),
        }
    }
}

/// 届くはずのものと違う。
pub(crate) const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 途中の仕事。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Job {
    /// D3DReadFileToBlob。
    Load(files::Loading),
    /// D3DWriteBlobToFile。
    Save(files::Saving),
    /// ソースを読む関数。
    Preprocess(Box<Preprocessing>),
    /// D3DCompileFromFile の、ソースを読み終えるまで。
    Compile(Box<compile::FromFile>),
    /// 関数の集まりの対象を断る前の、誤りの文の ID3DBlob。
    Library {
        /// 誤りの文の出力先。
        errors: WordOut,
    },
}

/// 仕事の次の一歩。
pub(crate) type Moved = Result<Step<Work, Job>, Halt>;

/// `value` で答えて終わる。
pub(crate) const fn done(value: u32) -> Moved {
    Ok(Step::Done(Answer::new(value)))
}

/// `work` を頼んで `job` で待つ。
pub(crate) const fn ask(work: Work, job: Job) -> Moved {
    Ok(Step::Ask(work, job))
}

impl Job {
    /// 頼んだものが届いた続き。
    pub(crate) fn resume(self, mut guest: Guest<'_>, got: Got) -> Moved {
        match self {
            Self::Load(loading) => loading.resume(&mut guest, got),
            Self::Save(saving) => saving.resume(&mut guest, got),
            Self::Preprocess(preprocessing) => preprocessing.resume(&mut guest, got),
            Self::Compile(filing) => filing.resume(&mut guest, got),
            Self::Library { errors } => {
                let blob = got.word()?.ok_or(broken("誤りの文の ID3DBlob"))?;
                guest.write(errors.at(), &errors.encoded(blob))?;
                done(super::INVALID_CALL)
            }
        }
    }
}

/// 0 で終わるゲストの文字列 `at`。NULL なら空。
///
/// # Errors
/// 読めない。
pub(crate) fn c_text(guest: &mut Guest<'_>, at: u32) -> Result<Vec<u8>, Halt> {
    if at == 0 {
        return Ok(Vec::new());
    }
    guest.c_string(Va::new(at), usize::MAX)?.ok_or(broken("終わりの無い文字列"))
}

/// 番地の幅が `word` のプログラムのオブジェクトの表の `slot` 番目の方法の番地。
///
/// # Errors
/// 表を読めない。
pub(crate) fn method_at(guest: &mut Guest<'_>, object: ComObject, slot: u32, word: Word) -> Result<u32, Halt> {
    Ok(Invoke::method(guest, (object, word), Slot(slot), Vec::new())?.target)
}
