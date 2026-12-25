//! D3DCompile・D3DCompile2・D3DCompileFromFile: 引数を確かめ、ソースを読む仕事 ([`super::preprocessing`]) に翻訳を頼む。

use sake::end::End;
use sake::guest::{Va, host_len};
use sake::win::abi::Guest as _;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::{DataLength, Flags};
use sake::win::callback::Arg;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::{Reply, state as broken};
use sake_hlsl::{Entry, Halted, Order, compile, is_library, passes};
use sake_save::Save;
use sake_shader::preprocess::{Input, Naming, Outcome, State, sealed};
use sake_shader::resources::read_resources;
use std::rc::Rc;

use super::api::{E_FAIL, INVALID_CALL};
use super::cases::D3dcompilerCase;
use super::container::open;
use sake_d3d12_core::compiler::failure;
use super::files::{Name, Reading, Step};
use super::needs::{bytes, c_text, wide_ends};
use super::preprocessing::{Given, Goal, begin};
use super::task::{Target, Task, call};
use super::{D3dcompiler, blob};

/// 実装している関数。
pub static APIS: [Api; 3] = [
    api!(D3dcompiler, "D3DCompile", d3d_compile),
    api!(D3dcompiler, "D3DCompile2", d3d_compile2),
    api!(D3dcompiler, "D3DCompileFromFile", d3d_compile_from_file),
];

/// 関数の名前。
const COMPILE: &str = "D3DCompile";
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;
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
struct Rival {
    /// 番地。
    #[save(1)]
    data: Va,
    /// 大きさ。
    #[save(2)]
    size: u32,
}

impl Rival {
    /// 容器が壊れていれば、その答え。
    ///
    /// # 契約
    /// - 拒む: 書ける資源を割り当てた容器は `Unsupported`。読めなければ access violation の答え
    /// - 後: 構造が壊れていれば D3DERR_INVALIDCALL、検査和が違えば E_FAIL、正しければ `None`。頭が収まる大きさなら、全体の大きさから読む @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: 番地と大きさはどの値でも (読めなければ拒む)
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>) -> Result<Result<Option<u32>, Reply>, End>)]
    fn torn(self, ctx: &mut Ctx<'_, '_, D3dcompiler>) -> Result<Result<Option<u32>, Reply>, End> {
        if self.size >= HEAD
            && let Err(reply) = ctx.read_or_raise::<u32>(self.data.wrapping_add(TOTAL))?
        {
            return Ok(Err(reply));
        }
        let container = match open(ctx, self.data, self.size)? {
            Ok(container) => container,
            Err(Reply::Return(result)) => return Ok(Ok(Some(result))),
            Err(reply) => return Ok(Err(reply)),
        };
        if let Some(chunk) = container.find(&[*b"RDEF"])
            && read_resources(&container.body(chunk)).is_none_or(|own| own.bindings.iter().any(|binding| WRITABLE.contains(&binding.shape[0])))
        {
            return Err(unsupported("D3DCompile2", D3dcompilerCase::SecondaryData));
        }
        Ok(Ok(None))
    }
}

/// 翻訳する関数の引数。番地はゲストの番地のまま。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Asked {
    /// ソースを読む引数。
    #[save(1)]
    given: Given,
    /// 入口の関数の名前。
    #[save(2)]
    entry: u32,
    /// 対象の名前。
    #[save(3)]
    target: u32,
    /// 旗。
    #[save(4)]
    flags: u32,
    /// 効果の旗。
    #[save(5)]
    effect: u32,
    /// 比べる相手の容器。
    #[save(6)]
    rival: Option<Rival>,
}

/// 翻訳の指定。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Translation {
    /// 入口の関数の名前の番地。
    #[save(1)]
    entry: u32,
    /// 対象の名前。
    #[save(2)]
    target: Vec<u8>,
    /// 旗。
    #[save(3)]
    flags: u32,
    /// 効果の旗。
    #[save(4)]
    effect: u32,
    /// 比べる相手の容器。
    #[save(5)]
    rival: Option<Rival>,
    /// 誤りと警告の行の、ソースの名前の書き方。
    #[save(6)]
    naming: Naming,
}

impl Translation {
    /// 取り込んだソース `given` を使って、入力 `input` を翻訳した答え。
    ///
    /// # 契約
    /// - 拒む: 測っていない形のソースと [`Rival::torn`] の拒むものは `Unsupported`。入口の関数の名前が要るのに読めなければ access violation の答え
    /// - 後: 取り込みが足りなければ、頼む取り込み。ソースに誤りがあれば、入口の関数の名前は読めなくてもよい @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 読むために借りる。ゲストの状態は変えない
    ///
    /// 篩型で絞らない: ソースはどの値でも
    #[flux_rs::spec(fn(&Self, &mut Ctx<D3dcompiler>, &Input, &[Option<Rc<[u8]>>]) -> Result<Result<Outcome, Reply>, End>)]
    pub(super) fn outcome(&self, ctx: &mut Ctx<'_, '_, D3dcompiler>, input: &Input, given: &[Option<Rc<[u8]>>]) -> Result<Result<Outcome, Reply>, End> {
        let state = State::new(Rc::clone(&input.source), &input.name, given.to_vec(), input.handler);
        let name = if self.entry == 0 { Ok(Vec::new()) } else { c_text(ctx, self.entry)? };
        let entry = match &name {
            Ok(_) if self.entry == 0 => Entry::Missing,
            Ok(name) => Entry::Named(name),
            Err(_) => Entry::Unreadable,
        };
        let mut order = Order { target: &self.target, entry, flags: self.flags, effect: self.effect, torn: None, naming: self.naming, defines: &input.defines };
        // 相手は、取り込みを頼む前に一度だけ確かめる
        if let Some(rival) = self.rival
            && given.is_empty()
            && passes(&order)
        {
            order.torn = match rival.torn(ctx)? {
                Ok(torn) => torn,
                Err(reply) => return Ok(Err(reply)),
            };
        }
        match compile(state, order) {
            Ok(outcome) => Ok(Ok(outcome)),
            Err(Halted::Entry) => Ok(Err(name.err().ok_or(broken("入口の関数の名前"))?)),
            Err(Halted::Refused(case)) => Err(unsupported(COMPILE, D3dcompilerCase::from(case))),
        }
    }
}

/// ソース `source` の翻訳を、引数 `asked` で始める。名前が NULL なら `nameless` を名前にする。
///
/// # 契約
/// - 拒む: 測っていない形のソースは `Unsupported`。読み書きできない引数は access violation
/// - 後: 出力先を NULL にし、関数の集まりの対象は最後のエラーを変えずに断る。ソースが無ければ D3DERR_INVALIDCALL。他は [`begin`] の答え @test(sake::guests d3dcompargs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 出力先を NULL にした後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Source, Asked) -> Result<Reply, End>)]
fn translate(ctx: &mut Ctx<'_, '_, D3dcompiler>, source: Source, asked: Asked) -> Result<Reply, End> {
    if let Err(reply) = cleared(ctx, asked.given)? {
        return Ok(reply);
    }
    // NULL の対象の名前は、番地 0 を読む access violation になる (空の名前ではない)
    let target = match ctx.read_or_raise::<[u8; 1]>(Va::new(asked.target))? {
        Ok(_) => c_text(ctx, asked.target)?,
        Err(reply) => Err(reply),
    };
    let target = match target {
        Ok(target) => target,
        Err(reply) => return Ok(reply),
    };
    if is_library(&target) {
        if asked.given.errors.get() != 0
            && let Err(reply) = blob::put(ctx, asked.given.errors, LIBRARY)?
        {
            return Ok(reply);
        }
        return Ok(Reply::Return(INVALID_CALL));
    }
    let (text, nameless, naming) = match source {
        Source::Memory { at: 0, size } if size != 0 => {
            ctx.set_last_error(WinError::SUCCESS)?;
            return Ok(Reply::Return(INVALID_CALL));
        }
        Source::Memory { at, size } => match bytes(ctx, at, size).or_raise(ctx.at())? {
            Ok(text) => (sealed(&text), format!("Shader@0x{at:08X}").into_bytes(), Naming::Ascii),
            Err(reply) => return Ok(reply),
        },
        Source::File { text, name } => (sealed(&text), name.into_iter().take_while(|&byte| byte != 0).collect(), Naming::Whole),
    };
    let goal = Goal::Shader(Translation { entry: asked.entry, target, flags: asked.flags, effect: asked.effect, rival: asked.rival, naming });
    begin(ctx, goal, text, nameless, asked.given)
}

/// 出力先を NULL にする。NULL の出力先には書かない。
///
/// # 契約
/// - 拒む: 書けなければ access violation の答え
/// - 後: 二つの出力先が NULL @test(sake::guests d3dcompargs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 一方だけを書いて止まる
///
/// 篩型で絞らない: 番地はどの値でも
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, Given) -> Result<Result<(), Reply>, End>)]
fn cleared(ctx: &mut Ctx<'_, '_, D3dcompiler>, given: Given) -> Result<Result<(), Reply>, End> {
    for out in [given.code, given.errors] {
        if out.get() != 0
            && let Err(reply) = ctx.write_or_raise(out, &[0; 4])?
        {
            return Ok(Err(reply));
        }
    }
    Ok(Ok(()))
}

/// 翻訳するソース。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Source {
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
///
/// # 契約
/// - 拒む: 測っていない形のソース・旗・対象は `Unsupported`。読み書きできない引数は access violation
/// - 後: 容器と誤りの文を書き、最後のエラーを 0 にする @test(sake::guests d3dcompargs::the_default_host_matches_windows) @test(sake::guests d3dcompile::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Va, Va, Va, Va, Va, Flags, Flags, Va, Va)) -> Result<Reply, End>)]
fn d3d_compile(ctx: &mut Ctx<'_, '_, D3dcompiler>, (at, size, name, defines, include, entry, target, flags, effect, code, errors): (Va, DataLength, Va, Va, Va, Va, Va, Flags, Flags, Va, Va)) -> Result<Reply, End> {
    let given = Given { name: name.get(), defines: defines.get(), include: include.get(), code, errors };
    translate(ctx, Source::Memory { at: at.get(), size: size.0 }, Asked { given, entry: entry.get(), target: target.get(), flags: flags.0, effect: effect.0, rival: None })
}

/// D3DCompile2 — 比べる相手の容器を渡せる D3DCompile。
///
/// # 契約
/// - 拒む: 書ける資源を割り当てた容器を相手に渡せば `Unsupported`。他は [`d3d_compile`] の拒むもの
/// - 後: 知らない旗か、旗の無い相手か、相手の無い大きさは、出力先を NULL にして E_INVALIDARG で、最後のエラーは変えない。壊れた相手は、旗と対象を確かめた後、ソースを調べる前に、内部の誤りで断る。他は [`d3d_compile`] の答え @test(sake::guests d3dcompargs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, DataLength, Va, Va, Va, Va, Va, Flags, Flags, Flags, Va, DataLength, Va, Va)) -> Result<Reply, End>)]
fn d3d_compile2(
    ctx: &mut Ctx<'_, '_, D3dcompiler>,
    (at, size, name, defines, include, entry, target, flags, effect, secondary, data, data_size, code, errors): (Va, DataLength, Va, Va, Va, Va, Va, Flags, Flags, Flags, Va, DataLength, Va, Va),
) -> Result<Reply, End> {
    let given = Given { name: name.get(), defines: defines.get(), include: include.get(), code, errors };
    let (secondary, data, data_size) = (secondary.0, data.get(), data_size.0);
    if secondary & !SECONDARY != 0 || (data != 0 && secondary == 0) || (data == 0 && data_size != 0) {
        return Ok(match cleared(ctx, given)? {
            Ok(()) => Reply::Return(E_INVALIDARG),
            Err(reply) => reply,
        });
    }
    let rival = (data != 0).then_some(Rival { data: Va::new(data), size: data_size });
    translate(ctx, Source::Memory { at: at.get(), size: size.0 }, Asked { given, entry: entry.get(), target: target.get(), flags: flags.0, effect: effect.0, rival })
}

/// D3DCompileFromFile の待っていること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
enum Filing {
    /// ANSI にした名前の長さ。
    #[save(1)]
    Length,
    /// ANSI にした名前。
    #[save(2)]
    Name,
    /// ファイルの中身。
    #[save(3)]
    Load(#[save(1)] Reading),
}

/// D3DCompileFromFile の途中。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct FromFile {
    /// UTF-16 の名前の番地。
    #[save(1)]
    wide: u32,
    /// ANSI にした名前。
    #[save(2)]
    name: Vec<u8>,
    /// 引数。
    #[save(3)]
    asked: Asked,
    /// 待っていること。
    #[save(4)]
    filing: Filing,
}

impl FromFile {
    /// 名前を ANSI の `room` バイトに変える呼び出し。
    ///
    /// # 契約
    /// - 拒む: 入口が尽きたら `Unsupported`
    /// - 後: WideCharToMultiByte の呼び出し @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 新しい入口を足した後で範囲を超えると分かる
    ///
    /// 篩型で絞らない: 大きさはどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32) -> Result<Reply, End>)]
    fn convert(self, ctx: &mut Ctx<'_, '_, D3dcompiler>, room: u32) -> Result<Reply, End> {
        let to = if room == 0 { Arg::Value(0) } else { Arg::Block(vec![0; host_len(room)]) };
        let args = vec![Arg::Value(0), Arg::Value(0), Arg::Value(self.wide), Arg::Value(u32::MAX), to, Arg::Value(room), Arg::Value(0), Arg::Value(0)];
        call(ctx, Target::Kernel("WideCharToMultiByte"), args, Task::Compile(Box::new(self)))
    }

    /// 待っていた関数が `result` で戻った続き。
    ///
    /// # 契約
    /// - 拒む: [`translate`] の拒むもの
    /// - 後: 名前を変えられなければ E_FAIL、読めなければ Win32 のエラーの HRESULT で、どちらも出力先は元のまま。読めれば [`translate`] の答え @test(sake::guests d3dcompargs::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 途中で止まる
    ///
    /// 篩型で絞らない: 値はどの値でも
    #[flux_rs::spec(fn(Self, &mut Ctx<D3dcompiler>, u32, &[Vec<u8>]) -> Result<Reply, End>)]
    pub(super) fn returned(mut self, ctx: &mut Ctx<'_, '_, D3dcompiler>, result: u32, contents: &[Vec<u8>]) -> Result<Reply, End> {
        let step = match self.filing {
            Filing::Length | Filing::Name if result == 0 => return Ok(Reply::Return(E_FAIL)),
            Filing::Length => {
                self.filing = Filing::Name;
                return self.convert(ctx, result);
            }
            Filing::Name => {
                self.name.clone_from(contents.last().ok_or(broken("ANSI の名前"))?);
                Reading::start(Name::Wide(self.wide))
            }
            Filing::Load(reading) => reading.returned(ctx, result, contents)?,
        };
        match step {
            Step::Call(target, args, reading) => {
                self.filing = Filing::Load(reading);
                call(ctx, target, args, Task::Compile(Box::new(self)))
            }
            Step::Done(Ok(text)) => translate(ctx, Source::File { text, name: self.name }, self.asked),
            Step::Done(Err(error)) => Ok(Reply::Return(failure(error))),
        }
    }
}

/// D3DCompileFromFile — ファイルのソースを翻訳する。
///
/// # 契約
/// - 拒む: [`FromFile::returned`] の拒むもの
/// - 後: 名前を ANSI にし、読む者だけを許して開き、全体を読んでから翻訳する。読めない名前は access violation @test(sake::guests d3dcompargs::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3dcompiler>, (Va, Va, Va, Va, Va, Flags, Flags, Va, Va)) -> Result<Reply, End>)]
fn d3d_compile_from_file(ctx: &mut Ctx<'_, '_, D3dcompiler>, (wide, defines, include, entry, target, flags, effect, code, errors): (Va, Va, Va, Va, Va, Flags, Flags, Va, Va)) -> Result<Reply, End> {
    let wide = wide.get();
    if let Err(raised) = wide_ends(ctx, wide)? {
        return Ok(raised);
    }
    let asked = Asked { given: Given { name: 0, defines: defines.get(), include: include.get(), code, errors }, entry: entry.get(), target: target.get(), flags: flags.0, effect: effect.0, rival: None };
    FromFile { wide, name: Vec::new(), asked, filing: Filing::Length }.convert(ctx, 0)
}
