//! D3DPreprocess と、翻訳する関数 ([`super::compile`]) に共通の、ソースを読む仕事の形と始め方。

use std::rc::Rc;

use sake_save::Save;
use sake_shader::preprocess::{Input, Outcome, sealed};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Argument;
use sake_winapi::portable::{ByteSize, WordOut};
use sake_winapi::word::Word;
use sake_winapi::step::{Halt, Operation};

use super::compile::Translation;
use super::reading::Reading;
use super::{E_INVALIDARG, Got, Job, Moved, Program, Work, ask, c_text, broken, done};
use sake_num::host_len;

/// ソースの名前の入れ物の大きさ (MAX_PATH)。
pub(super) const NAME_ROOM: u32 = 260;
/// 標準の取り込み (D3D_COMPILE_STANDARD_FILE_INCLUDE)。
const STANDARD: u32 = 1;

/// 取り込みのしかた。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Handler {
    /// 取り込めない。
    Absent,
    /// ファイルから読む。
    Standard,
    /// 番地の ID3DInclude を呼ぶ。
    Guest(u32),
}

/// 待っていること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Stage {
    /// ソースの名前の完全な名前。
    Naming,
    /// ID3DInclude の Close。
    Closing(Outcome),
    /// ID3DInclude の Open。
    Opening,
    /// 標準の取り込みのファイル。
    Loading {
        /// 読み込み。
        reading: Reading,
        /// ソースのディレクトリに無かったときに、今のディレクトリから探す名前。
        other: Option<Vec<u8>>,
    },
    /// 最後のエラーを 0 にするのを待って、答えを書く。
    Finishing(Outcome),
    /// 答えの文か容器の ID3DBlob。
    Coding {
        /// 関数の答え。
        answer: u32,
        /// 誤りの文。
        errors: Vec<u8>,
    },
    /// 誤りの文の ID3DBlob。
    Explaining {
        /// 関数の答え。
        answer: u32,
    },
}

/// ソースから作る物。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Goal {
    /// 前処理したソース。
    Text,
    /// シェーダーの入れ物。
    Shader(Translation),
}

/// ソースを読む関数の引数。番地はゲストの番地のまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Given {
    /// ソースの名前。
    pub(super) name: u32,
    /// マクロの表。
    pub(super) defines: u32,
    /// 取り込みのしかた。
    pub(super) include: u32,
    /// 答えの文か容器の出力先。
    pub(super) code: WordOut,
    /// 誤りの文の出力先。
    pub(super) errors: WordOut,
    /// プログラムの番地の幅。
    pub(super) word: Word,
}

/// ソースを読む仕事の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Preprocessing {
    /// 前処理の入力。
    pub(super) input: Input,
    /// 取り込みのしかた。
    pub(super) handler: Handler,
    /// 答えの文か容器の出力先。
    pub(super) code: WordOut,
    /// 誤りの文の出力先。
    pub(super) errors: WordOut,
    /// プログラムの番地の幅。
    pub(super) word: Word,
    /// 今までに取り込んだソース。
    pub(super) given: Vec<Option<Rc<[u8]>>>,
    /// 取り込んだソースの、ゲストの中身の番地。
    pub(super) places: Vec<u32>,
    /// 閉じた数。
    pub(super) closed: usize,
    /// 待っていること。
    pub(super) stage: Stage,
    /// ソースから作る物。
    pub(super) goal: Goal,
}

impl Preprocessing {
    /// 段 `stage` にして `work` を待つ。
    pub(super) fn wait(mut self, stage: Stage, work: Work) -> Moved {
        self.stage = stage;
        ask(work, Job::Preprocess(Box::new(self)))
    }
}

/// `at` に置かれた番地。4 GB 以上の番地は、この実行のプログラムには無い。
fn pointer(guest: &mut Guest<'_>, at: u32, word: Word) -> Result<u32, Halt> {
    match word {
        Word::Narrow => Ok(u32::from_le_bytes(guest.read(Va::new(at))?)),
        Word::Wide => u32::try_from(u64::from_le_bytes(guest.read(Va::new(at))?)).map_err(|_| broken("4 GB 以上の番地の文字列")),
    }
}

/// 名前が NULL のものまで並ぶマクロの表 `at`。
fn macros(guest: &mut Guest<'_>, mut at: u32, word: Word) -> Result<Vec<(Vec<u8>, Vec<u8>)>, Halt> {
    let mut list = Vec::new();
    while at != 0 {
        let [name, value] = [pointer(guest, at, word)?, pointer(guest, at.wrapping_add(word.size()), word)?];
        if name == 0 {
            break;
        }
        list.push((c_text(guest, name)?, c_text(guest, value)?));
        at = at.wrapping_add(word.size().wrapping_mul(2));
    }
    Ok(list)
}

/// ソース `source` から `goal` を作る仕事を、引数 `given` で始める。名前が NULL なら `nameless` を名前にする。
pub(super) fn begin(guest: &mut Guest<'_>, goal: Goal, source: Rc<[u8]>, nameless: Vec<u8>, given: Given) -> Moved {
    let Given { name, defines, include, code, errors, word } = given;
    let name = if name == 0 { nameless } else { c_text(guest, name)? };
    let defines = macros(guest, defines, word)?;
    let handler = match include {
        0 => Handler::Absent,
        STANDARD => Handler::Standard,
        object => Handler::Guest(object),
    };
    let input = Input { source, name: Vec::new(), defines, handler: handler != Handler::Absent };
    let args = vec![Argument::Block([name.as_slice(), b"\0"].concat()), Argument::Value(NAME_ROOM), Argument::Block(vec![0; host_len(NAME_ROOM)]), Argument::Value(0)];
    let reading = Preprocessing { input, handler, code, errors, word, goal, given: Vec::new(), places: Vec::new(), closed: 0, stage: Stage::Naming };
    reading.wait(Stage::Naming, Work::Kernel("GetFullPathNameA", args))
}

/// D3DPreprocess — 高水準シェーダー言語のソースを前処理する。
pub struct Preprocess;

impl Operation for Preprocess {
    type Args = (Va, ByteSize, Va, Va, Va, WordOut, WordOut);
    type State<'a> = Program<'a>;
    type Ask = Work;
    type Next = Job;

    /// # 契約
    /// - 後: NULL のソースか出力先は E_INVALIDARG で何も変えない。他はソースの完全な名前を求めてから前処理し、答えの文と誤りの文を書く。最後のエラーは 0 @test(sake::guests d3dpremix::the_default_host_matches_windows) @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    fn start(Program { mut guest, word }: Program<'_>, (source, size, name, defines, include, code, errors): Self::Args) -> Moved {
        if source.get() == 0 || code.at().get() == 0 {
            return done(E_INVALIDARG);
        }
        let source = sealed(&guest.read_vec(source, host_len(size.0))?);
        let given = Given { name: name.get(), defines: defines.get(), include: include.get(), code, errors, word };
        begin(&mut guest, Goal::Text, source, b"<memory>".to_vec(), given)
    }

    fn resume(program: Program<'_>, job: Job, got: Got) -> Moved {
        job.resume(program.guest, got)
    }
}
