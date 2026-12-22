//! シェーダーの検査の窓口 (Direct3DShaderValidatorCreate9 の IDirect3DShaderValidator9)。D3DX は組み立てたシェーダーを
//! 一命令ずつここへ渡し、誤りを報告の関数で受け取る。
//!
//! Windows 実機 (guest/d3d9perf.golden):
//! - Begin から End までが一つのシェーダー。誤りのある命令も S_OK を返し、End が E_FAIL を返す。
//! - Begin の前に Instruction を呼ぶと、後の全ての呼び出しが報告無しの E_FAIL になる。
//! - 版の語が Direct3D 9 に無いと検査をやめ、後の Begin も「順が違う」と報告して E_FAIL を返す。
//! - 報告の位置は、命令の誤りはその命令のファイルの名前と行、他の誤りは NULL の名前と、そのシェーダーで前に報告していれば 0、
//!   いなければ -1 (guest/d3d9rule.golden)。
//! - 検査をやめる誤りの後の命令は報告無しの E_FAIL で、End の後の Begin も「順が違う」と報告して E_FAIL を返す
//!   (guest/d3d9rule.golden の stuck)。

use super::code::{Fault, Place, Program, Step, Version, version};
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

/// 検査の関数。
pub static APIS: [Api; 1] = [
    api!(D3d9, "Direct3DShaderValidatorCreate9", create_validator),
];

/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// ファイルの名前の無い、シェーダーで初めての報告の行。
const NO_LINE: u32 = u32::MAX;
/// 終わりの語。
const END: u32 = 0xFFFF;
/// 読む命令の語の数の限り (コメントの長さの限りと、その語)。
const MOST_WORDS: u32 = 0x8000;

/// 報告の旗: 一つの命令の誤り。
const INSTRUCTION: u32 = 2;
/// 報告の旗: シェーダー全体の誤り。
const SHADER: u32 = 6;
/// 報告の旗: 版の限りを超えた。
const LIMIT: u32 = 0x1_0000;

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
        program: Box<Program>,
        /// 終わりの語を受けたか。
        ended: bool,
        /// 誤りがあったか。
        wrong: bool,
    },
    /// 版が無いか、続けられない誤りがあったので検査をやめた。
    Aborted {
        /// 次の順の誤りの報告の行。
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
    /// 旗。
    flags: u32,
    /// 誤りの番号。
    id: u32,
    /// 文。
    text: String,
}

impl Report {
    /// 命令の場所が `place` の誤り `fault` の報告。`line` はファイルの名前の無い報告の行。
    ///
    /// # 契約
    /// - 後: 命令の誤りは命令の場所、語とシェーダー全体の誤りは NULL の名前と `line`。旗は場所と、限りを超えたか @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 場所はどの値でも (渡すだけ)
    #[flux_rs::spec(fn((u32, u32), u32, Fault) -> Self)]
    fn new(place: (u32, u32), line: u32, fault: Fault) -> Report {
        let (place, flags) = match fault.place {
            Place::Instruction => (place, INSTRUCTION),
            Place::Word => ((0, line), INSTRUCTION),
            Place::Shader => ((0, line), SHADER),
        };
        Report { place, flags: if fault.limit { flags | LIMIT } else { flags }, id: fault.id, text: fault.text }
    }
}

/// 一つの呼び出しの報告と答え。
type Answer = (Vec<Report>, u32);

impl Validator {
    /// 答え `value` を返す。報告 `reports` があれば先に報告の関数を順に呼ぶ。
    ///
    /// # 契約
    /// - 後: 報告ごとに (名前、行、旗、番号、文、値) を渡す呼び返しの後で `value`、無いか報告の関数が NULL なら `value` @test(sake::guests d3d9rule::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (渡すだけ)
    #[flux_rs::spec(fn(&Self, Vec<Report>, u32) -> Reply)]
    fn answer(&self, reports: Vec<Report>, value: u32) -> Reply {
        if self.report == 0 {
            return Reply::Return(value);
        }
        let calls = reports.into_iter().map(|report| {
            let mut text = report.text.into_bytes();
            text.push(0);
            vec![Arg::Value(report.place.0), Arg::Value(report.place.1), Arg::Value(report.flags), Arg::Value(report.id), Arg::Block(text), Arg::Value(self.context)]
        });
        reported(self.report, calls.collect(), value)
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
    #[flux_rs::spec(fn(&mut Self) -> Option<Answer>)]
    fn begin(&mut self) -> Option<Answer> {
        let (next, report, value) = match &self.phase {
            Phase::Begun | Phase::Open { .. } => return None,
            Phase::Fresh | Phase::Idle => (Phase::Begun, Vec::new(), D3D_OK),
            Phase::Aborted { line } => {
                let text = "IDirect3DShaderValidator9::Begin called out of order. ::End must be called first.".to_owned();
                (Phase::Aborted { line: 0 }, vec![Report { place: (0, *line), flags: 0, id: 0xEB, text }], E_FAIL)
            }
            Phase::Broken => (Phase::Broken, Vec::new(), E_FAIL),
        };
        self.phase = next;
        Some((report, value))
    }

    /// 命令 `words` (場所 `place`) の答えと次の段階。
    ///
    /// # 契約
    /// - 拒む: シェーダーの終わった後か、規則も誤りも測っていない語なら `None`
    /// - 後: 命令を検査して S_OK。無い版か、検査をやめる誤りか、Begin の前なら E_FAIL @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — 命令を途中まで覚える (呼び出し元は止まる)
    ///
    /// 篩型で絞らない: ゲストの語はどの値でも (検査するだけ)
    #[flux_rs::spec(fn(&mut Self, (u32, u32), &[u32]) -> Option<Answer>)]
    fn instruction(&mut self, place: (u32, u32), words: &[u32]) -> Option<Answer> {
        match &mut self.phase {
            Phase::Fresh => {
                self.phase = Phase::Broken;
                Some((Vec::new(), E_FAIL))
            }
            Phase::Broken | Phase::Aborted { .. } => Some((Vec::new(), E_FAIL)),
            Phase::Idle | Phase::Open { ended: true, .. } => None,
            Phase::Begun => {
                let &[word] = words else {
                    return None;
                };
                match version(word)? {
                    Version::Known(model) => {
                        self.phase = Phase::Open { program: Box::new(Program::new(model)), ended: false, wrong: false };
                        Some((Vec::new(), D3D_OK))
                    }
                    Version::AbsentPixel { major, minor } => {
                        self.phase = Phase::Aborted { line: NO_LINE };
                        let text = format!("Version Token: Shader version ps_{major}_{minor} is not supported. Aborting pixel shader validation.");
                        Some((vec![Report { place: (0, NO_LINE), flags: SHADER, id: 0xDE, text }], E_FAIL))
                    }
                }
            }
            Phase::Open { ended, .. } if words == [END] => {
                *ended = true;
                Some((Vec::new(), D3D_OK))
            }
            Phase::Open { program, wrong, .. } => {
                let line = if *wrong { 0 } else { NO_LINE };
                match program.instruction(words) {
                    Step::Go(faults) => {
                        *wrong |= !faults.is_empty();
                        Some((faults.into_iter().map(|fault| Report::new(place, line, fault)).collect(), D3D_OK))
                    }
                    Step::Stop(fault) => {
                        self.phase = Phase::Aborted { line: NO_LINE };
                        Some((vec![Report::new(place, line, fault)], E_FAIL))
                    }
                    Step::Unmeasured => None,
                }
            }
        }
    }

    /// End の答えと次の段階。
    ///
    /// # 契約
    /// - 拒む: 始めていないか、版の語の前か、測っていない終わり方なら `None`
    /// - 後: 誤りの無いシェーダーなら S_OK、他は E_FAIL。終わりの語が無ければその報告だけで検査をやめ、行は前の報告によらず -1 @test(sake::guests d3d9perf::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 整数を受け取らない (段階を見るだけ)
    #[flux_rs::spec(fn(&mut Self) -> Option<Answer>)]
    fn end(&mut self) -> Option<Answer> {
        match &self.phase {
            Phase::Broken | Phase::Aborted { .. } => Some((Vec::new(), E_FAIL)),
            Phase::Fresh | Phase::Idle | Phase::Begun => None,
            Phase::Open { ended: false, .. } => {
                self.phase = Phase::Aborted { line: 0 };
                Some((vec![Report { place: (0, NO_LINE), flags: 0, id: 0xF3, text: "Shader missing end token.".to_owned() }], E_FAIL))
            }
            Phase::Open { program, ended: true, wrong } => {
                let line = if *wrong { 0 } else { NO_LINE };
                let Step::Go(faults) = program.finish() else {
                    return None;
                };
                let failed = *wrong || !faults.is_empty();
                let reports = faults.into_iter().map(|fault| Report::new((0, line), line, fault)).collect();
                self.phase = Phase::Idle;
                Some((reports, if failed { E_FAIL } else { D3D_OK }))
            }
        }
    }
}

/// 残りの報告 `rest` の最初を報告の関数 `target` へ渡し、尽きれば `value` を返す。報告の関数の戻り値は見ない。
///
/// # 契約
/// - 後: 残りが無ければ `value`、あれば最初の引数で呼び、続きは残り @test(sake::guests d3d9rule::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番地はどの値でも (渡すだけ)
#[flux_rs::spec(fn(u32, Vec<Vec<Arg>>, u32) -> Reply)]
pub(in crate::win) fn reported(target: u32, mut rest: Vec<Vec<Arg>>, value: u32) -> Reply {
    if rest.is_empty() {
        return Reply::Return(value);
    }
    let args = rest.remove(0);
    let then = if rest.is_empty() { Then::Value(value) } else { Then::Reports { target, rest, value } };
    Reply::Call(Callback { target, args, then })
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
    Ok(Reply::Return(new_object(ctx, 1, kind)?))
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
fn step<F: FnOnce(&mut Validator) -> Option<Answer>>(ctx: &mut Ctx<'_, '_, D3d9>, api: &'static str, this: u32, step: F) -> Result<Reply, End> {
    let validator = ctx.dll_mut().validator_mut(api, this)?;
    let (reports, value) = step(validator).ok_or(unsupported(api, D3d9Case::ShaderRule))?;
    Ok(validator.answer(reports, value))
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
    let words: Vec<u32> = bytes.as_chunks::<4>().0.iter().map(|chunk| u32::from_le_bytes(*chunk)).collect();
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
