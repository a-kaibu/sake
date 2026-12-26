//! D3DPreprocess と、翻訳する関数 ([`super::compiling`]) に共通の、ソースを読む仕事: 引数を読み、前処理の頼む取り込みを、呼び手の ID3DInclude か標準のファイルの読み込みで行う。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use sake::win::args::{ComObject, DataLength};
use std::rc::Rc;

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::Guest as _;
use sake::win::api::{Api, api, unsupported};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::ole32::com::S_OK;
use sake::win::{Reply, state};

use super::api::E_FAIL;
use super::compiling::Translation;
use sake_d3d12_core::compiler::failure;
use super::files::{Name, Reading, Step};
use super::needs::{bytes, c_text};
use super::preprocess::{Input, Outcome, Request, Verdict, run, sealed};
use super::task::{Target, Task, call};
use super::{D3dcompiler, blob};

/// 実装している関数。
pub static APIS: [Api; 1] = [
    api!(D3dcompiler, "D3DPreprocess", d3d_preprocess),
];

/// 関数の名前。
const PREPROCESS: &str = "D3DPreprocess";
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
/// 呼び出し側のマクロに誤りがあるときの答え。
const BAD_DEFINES: u32 = 0x8876_0B59;
/// ERROR_INSUFFICIENT_BUFFER。
const INSUFFICIENT_BUFFER: u32 = 122;
/// ソースの名前の入れ物の大きさ (MAX_PATH)。
const NAME_ROOM: u32 = 260;
/// 標準の取り込み (D3D_COMPILE_STANDARD_FILE_INCLUDE)。
const STANDARD: u32 = 1;
/// ID3DInclude の Open の、表の中の番号。
const OPEN: u32 = 0;
/// ID3DInclude の Close の、表の中の番号。
const CLOSE: u32 = 1;

/// 取り込みのしかた。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Handler {
    /// 取り込めない。
    #[save(1)]
    Absent,
    /// ファイルから読む。
    #[save(2)]
    Standard,
    /// 番地の ID3DInclude を呼ぶ。
    #[save(3)]
    Guest(#[save(1)] u32),
}

/// 待っていること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Stage {
    /// ソースの名前の完全な名前。
    #[save(1)]
    Naming,
    /// ID3DInclude の Close。
    #[save(2)]
    Closing(#[save(1)] Outcome),
    /// ID3DInclude の Open。
    #[save(3)]
    Opening,
    /// 標準の取り込みのファイル。
    #[save(4)]
    Loading {
        /// 読み込み。
        #[save(1)]
        reading: Reading,
        /// ソースのディレクトリに無かったときに、今のディレクトリから探す名前。
        #[save(2)]
        other: Option<Vec<u8>>,
    },
}

/// ソースから作る物。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Goal {
    /// 前処理したソース。
    #[save(1)]
    Text,
    /// シェーダーの入れ物。
    #[save(2)]
    Shader(#[save(1)] Translation),
}

/// ソースを読む関数の引数。番地はゲストの番地のまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Given {
    /// ソースの名前。
    #[save(1)]
    pub(super) name: u32,
    /// マクロの表。
    #[save(2)]
    pub(super) defines: u32,
    /// 取り込みのしかた。
    #[save(3)]
    pub(super) include: u32,
    /// 答えの文か容器の出力先。
    #[save(4)]
    pub(super) code: Va,
    /// 誤りの文の出力先。
    #[save(5)]
    pub(super) errors: Va,
}

/// ソースを読む仕事の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Preprocessing {
    /// 前処理の入力。
    #[save(1)]
    input: Input,
    /// 取り込みのしかた。
    #[save(2)]
    handler: Handler,
    /// 答えの文か容器の出力先。
    #[save(3)]
    code: Va,
    /// 誤りの文の出力先。
    #[save(4)]
    errors: Va,
    /// 今までに取り込んだソース。
    #[save(5)]
    given: Vec<Option<Rc<[u8]>>>,
    /// 取り込んだソースの、ゲストの中身の番地。
    #[save(6)]
    places: Vec<u32>,
    /// 閉じた数。
    #[save(7)]
    closed: usize,
    /// 待っていること。
    #[save(8)]
    stage: Stage,
    /// ソースから作る物。
    #[save(9, absent = Goal::Text)]
    goal: Goal,
}

impl Preprocessing {
    /// 待っていた関数が `result` で戻った続き。
    ///
    /// # 契約
    /// - 拒む: Windows の答えの決まらない前処理と、読めない取り込みの中身は `Unsupported`。ID3DInclude の表が読めなければ access violation
    /// - 後: 取り込みを足して前処理をやり直し、要る呼び出しをするか終わる @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    pub(super) fn returned(mut self, ctx: &mut Ctx<'_, '_, D3dcompiler>, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        match core::mem::replace(&mut self.stage, Stage::Opening) {
            Stage::Naming => {
                if (1..NAME_ROOM).contains(&result) {
                    let full = contents.last().ok_or(state("完全な名前"))?;
                    self.input.name = full.iter().copied().take_while(|&byte| byte != 0).collect();
                }
                self.start(ctx)
            }
            Stage::Closing(outcome) => self.advance(ctx, outcome),
            Stage::Opening => {
                let word = |at: usize| contents.get(at).and_then(|bytes| bytes.first_chunk::<4>()).map(|bytes| u32::from_le_bytes(*bytes)).ok_or(state("取り込みの答え"));
                let (place, size) = (word(1)?, word(2)?);
                let text = if result.cast_signed() < 0 {
                    None
                } else {
                    Some(bytes(ctx, place, size).or_unsupported(PREPROCESS, super::cases::D3dcompilerCase::UnreadableInclude)?)
                };
                self.places.push(place);
                self.given.push(text.as_deref().map(sealed));
                self.start(ctx)
            }
            Stage::Loading { reading, other } => {
                let step = reading.returned(ctx, result, contents)?;
                self.loaded(ctx, step, other)
            }
        }
    }

    /// 今ある取り込みで、初めから前処理をする。
    ///
    /// # 契約
    /// - 拒む: Windows の答えの決まらない前処理は `Unsupported`。[`Preprocessing::advance`] の拒むもの
    /// - 後: [`Preprocessing::advance`] の答え @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 引数が無い
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>) -> Result<Reply, End>)]
    fn start(self, ctx: &mut Ctx<'_, '_, D3dcompiler>) -> Result<Reply, End> {
        let outcome = match &self.goal {
            Goal::Text => run(&self.input, &self.given).map_err(|refusal| unsupported(PREPROCESS, super::cases::D3dcompilerCase::from(refusal)))?,
            Goal::Shader(translation) => match translation.outcome(ctx, &self.input, &self.given)? {
                Ok(outcome) => outcome,
                Err(reply) => return Ok(reply),
            },
        };
        self.advance(ctx, outcome)
    }

    /// 前処理の答え `outcome` を受けて、閉じるソースを閉じ、要る取り込みを頼むか、終わる。
    ///
    /// # 契約
    /// - 拒む: [`Preprocessing::finish`] の拒むもの。ID3DInclude の表が読めなければ access violation
    /// - 後: 閉じる呼び出しは、次に開く前か答えを渡す前に、閉じる順に行う。中身が NULL のソースは閉じない @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 答えはどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, Outcome) -> Result<Reply, End>)]
    fn advance(mut self, ctx: &mut Ctx<'_, '_, D3dcompiler>, outcome: Outcome) -> Result<Reply, End> {
        while let (Handler::Guest(object), Some(&index)) = (self.handler, outcome.closed.get(self.closed)) {
            self.closed = self.closed.saturating_add(1);
            let place = self.places.get(index).copied().ok_or(state("閉じるソース"))?;
            if place == 0 {
                continue;
            }
            self.stage = Stage::Closing(outcome);
            return self.ask(ctx, object, CLOSE, vec![Arg::Value(object), Arg::Value(place)]);
        }
        let Verdict::Open(Request { name, system, parent }) = outcome.verdict else { return self.finish(ctx, outcome) };
        match self.handler {
            Handler::Guest(object) => {
                let parent = match parent {
                    Some(index) => *self.places.get(index).ok_or(state("取り込む側のソース"))?,
                    None => 0,
                };
                let name = Arg::Block([name.as_slice(), b"\0"].concat());
                let args = vec![Arg::Value(object), Arg::Value(u32::from(system)), name, Arg::Value(parent), Arg::Block(vec![0; 4]), Arg::Block(vec![0; 4])];
                self.stage = Stage::Opening;
                self.ask(ctx, object, OPEN, args)
            }
            Handler::Standard | Handler::Absent => {
                // 標準の取り込みは、名前の書き方に関わらず、まず最初のソースのディレクトリから探す。
                let size = self.input.name.iter().rposition(|&byte| byte == b'\\').map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
                let folder = self.input.name.get(..size).absent_default(Absent::PastEnd);
                let near = [folder, &name].concat();
                self.loaded(ctx, Reading::start(Name::Narrow(near)), Some(name))
            }
        }
    }

    /// ID3DInclude `object` の、表の `slot` 番目の方法を引数 `args` で呼ぶ。
    ///
    /// # 契約
    /// - 拒む: 表が読めなければ access violation
    /// - 後: 方法の呼び出し @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32, u32, Vec<Arg>) -> Result<Reply, End>)]
    fn ask(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, object: u32, slot: u32, args: Vec<Arg>) -> Result<Reply, End> {
        match ctx.method_at(ComObject(object), slot)? {
            Ok(target) => call(ctx, Target::At(target), args, Task::Preprocess(Box::new(self))),
            Err(reply) => Ok(reply),
        }
    }

    /// 標準の取り込みを `step` へ進める。開けなければ、次は名前 `other` で探す。
    ///
    /// # 契約
    /// - 拒む: [`Preprocessing::start`] の拒むもの
    /// - 後: どちらの名前でも開けなければ、開けなかった取り込み @test(sake::guests d3dpreinc::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 名前はどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, Step, Option<Vec<u8>>) -> Result<Reply, End>)]
    fn loaded(mut self, ctx: &mut Ctx<'_, '_, D3dcompiler>, step: Step, other: Option<Vec<u8>>) -> Result<Reply, End> {
        let (step, other) = match (step, other) {
            (Step::Done(Err(_)), Some(name)) => (Reading::start(Name::Narrow(name)), None),
            (step, other) => (step, other),
        };
        match step {
            Step::Call(target, args, reading) => {
                self.stage = Stage::Loading { reading, other };
                call(ctx, target, args, Task::Preprocess(Box::new(self)))
            }
            Step::Done(read) => {
                self.places.push(0);
                self.given.push(read.ok().as_deref().map(sealed));
                self.start(ctx)
            }
        }
    }

    /// 前処理の答え `outcome` を出力先に書く。
    ///
    /// # 契約
    /// - 拒む: 作れない ID3DBlob なら `End`。出力先に書けなければ access violation
    /// - 後: 済んだときだけ答えの文を書く。誤りの文は、無ければ NULL を書く。最後のエラーは 0 @test(sake::guests d3dpremix::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 一方だけを書いて止まる
    ///
    /// 篩型で絞らない: 答えはどの値でも
    #[flux_rs::spec(fn(&Self, &mut Ctx<D3dcompiler>, Outcome) -> Result<Reply, End>)]
    fn finish(&self, ctx: &mut Ctx<'_, '_, D3dcompiler>, outcome: Outcome) -> Result<Reply, End> {
        ctx.set_last_error(WinError::SUCCESS)?;
        let (answer, silent) = match outcome.verdict {
            Verdict::Done(text) => {
                if let Err(reply) = blob::put(ctx, self.code, &text)? {
                    return Ok(reply);
                }
                (S_OK, false)
            }
            Verdict::Made { result, code } => {
                // 容器の出力先は、文の出力先と違って省ける
                if let Some(code) = code
                    && self.code.get() != 0
                    && let Err(reply) = blob::put(ctx, self.code, &code)?
                {
                    return Ok(reply);
                }
                (result, false)
            }
            Verdict::Defines => (BAD_DEFINES, false),
            Verdict::Failed => (E_FAIL, false),
            Verdict::Invalid => (E_INVALIDARG, true),
            Verdict::Long => (failure(INSUFFICIENT_BUFFER), true),
            Verdict::Open(_) => return Err(state("取り込みの済んでいない前処理")),
        };
        if self.errors.get() == 0 {
            return Ok(Reply::Return(answer));
        }
        let written = if silent || outcome.errors.is_empty() {
            ctx.write_or_raise(self.errors, &[0; 4])?
        } else {
            blob::put(ctx, self.errors, &[outcome.errors.as_slice(), b"\0"].concat())?
        };
        Ok(match written {
            Ok(()) => Reply::Return(answer),
            Err(reply) => reply,
        })
    }
}

/// 名前が NULL のものまで並ぶマクロの表 `at`。
///
/// # 契約
/// - 拒む: 読めなければ access violation の答え
/// - 後: 名前と値の組。表が NULL なら無い @test(sake::guests d3dpremix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
///
/// 篩型で絞らない: 番地はどの値でも (読めなければ拒む)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, u32) -> Result<Result<Vec<(Vec<u8>, Vec<u8>)>, Reply>, End>)]
fn macros(ctx: &mut Ctx<'_, '_, D3dcompiler>, at: u32) -> Result<Result<Vec<(Vec<u8>, Vec<u8>)>, Reply>, End> {
    let (mut at, mut list) = (at, Vec::new());
    while at != 0 {
        let [name, value] = match ctx.read_or_raise::<[u32; 2]>(Va::new(at))? {
            Ok(words) => words,
            Err(reply) => return Ok(Err(reply)),
        };
        if name == 0 {
            break;
        }
        let (name, value) = match (c_text(ctx, name)?, c_text(ctx, value)?) {
            (Ok(name), Ok(value)) => (name, value),
            (Err(reply), _) | (_, Err(reply)) => return Ok(Err(reply)),
        };
        list.push((name, value));
        at = at.wrapping_add(8);
    }
    Ok(Ok(list))
}

/// D3DPreprocess — 高水準シェーダー言語のソースを前処理する。
///
/// # 契約
/// - 拒む: Windows の答えの決まらないソースは `Unsupported`。読めない引数は access violation
/// - 後: NULL のソースか出力先は E_INVALIDARG で何も変えない。他は前処理の答え ([`Preprocessing::finish`]) @test(sake::guests d3dpremix::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Va, Va, Va, Va, Va)) -> Result<Reply, End>)]
fn d3d_preprocess(ctx: &mut Ctx<'_, '_, D3dcompiler>, (source, size, name, defines, include, code, errors): (Va, DataLength, Va, Va, Va, Va, Va)) -> Result<Reply, End> {
    if source.get() == 0 || code.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let source = match bytes(ctx, source.get(), size.0).or_raise(ctx.at())? {
        Ok(source) => sealed(&source),
        Err(reply) => return Ok(reply),
    };
    let given = Given { name: name.get(), defines: defines.get(), include: include.get(), code, errors };
    begin(ctx, Goal::Text, source, b"<memory>".to_vec(), given)
}

/// ソース `source` から `goal` を作る仕事を、引数 `given` で始める。名前が NULL なら `nameless` を名前にする。
///
/// # 契約
/// - 拒む: 名前かマクロを読めなければ access violation
/// - 後: ソースの完全な名前を求める呼び出し @test(sake::guests d3dpremix::the_default_host_matches_windows) @test(sake::guests d3dcompargs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Goal, Rc<[u8]>, Vec<u8>, Given) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, D3dcompiler>, goal: Goal, source: Rc<[u8]>, nameless: Vec<u8>, given: Given) -> Result<Reply, End> {
    let Given { name, defines, include, code, errors } = given;
    let name = match if name == 0 { Ok(nameless) } else { c_text(ctx, name)? } {
        Ok(name) => name,
        Err(reply) => return Ok(reply),
    };
    let defines = match macros(ctx, defines)? {
        Ok(defines) => defines,
        Err(reply) => return Ok(reply),
    };
    let handler = match include {
        0 => Handler::Absent,
        STANDARD => Handler::Standard,
        object => Handler::Guest(object),
    };
    let input = Input { source, name: Vec::new(), defines, handler: handler != Handler::Absent };
    let task = Preprocessing { input, handler, code, errors, goal, given: Vec::new(), places: Vec::new(), closed: 0, stage: Stage::Naming };
    let args = vec![Arg::Block([name.as_slice(), b"\0"].concat()), Arg::Value(NAME_ROOM), Arg::Block(vec![0; host_len(NAME_ROOM)]), Arg::Value(0)];
    call(ctx, Target::Kernel("GetFullPathNameA"), args, Task::Preprocess(Box::new(task)))
}

impl From<sake_shader::preprocess::Refusal> for super::cases::D3dcompilerCase {
    fn from(refusal: sake_shader::preprocess::Refusal) -> Self {
        match refusal {
            sake_shader::preprocess::Refusal::DeepDirective => super::cases::D3dcompilerCase::DeepDirective,
            sake_shader::preprocess::Refusal::DeepMacro => super::cases::D3dcompilerCase::DeepMacro,
            sake_shader::preprocess::Refusal::EndlessMacro => super::cases::D3dcompilerCase::EndlessMacro,
            sake_shader::preprocess::Refusal::RedefinedCall => super::cases::D3dcompilerCase::RedefinedCall,
            sake_shader::preprocess::Refusal::TornString => super::cases::D3dcompilerCase::TornString,
        }
    }
}

impl From<sake_hlsl::Refusal> for super::cases::D3dcompilerCase {
    fn from(refusal: sake_hlsl::Refusal) -> Self {
        match refusal {
            sake_hlsl::Refusal::Preprocess(refusal) => Self::from(refusal),
            sake_hlsl::Refusal::ShaderAssembly => Self::ShaderAssembly,
            sake_hlsl::Refusal::ShaderTarget => Self::ShaderTarget,
            sake_hlsl::Refusal::ShaderFlags => Self::ShaderFlags,
            sake_hlsl::Refusal::ResourceValue => Self::ResourceValue,
            sake_hlsl::Refusal::ResourceWrite => Self::ResourceWrite,
            sake_hlsl::Refusal::ConstantWrite => Self::ConstantWrite,
            sake_hlsl::Refusal::TextureStatus => Self::TextureStatus,
            sake_hlsl::Refusal::TextureMethod => Self::TextureMethod,
            sake_hlsl::Refusal::TextureBuffer => Self::TextureBuffer,
            sake_hlsl::Refusal::GroupShared => Self::GroupShared,
            sake_hlsl::Refusal::ManyRegisters => Self::ManyRegisters,
            sake_hlsl::Refusal::LargeNumber => Self::LargeNumber,
            sake_hlsl::Refusal::LostValue => Self::LostValue,
            sake_hlsl::Refusal::SmallOrLargeNumber => Self::SmallOrLargeNumber,
            sake_hlsl::Refusal::RootSignature => Self::RootSignature,
            sake_hlsl::Refusal::ClipPlanes => Self::ClipPlanes,
            sake_hlsl::Refusal::ShaderIntrinsic => Self::ShaderIntrinsic,
            sake_hlsl::Refusal::VertexSample => Self::VertexSample,
        }
    }
}
