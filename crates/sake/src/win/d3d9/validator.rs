//! シェーダーの検査の窓口 (Direct3DShaderValidatorCreate9 の IDirect3DShaderValidator9)。D3DX は組み立てたシェーダーを
//! 一命令ずつここへ渡し、誤りを報告の関数で受け取る。
//!
//! Windows 実機 (guest/d3d9perf.golden):
//! - Begin から End までが一つのシェーダー。誤りのある命令も S_OK を返し、End が E_FAIL を返す。
//! - Begin の前に Instruction を呼ぶと、後の全ての呼び出しが報告無しの E_FAIL になる。
//! - 版の語が Direct3D 9 に無いと検査をやめ、後の Begin も「順が違う」と報告して E_FAIL を返す。
//! - 報告の位置は、命令の誤りはその命令のファイルの名前と行、シェーダー全体の誤りは NULL の名前と、宣言と定義でない命令が
//!   あれば 0、無ければ -1。

mod rules;

use super::object::{Kind, new_object};
use super::{D3D_OK, D3d9};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::api::{Api, api, unsupported};
use crate::win::callback::{Arg, Callback, Then};
use crate::win::cases::D3d9Case;
use crate::win::ctx::Ctx;
use rules::{Program, Verdict, Version};

/// 検査の関数。
pub static APIS: [Api; 1] = [
    api!(D3d9, "Direct3DShaderValidatorCreate9", create_validator),
];

/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// 宣言と定義でない命令の無いシェーダー全体の報告の行。
const NO_LINE: u32 = u32::MAX;
/// 終わりの語。
const END: u32 = 0xFFFF;
/// 読む命令の語の数の限り (コメントの長さの限りと、その語)。
const MOST_WORDS: u32 = 0x8000;

/// 報告の種類の旗。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scope {
    /// 呼び出しの順の誤り。
    Calls,
    /// 一つの命令の誤り。
    Instruction,
    /// シェーダー全体の誤り。
    Shader,
}

/// 検査の段階。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Phase {
    /// 作ったばかり。
    Fresh,
    /// シェーダーの間。
    Idle,
    /// Begin の後で、版の語の前。
    Begun,
    /// シェーダーの途中。
    Open {
        /// 今までの命令。
        program: Program,
        /// 終わりの語を受けたか。
        ended: bool,
        /// 誤りがあったか。
        wrong: bool,
    },
    /// 版が無いので検査をやめた。
    Aborted {
        /// 次の報告の行。
        line: u32,
    },
    /// Begin の前に呼ばれたので、もう使えない。
    Broken,
}

/// IDirect3DShaderValidator9 の状態。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Validator {
    /// 報告の関数。
    report: u32,
    /// 報告の関数に渡す値。
    context: u32,
    /// 段階。
    phase: Phase,
}

/// 報告の関数に渡す一つの報告。
#[derive(Debug, PartialEq, Eq)]
struct Report {
    /// ファイルの名前と行。
    place: (u32, u32),
    /// 種類。
    scope: Scope,
    /// 誤りの番号。
    id: u32,
    /// 文。
    text: String,
}

impl Validator {
    /// 答え `value` を返す。報告 `report` があれば先に報告の関数を呼ぶ。
    ///
    /// # 契約
    /// - 後: 報告があれば (名前、行、旗、番号、文、値) を渡す呼び返しの後で `value`、無いか報告の関数が NULL なら `value` @test(sake::guests d3d9perf::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (渡すだけ)
    #[flux_rs::spec(fn(&Self, Option<Report>, u32) -> Reply)]
    fn answer(&self, report: Option<Report>, value: u32) -> Reply {
        let Some(report) = report.filter(|_| self.report != 0) else {
            return Reply::Return(value);
        };
        let flags = match report.scope {
            Scope::Calls => 0,
            Scope::Instruction => 2,
            Scope::Shader => 6,
        };
        let mut text = report.text.into_bytes();
        text.push(0);
        let args = vec![Arg::Value(report.place.0), Arg::Value(report.place.1), Arg::Value(flags), Arg::Value(report.id), Arg::Block(text), Arg::Value(self.context)];
        Reply::Call(Callback { target: self.report, args, then: Then::Value(value) })
    }

    /// Begin の答えと次の段階。
    ///
    /// # 契約
    /// - 拒む: シェーダーの途中なら `None`
    /// - 後: シェーダーの間なら始めて S_OK。検査をやめた後と使えない後は E_FAIL @test(sake::guests d3d9perf::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らない (段階を見るだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<(Option<Report>, u32)>)]
    fn begin(&mut self) -> Option<(Option<Report>, u32)> {
        let (next, report, value) = match &self.phase {
            Phase::Begun | Phase::Open { .. } => return None,
            Phase::Fresh | Phase::Idle => (Phase::Begun, None, D3D_OK),
            Phase::Aborted { line } => {
                let text = "IDirect3DShaderValidator9::Begin called out of order. ::End must be called first.".to_owned();
                (Phase::Aborted { line: 0 }, Some(Report { place: (0, *line), scope: Scope::Calls, id: 0xEB, text }), E_FAIL)
            }
            Phase::Broken => (Phase::Broken, None, E_FAIL),
        };
        self.phase = next;
        Some((report, value))
    }

    /// 命令 `words` (場所 `place`) の答えと次の段階。
    ///
    /// # 契約
    /// - 拒む: シェーダーの終わった後か、規則も誤りも測っていない語なら `None`
    /// - 後: 命令を検査して S_OK。無い版か Begin の前なら E_FAIL @test(sake::guests d3d9perf::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 命令を途中まで覚える (呼び出し元は止まる)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, (u32, u32), &[u32]) -> Option<(Option<Report>, u32)>)]
    fn instruction(&mut self, place: (u32, u32), words: &[u32]) -> Option<(Option<Report>, u32)> {
        match &mut self.phase {
            Phase::Fresh => {
                self.phase = Phase::Broken;
                Some((None, E_FAIL))
            }
            Phase::Broken | Phase::Aborted { .. } => Some((None, E_FAIL)),
            Phase::Idle | Phase::Open { ended: true, .. } => None,
            Phase::Begun => {
                let &[word] = words else {
                    return None;
                };
                match rules::version(word)? {
                    Version::Known(model) => {
                        self.phase = Phase::Open { program: Program::new(model), ended: false, wrong: false };
                        Some((None, D3D_OK))
                    }
                    Version::AbsentPixel { major, minor } => {
                        self.phase = Phase::Aborted { line: NO_LINE };
                        let text = format!("Version Token: Shader version ps_{major}_{minor} is not supported. Aborting pixel shader validation.");
                        Some((Some(Report { place: (0, NO_LINE), scope: Scope::Shader, id: 0xDE, text }), E_FAIL))
                    }
                }
            }
            Phase::Open { ended, .. } if words == [END] => {
                *ended = true;
                Some((None, D3D_OK))
            }
            Phase::Open { program, wrong, .. } => match program.instruction(words) {
                Verdict::Valid => Some((None, D3D_OK)),
                Verdict::Wrong { id, text } => {
                    *wrong = true;
                    Some((Some(Report { place, scope: Scope::Instruction, id, text }), D3D_OK))
                }
                Verdict::Unmeasured => None,
            },
        }
    }

    /// End の答えと次の段階。
    ///
    /// # 契約
    /// - 拒む: 始めていないか、終わりの語の前か、測っていない終わり方なら `None`
    /// - 後: 誤りの無いシェーダーなら S_OK、他は E_FAIL @test(sake::guests d3d9perf::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らない (段階を見るだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<(Option<Report>, u32)>)]
    fn end(&mut self) -> Option<(Option<Report>, u32)> {
        match &self.phase {
            Phase::Broken | Phase::Aborted { .. } => Some((None, E_FAIL)),
            Phase::Fresh | Phase::Idle | Phase::Begun | Phase::Open { ended: false, .. } => None,
            Phase::Open { program, ended: true, wrong } => {
                let line = if program.body { 0 } else { NO_LINE };
                let (report, failed) = match program.finish() {
                    Verdict::Valid => (None, *wrong),
                    Verdict::Wrong { id, text } => (Some(Report { place: (0, line), scope: Scope::Shader, id, text }), true),
                    Verdict::Unmeasured => return None,
                };
                self.phase = Phase::Idle;
                Some((report, if failed { E_FAIL } else { D3D_OK }))
            }
        }
    }
}

/// Direct3DShaderValidatorCreate9。
///
/// # 契約
/// - 拒む: 尽きた資源なら `End`
/// - 後: 参照 1 の新しい IDirect3DShaderValidator9 @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — COM の区画を足す途中で資源が尽きて止まる
#[flux_rs::spec(fn(&mut Ctx<D3d9>, ()) -> Result<Reply, End>)]
fn create_validator(ctx: &mut Ctx<'_, '_, D3d9>, (): ()) -> Result<Reply, End> {
    let kind = Kind::Validator(Box::new(Validator { report: 0, context: 0, phase: Phase::Fresh }));
    Ok(Reply::Return(new_object(ctx, &super::vtables::IDIRECT3DSHADERVALIDATOR9, 1, kind)?))
}

/// 検査の一段 `step` を行って答える。
///
/// # 契約
/// - 拒む: IDirect3DShaderValidator9 でないか、`step` が測っていないと答えれば `End`
/// - 後: `step` の報告と答え
/// - 変える: ctx
/// - 失敗: 変えうる ctx — `step` の途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, &str, u32, F) -> Result<Reply, End>)]
fn step<F: FnOnce(&mut Validator) -> Option<(Option<Report>, u32)>>(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, step: F) -> Result<Reply, End> {
    let validator = ctx.dll_mut().validator_mut(api, this)?;
    let (report, value) = step(validator).ok_or(unsupported(api, D3d9Case::ShaderRule))?;
    Ok(validator.answer(report, value))
}

/// IDirect3DShaderValidator9::Begin。旗 (最後の引数) は答えを変えない。
///
/// # 契約
/// - 拒む: IDirect3DShaderValidator9 でないか、シェーダーの途中なら `End`
/// - 後: 報告の関数と値を覚えて [`Validator::begin`] の答え @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 報告の関数を覚えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn begin(ctx: &mut Ctx<'_, '_, D3d9>, (this, report, context, _flags): (u32, u32, u32, u32)) -> Result<Reply, End> {
    step(ctx, "IDirect3DShaderValidator9::Begin", this, |validator| {
        (validator.report, validator.context) = (report, context);
        validator.begin()
    })
}

/// IDirect3DShaderValidator9::Instruction。
///
/// # 契約
/// - 拒む: IDirect3DShaderValidator9 でない、読めない語、規則も誤りも測っていない命令なら `End`
/// - 後: [`Validator::instruction`] の答え @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 命令を覚えた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32, u32, u32, u32, u32)) -> Result<Reply, End>)]
pub(super) fn instruction(ctx: &mut Ctx<'_, '_, D3d9>, (this, file, line, from, count): (u32, u32, u32, u32, u32)) -> Result<Reply, End> {
    const API: &str = "IDirect3DShaderValidator9::Instruction";
    let count = usize::try_from(count.min(MOST_WORDS)).map_err(|_| unsupported(API, D3d9Case::ShaderRule))?;
    let mut bytes = vec![0; count.saturating_mul(4)];
    abi::read_into(ctx.process(), ctx.env(), Va::new(from), &mut bytes).or_unsupported(API, D3d9Case::UnreadableArgs)?;
    let words: Vec<u32> = bytes.chunks_exact(4).filter_map(|chunk| chunk.first_chunk()).map(|chunk| u32::from_le_bytes(*chunk)).collect();
    step(ctx, API, this, |validator| validator.instruction((file, line), &words))
}

/// IDirect3DShaderValidator9::End。
///
/// # 契約
/// - 拒む: IDirect3DShaderValidator9 でないか、測っていない終わり方なら `End`
/// - 後: [`Validator::end`] の答え @test(sake::guests d3d9perf::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`step`] と同じ
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<D3d9>, (u32,)) -> Result<Reply, End>)]
pub(super) fn end(ctx: &mut Ctx<'_, '_, D3d9>, (this,): (u32,)) -> Result<Reply, End> {
    step(ctx, "IDirect3DShaderValidator9::End", this, Validator::end)
}
