//! シェーダーの検査器 (IDirect3DShaderValidator9) の段階と、一命令ずつの検査の答え。
//!
//! Windows 実機 (guest/d3d9perf.golden):
//! - Begin から End までが一つのシェーダー。誤りのある命令も S_OK を返し、End が E_FAIL を返す。
//! - Begin の前に Instruction を呼ぶと、後の全ての呼び出しが報告無しの E_FAIL になる。
//! - 版の語が Direct3D 9 に無いと検査をやめ、後の Begin も「順が違う」と報告して E_FAIL を返す。
//! - 報告の位置は、命令の誤りはその命令のファイルの名前と行、他の誤りは NULL の名前と、そのシェーダーで前に報告していれば 0、
//!   いなければ -1 (guest/d3d9rule.golden)。
//! - 検査をやめる誤りの後の命令は報告無しの E_FAIL で、End の後の Begin も「順が違う」と報告して E_FAIL を返す
//!   (guest/d3d9rule.golden の stuck)。

use sake_save::Save;
use sake_shader::validate::{Fault, Place, Program, Step, Version, version};

use crate::common::D3D_OK;

/// E_FAIL。
const E_FAIL: u32 = 0x8000_4005;
/// ファイルの名前の無い、シェーダーで初めての報告の行。
const NO_LINE: u32 = u32::MAX;
/// 終わりの語。
const END: u32 = 0xFFFF;

/// 報告の旗: 一つの命令の誤り。
const INSTRUCTION: u32 = 2;
/// 報告の旗: シェーダー全体の誤り。
const SHADER: u32 = 6;
/// 報告の旗: 版の限りを超えた。
const LIMIT: u32 = 0x1_0000;

/// Begin に渡す、報告の関数と値。
#[derive(Clone, Copy, Debug, Save)]
pub struct Reporter {
    /// 報告の関数 (0 は無し)。
    pub report: u32,
    /// 関数に渡す値。
    pub context: u32,
}

/// 命令を書いた場所。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Origin {
    /// ファイルの名前の番地 (0 は NULL)。
    pub file: u32,
    /// 行。
    pub line: u32,
}

/// 検査の段階。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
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
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Validator {
    /// 報告の関数。
    report: u32,
    /// 報告の関数に渡す値。
    context: u32,
    /// 段階。
    phase: Phase,
}

/// 報告の関数に渡す一つの報告。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Report {
    /// ファイルの名前と行。
    pub place: Origin,
    /// 旗。
    pub flags: u32,
    /// 誤りの番号。
    pub id: u32,
    /// 文。
    pub text: String,
}

impl Report {
    /// 命令の場所が `place` の誤り `fault` の報告。`line` はファイルの名前の無い報告の行。
    ///
    /// # 契約
    /// - 後: 命令の誤りは命令の場所、語とシェーダー全体の誤りは NULL の名前と `line`。旗は場所と、限りを超えたか @test(sake::guests d3d9rule::the_default_host_matches_windows)
    fn new(place: Origin, line: u32, fault: Fault) -> Report {
        let (place, flags) = match fault.place {
            Place::Instruction => (place, INSTRUCTION),
            Place::Word => (Origin { file: 0, line }, INSTRUCTION),
            Place::Shader => (Origin { file: 0, line }, SHADER),
        };
        Report { place, flags: if fault.limit { flags | LIMIT } else { flags }, id: fault.id, text: fault.text }
    }
}

/// 一つの呼び出しの報告と答え。
pub type Answer = (Vec<Report>, u32);

impl Default for Validator {
    fn default() -> Self {
        Self::new()
    }
}

impl Validator {
    /// 作ったばかりの検査器。
    #[must_use]
    pub const fn new() -> Self {
        Validator { report: 0, context: 0, phase: Phase::Fresh }
    }

    /// Begin の渡した報告の関数と値を覚える。
    pub const fn report_to(&mut self, Reporter { report, context }: Reporter) {
        (self.report, self.context) = (report, context);
    }

    /// Begin の渡した報告の関数と値。
    #[must_use]
    pub const fn reporter(&self) -> Reporter {
        Reporter { report: self.report, context: self.context }
    }

    /// Begin の答えと次の段階。
    ///
    /// # 契約
    /// - 拒む: シェーダーの途中なら `None`
    /// - 後: シェーダーの間なら始めて S_OK。検査をやめた後と使えない後は E_FAIL @test(tests::calls_follow_the_stages) @test(sake::guests d3d9perf::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<Answer>)]
    pub fn begin(&mut self) -> Option<Answer> {
        let (next, report, value) = match &self.phase {
            Phase::Begun | Phase::Open { .. } => return None,
            Phase::Fresh | Phase::Idle => (Phase::Begun, Vec::new(), D3D_OK),
            Phase::Aborted { line } => {
                let text = "IDirect3DShaderValidator9::Begin called out of order. ::End must be called first.".to_owned();
                (Phase::Aborted { line: 0 }, vec![Report { place: Origin { file: 0, line: *line }, flags: 0, id: 0xEB, text }], E_FAIL)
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
    /// - 後: 命令を検査して S_OK。無い版か、検査をやめる誤りか、Begin の前なら E_FAIL @test(tests::calls_follow_the_stages) @test(sake::guests d3d9rule::the_default_host_matches_windows)
    /// - 失敗: 変えうる self — 命令を途中まで覚える (呼び出し元は止まる)
    #[flux_rs::spec(fn(&mut Self, Origin, &[u32]) -> Option<Answer>)]
    pub fn instruction(&mut self, place: Origin, words: &[u32]) -> Option<Answer> {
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
                        Some((vec![Report { place: Origin { file: 0, line: NO_LINE }, flags: SHADER, id: 0xDE, text }], E_FAIL))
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
    /// - 後: 誤りの無いシェーダーなら S_OK、他は E_FAIL。終わりの語が無ければその報告だけで検査をやめ、行は前の報告によらず -1 @test(tests::calls_follow_the_stages) @test(sake::guests d3d9perf::the_default_host_matches_windows)
    #[flux_rs::spec(fn(&mut Self) -> Option<Answer>)]
    pub fn end(&mut self) -> Option<Answer> {
        match &self.phase {
            Phase::Broken | Phase::Aborted { .. } => Some((Vec::new(), E_FAIL)),
            Phase::Fresh | Phase::Idle | Phase::Begun => None,
            Phase::Open { ended: false, .. } => {
                self.phase = Phase::Aborted { line: 0 };
                Some((vec![Report { place: Origin { file: 0, line: NO_LINE }, flags: 0, id: 0xF3, text: "Shader missing end token.".to_owned() }], E_FAIL))
            }
            Phase::Open { program, ended: true, wrong } => {
                let mut wrong = *wrong;
                let Step::Go(faults) = program.finish() else {
                    return None;
                };
                // 行は、前に誤りがあれば 0。終わりの報告も一つ目より後は 0 (call_undefined)。
                let mut reports = Vec::new();
                for fault in faults {
                    let line = if wrong { 0 } else { NO_LINE };
                    reports.push(Report::new(Origin { file: 0, line }, line, fault));
                    wrong = true;
                }
                let failed = wrong;
                self.phase = Phase::Idle;
                Some((reports, if failed { E_FAIL } else { D3D_OK }))
            }
        }
    }
}

pub mod calls;
#[cfg(test)]
mod tests;
