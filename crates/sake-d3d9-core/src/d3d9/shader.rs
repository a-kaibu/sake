//! 頂点とピクセルのシェーダー (IDirect3DVertexShader9・IDirect3DPixelShader9) の状態と、作れる語の列。
//!
//! 実機 (guest/d3d9make.golden) では、作れる列は、検査 (IDirect3DShaderValidator9) が誤りを一つも報告せずに終える列のうち、装置の持つ
//! 定数の外を読まないもの。だから作るときも検査と同じ規則 ([`sake_shader::validate`]) に語を順に渡す。

use sake_save::Save;
use sake_shader::validate::{Program, Stage, Step, Version, operands, version};

/// 終わりの語。
const END: u32 = 0xFFFF;
/// 一つのシェーダーの語の数の限り。規則の許す命令とコメントの長さの限りより多い。
const MOST: usize = 0x4_0000;

/// 作ったシェーダー。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub struct Shader {
    /// 装置のオブジェクト。
    device: u32,
    /// 頂点かピクセルか。
    stage: Stage,
    /// 版の語から終わりの語までの、渡された語。
    words: Vec<u32>,
}

impl Shader {
    /// 装置 `device` の、語の列 `words` のシェーダー。
    #[must_use]
    pub const fn new(device: u32, stage: Stage, words: Vec<u32>) -> Self {
        Shader { device, stage, words }
    }

    /// 装置のオブジェクト。
    #[must_use]
    pub const fn device(&self) -> u32 {
        self.device
    }

    /// 頂点かピクセルか。
    #[must_use]
    pub const fn stage(&self) -> Stage {
        self.stage
    }

    /// 版の語から終わりの語まで。
    #[must_use]
    pub const fn words(&self) -> &[u32] {
        self.words.as_slice()
    }
}

/// 語の列を最後まで読めなかった訳。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unread<E> {
    /// 語を読めない。
    Source(E),
    /// 規則も誤りも測っていない語の列。
    Unmeasured,
}

/// `next` が順に返す語から、種類 `stage` のシェーダーの語の列を読む。
///
/// # 契約
/// - 拒む: `next` の失敗は [`Unread::Source`]、規則も誤りも測っていない語は [`Unread::Unmeasured`]
/// - 後: 版の語から終わりの語まで検査の規則に合えば、読んだ全ての語。種類が違うか、誤りがあるか、装置に無い定数を読めば `None` @test(tests::accepted_words_are_the_words_read) @test(sake::guests d3d9make::the_default_host_matches_windows)
pub fn read_words<E>(stage: Stage, mut next: impl FnMut() -> Result<u32, E>) -> Result<Option<Vec<u32>>, Unread<E>> {
    let mut next = move || next().map_err(Unread::Source);
    let first = next()?;
    if Stage::from_word(first) != Some(stage) {
        return Ok(None);
    }
    let Some(Version::Known(model)) = version(first) else { return Err(Unread::Unmeasured) };
    let mut program = Program::new(model);
    let mut words = vec![first];
    let mut sound = true;
    while words.len() < MOST {
        let head = next()?;
        let start = words.len();
        words.push(head);
        let step = if head == END {
            program.finish()
        } else {
            for _ in 0..operands(model, head).ok_or(Unread::Unmeasured)? {
                words.push(next()?);
            }
            program.instruction(words.get(start..).ok_or(Unread::Unmeasured)?)
        };
        match step {
            Step::Unmeasured => return Err(Unread::Unmeasured),
            Step::Stop(_) => return Ok(None),
            Step::Go(faults) => sound = sound && faults.is_empty(),
        }
        if head == END {
            return Ok((sound && !program.beyond_device()).then_some(words));
        }
    }
    Err(Unread::Unmeasured)
}

pub mod calls;
#[cfg(test)]
mod tests;
