//! D3DCompile・D3DCompile2 (と [`from_file`] の D3DCompileFromFile): 引数を確かめ、ソースを読む仕事 ([`super::preprocessing`]) に翻訳を頼む。

use std::rc::Rc;

use sake_hlsl::{Entry, Halted, Order, Reader, compile, is_library, passes};
use sake_num::host_len;
use sake_save::Save;
use sake_shader::preprocess::{Input, Naming, Outcome, State as Source, sealed};
use sake_shader::resources::read_resources;
use sake_winapi::args::Flags;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::{ByteSize, WordOut};
use sake_winapi::word::Word;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use super::super::cases::D3dcompilerCase;
use super::super::container::open;
use super::super::INVALID_CALL;
use super::preprocessing::{Given, Goal, begin};
use super::{E_INVALIDARG, Got, Job, Moved, Program, Work, ask, broken, c_text, done};

mod from_file;

pub use from_file::{CompileFromFile, FromFile};

/// D3DCompile2 の、知っている旗。
const SECONDARY: u32 = 7;
/// 関数の集まりの対象の誤り。
const LIBRARY: &[u8] = b"error X3713: D3DCompile: Entry point cannot be specified for a library (mark library entry points with the export keyword)\n\0";

/// 全体の大きさを書いた語の、容器の中の位置。
const TOTAL: u32 = 24;
/// 容器の頭のバイト数。
const HEAD: u32 = 32;
/// 書ける資源の、割り当ての種類。
const WRITABLE: [u32; 6] = [4, 6, 8, 9, 10, 11];

/// 比べる相手の容器の、ゲストの番地と大きさ。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Rival {
    /// 番地。
    data: Va,
    /// 大きさ。
    size: u32,
}

impl Rival {
    /// 容器が壊れていれば、その答え (構造が壊れていれば D3DERR_INVALIDCALL、検査和が違えば E_FAIL)。頭が収まる大きさなら、
    /// 全体の大きさから読む。書ける資源を割り当てた容器は断る。
    fn torn(self, guest: &mut Guest<'_>) -> Result<Option<u32>, Halt> {
        if self.size >= HEAD {
            guest.read::<4>(self.data.wrapping_add(TOTAL))?;
        }
        let container = match open(guest, self.data, self.size)? {
            Ok(container) => container,
            Err(result) => return Ok(Some(result)),
        };
        if let Some(chunk) = container.find(&[*b"RDEF"])
            && read_resources(&container.body(chunk)).is_none_or(|own| own.bindings.iter().any(|binding| WRITABLE.contains(&binding.shape[0])))
        {
            return Err(Halt::Refused(D3dcompilerCase::SecondaryData.into()));
        }
        Ok(None)
    }
}

/// 翻訳する関数の引数。番地はゲストの番地のまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Asked {
    /// ソースを読む引数。
    given: Given,
    /// 入口の関数の名前。
    entry: u32,
    /// 対象の名前。
    target: u32,
    /// 旗。
    flags: u32,
    /// 効果の旗。
    effect: u32,
    /// 比べる相手の容器。
    rival: Option<Rival>,
}

/// 翻訳の指定。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) struct Translation {
    /// 入口の関数の名前の番地。
    entry: u32,
    /// 対象の名前。
    target: Vec<u8>,
    /// 旗。
    flags: u32,
    /// 効果の旗。
    effect: u32,
    /// 比べる相手の容器。
    rival: Option<Rival>,
    /// 誤りと警告の行の、ソースの名前の書き方。
    naming: Naming,
}

impl Translation {
    /// 取り込んだソース `given` を使って、入力 `input` を翻訳した答え。ソースに誤りがあれば、入口の関数の名前は読めなくてもよい。
    pub(super) fn outcome(&self, guest: &mut Guest<'_>, input: &Input, given: &[Option<Rc<[u8]>>]) -> Result<Outcome, Halt> {
        let state = Source::new(Rc::clone(&input.source), &input.name, given.to_vec(), input.handler);
        let name = c_text(guest, self.entry);
        let entry = match &name {
            _ if self.entry == 0 => Entry::Missing,
            Ok(name) => Entry::Named(name),
            Err(_) => Entry::Unreadable,
        };
        let mut order = Order { target: &self.target, entry, flags: self.flags, effect: self.effect, torn: None, naming: self.naming, defines: &input.defines, reader: Reader::Guest };
        // 相手は、取り込みを頼む前に一度だけ確かめる
        if let Some(rival) = self.rival
            && given.is_empty()
            && passes(&order)
        {
            order.torn = rival.torn(guest)?;
        }
        match compile(state, order) {
            Ok(outcome) => Ok(outcome),
            Err(Halted::Entry) => Err(match name {
                Err(halt) => halt,
                Ok(_) => broken("入口の関数の名前"),
            }),
            Err(Halted::Refused(case)) => Err(Halt::Refused(D3dcompilerCase::from(case).into())),
        }
    }
}

/// ソース `source` の翻訳を、引数 `asked` で始める。名前が NULL なら `nameless` を名前にする。
fn translate(guest: &mut Guest<'_>, source: Text, asked: Asked) -> Moved {
    cleared(guest, asked.given)?;
    // NULL の対象の名前は、番地 0 を読む access violation になる (空の名前ではない)
    guest.read::<1>(Va::new(asked.target))?;
    let target = c_text(guest, asked.target)?;
    if is_library(&target) {
        if asked.given.errors.at().get() != 0 {
            return ask(Work::Blob(LIBRARY.to_vec()), Job::Library { errors: asked.given.errors });
        }
        return done(INVALID_CALL);
    }
    let (text, nameless, naming) = match source {
        Text::Memory { at: 0, size } if size != 0 => return Ok(Step::Done(Answer::fail(WinError::SUCCESS, INVALID_CALL))),
        Text::Memory { at, size } => (sealed(&guest.read_vec(Va::new(at), host_len(size))?), nameless(at, asked.given.word), Naming::Ascii),
        Text::File { text, name } => (sealed(&text), name.into_iter().take_while(|&byte| byte != 0).collect(), Naming::Whole),
    };
    let goal = Goal::Shader(Translation { entry: asked.entry, target, flags: asked.flags, effect: asked.effect, rival: asked.rival, naming });
    begin(guest, goal, text, nameless, asked.given)
}

/// 名前の無いソースの名前 (番地を `%p` で書く: x64 は 16 桁)。
fn nameless(at: u32, word: Word) -> Vec<u8> {
    match word {
        Word::Narrow => format!("Shader@0x{at:08X}"),
        Word::Wide => format!("Shader@0x{at:016X}"),
    }
    .into_bytes()
}

/// 出力先を NULL にする。NULL の出力先には書かない。
fn cleared(guest: &mut Guest<'_>, given: Given) -> Result<(), Halt> {
    for out in [given.code, given.errors] {
        if out.at().get() != 0 {
            guest.write(out.at(), &out.encoded(0))?;
        }
    }
    Ok(())
}

/// 翻訳するソース。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Text {
    /// ゲストのメモリ。
    Memory {
        /// 番地。
        at: u32,
        /// バイト数。
        size: u32,
    },
    /// 読んだファイル。
    File {
        /// 中身。
        text: Vec<u8>,
        /// 0 で終わる ANSI の名前。
        name: Vec<u8>,
    },
}

/// D3DCompile — 高水準シェーダー言語のソースを翻訳する。
pub struct Compile;

impl Operation for Compile {
    type Args = (Va, ByteSize, Va, Va, Va, Va, Va, Flags, Flags, WordOut, WordOut);
    type State<'a> = Program<'a>;
    type Ask = Work;
    type Next = Job;

    /// # 契約
    /// - 後: 容器と誤りの文を書き、最後のエラーを 0 にする @test(sake::guests d3dcompargs::the_default_host_matches_windows) @test(sake::guests d3dcompile::the_default_host_matches_windows)
    fn start(Program { mut guest, word }: Program<'_>, (at, size, name, defines, include, entry, target, flags, effect, code, errors): Self::Args) -> Moved {
        let given = Given { name: name.get(), defines: defines.get(), include: include.get(), code, errors, word };
        translate(&mut guest, Text::Memory { at: at.get(), size: size.0 }, Asked { given, entry: entry.get(), target: target.get(), flags: flags.0, effect: effect.0, rival: None })
    }

    fn resume(program: Program<'_>, job: Job, got: Got) -> Moved {
        job.resume(program.guest, got)
    }
}

/// D3DCompile2 — 比べる相手の容器を渡せる D3DCompile。
pub struct Compile2;

impl Operation for Compile2 {
    type Args = (Va, ByteSize, Va, Va, Va, Va, Va, Flags, Flags, Flags, Va, ByteSize, WordOut, WordOut);
    type State<'a> = Program<'a>;
    type Ask = Work;
    type Next = Job;

    /// # 契約
    /// - 後: 知らない旗か、旗の無い相手か、相手の無い大きさは、出力先を NULL にして E_INVALIDARG で、最後のエラーは変えない。壊れた相手は、旗と対象を確かめた後、ソースを調べる前に、内部の誤りで断る。他は D3DCompile の答え @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    fn start(Program { mut guest, word }: Program<'_>, (at, size, name, defines, include, entry, target, flags, effect, secondary, data, data_size, code, errors): Self::Args) -> Moved {
        let given = Given { name: name.get(), defines: defines.get(), include: include.get(), code, errors, word };
        let (secondary, data, data_size) = (secondary.0, data.get(), data_size.0);
        if secondary & !SECONDARY != 0 || (data != 0 && secondary == 0) || (data == 0 && data_size != 0) {
            cleared(&mut guest, given)?;
            return done(E_INVALIDARG);
        }
        let rival = (data != 0).then_some(Rival { data: Va::new(data), size: data_size });
        translate(&mut guest, Text::Memory { at: at.get(), size: size.0 }, Asked { given, entry: entry.get(), target: target.get(), flags: flags.0, effect: effect.0, rival })
    }

    fn resume(program: Program<'_>, job: Job, got: Got) -> Moved {
        job.resume(program.guest, got)
    }
}
