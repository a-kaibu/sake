//! 検査の段階と報告。

use super::*;

/// 検査の段階。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Phase {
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
pub(in crate::d3d9) struct Validator {
    /// 報告の関数。
    pub(super) report: u32,
    /// 報告の関数に渡す値。
    pub(super) context: u32,
    /// 段階。
    pub(super) phase: Phase,
}

/// 報告の関数に渡す一つの報告。
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Report {
    /// ファイルの名前と行。
    pub(super) place: (u32, u32),
    /// 旗。
    pub(super) flags: u32,
    /// 誤りの番号。
    pub(super) id: u32,
    /// 文。
    pub(super) text: String,
}

impl Report {
    /// 命令の場所が `place` の誤り `fault` の報告。`line` はファイルの名前の無い報告の行。
    ///
    /// # 契約
    /// - 後: 命令の誤りは命令の場所、語とシェーダー全体の誤りは NULL の名前と `line`。旗は場所と、限りを超えたか @test(sake::guests d3d9rule::the_default_host_matches_windows)
    pub(super) fn new(place: (u32, u32), line: u32, fault: Fault) -> Report {
        let (place, flags) = match fault.place {
            Place::Instruction => (place, INSTRUCTION),
            Place::Word => ((0, line), INSTRUCTION),
            Place::Shader => ((0, line), SHADER),
        };
        Report { place, flags: if fault.limit { flags | LIMIT } else { flags }, id: fault.id, text: fault.text }
    }
}

/// 一つの呼び出しの報告と答え。
pub(super) type Answer = (Vec<Report>, u32);
