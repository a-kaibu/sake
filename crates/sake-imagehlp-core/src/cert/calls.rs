//! ImageGetCertificateHeader・ImageGetCertificateData・ImageEnumerateCertificates・ImageAddCertificate・ImageRemoveCertificate。
//!
//! 全て Windows 実機 (guest/imagecert.golden) で測った。像の読み方と書き換えは [`super`]。
//! 関数はファイルの全体を読んでから答え ([`Question::answer`])、足すのと外すのは新しい中身を書き、短くなれば長さを切る。失敗は
//! ファイルの位置を動かさず、成功した足すと外すは位置を新しい終わりにする。

mod questions;
#[cfg(test)]
mod tests;

pub use questions::{Add, Data, Enumerate, Header, Remove};

use core::fmt::Debug;
use core::marker::PhantomData;

use sake_kernel32_core::handles::FileKey;
use sake_save::Save;
use sake_winapi::args::Handle;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::PortableArgs;
use sake_winapi::step::{Answer, Halt, Operation, Step};
use sake_winfiles::rework::{Act, Rework, Reworking};
use sake_winfiles::whole::Unread;

use super::Image;
use crate::cases::ImagehlpCase;
use crate::opened::{INVALID, Purpose, opened, refused, settled};

/// 像のファイルに聞くこと。
pub trait Question: Sized + Save + Clone + Debug + 'static {
    /// 関数の引数。
    type Args: PortableArgs;

    /// 引数を読み、ファイルのハンドルと聞くことにする。受けない引数は `None` (ERROR_INVALID_PARAMETER)。
    ///
    /// # Errors
    ///
    /// 触れられない番地と、測っていない引数。
    fn asked(guest: Guest<'_>, args: Self::Args) -> Result<Option<(Handle, Self)>, Halt>;

    /// 聞くことが像を書き直すか。
    fn rewrites(&self) -> bool;

    /// 読んだ像 `image` への答え。
    ///
    /// # Errors
    ///
    /// 触れられない番地と、測っていない像。
    fn answer(self, guest: Guest<'_>, image: &Image<'_>) -> Result<Said, Halt>;
}

/// 像への答え。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Said {
    /// 関数の答え。
    Now(Answer),
    /// ファイルを `file` に書き直してから答える。
    Rewrite {
        /// 新しい中身。
        file: Vec<u8>,
        /// 書き終えた後の答え。
        then: Then,
    },
}

/// 書き終えた後の答え。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Then {
    /// 書く番号 (ImageAddCertificate)。
    pub index: Option<Index>,
    /// ファイルの位置。
    pub place: Place,
    /// 失敗の答え (ERROR_INVALID_PARAMETER) か。
    pub failed: bool,
}

/// 出力先 `at` に書く項目の番号。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Index {
    /// 出力先。
    pub at: Va,
    /// 番号。
    pub number: u32,
}

/// 書き直した後のファイルの位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Place {
    /// 新しい終わり。
    End,
    /// 呼ぶ前のまま。
    Kept,
}

/// 書き直しの残り。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Rest {
    file: FileKey,
    /// 新しい長さ。
    length: u32,
    /// 終わったら動かす位置。
    position: u64,
    then: Then,
}

/// 待っている間の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Progress<Q> {
    /// 読んでいる。
    Reading {
        /// 読んでいるファイル。
        file: FileKey,
        /// 聞くこと。
        question: Q,
    },
    /// 新しい中身を書いている。前より短いので、書いた後で長さを切る。
    Shrinking(Rest),
    /// これが済めば終わる (書いているか、長さを切っている)。
    Finishing(Rest),
}

/// 書き終えたファイルの位置を決め、番号を書いて答える。
fn finished(state: &mut dyn Reworking, Rest { file, position, then, .. }: Rest) -> Result<Answer, Halt> {
    state.files().seek(file, position);
    if let Some(Index { at, number }) = then.index {
        state.guest().write(at, &number.to_le_bytes())?;
    }
    Ok(if then.failed { INVALID } else { Answer::fail(WinError::SUCCESS, 1) })
}

/// 書き直す頼みと、その続き。`before` は前の長さ。
fn rewriting<Q>(state: &mut dyn Reworking, file: FileKey, (bytes, before): (Vec<u8>, usize), then: Then) -> Result<Step<Rework, Progress<Q>>, Halt> {
    let shrinks = bytes.len() < before;
    let length = u32::try_from(bytes.len()).map_err(|_| refused(ImagehlpCase::HugeCertificateFile))?;
    if shrinks && let Some(path) = state.files().path(file).cloned() && state.mapped(&path) {
        return Err(refused(ImagehlpCase::MappedCertificateShrink));
    }
    let position = match (then.place, state.files().get(file)) {
        (Place::Kept, Some(open)) => open.position(),
        (Place::End, _) | (Place::Kept, None) => u64::from(length),
    };
    let rest = Rest { file, length, position, then };
    Ok(Step::Ask(Rework { file, act: Act::Write(bytes) }, if shrinks { Progress::Shrinking(rest) } else { Progress::Finishing(rest) }))
}

/// 像のファイルに `Q` を聞く関数。
#[derive(Clone, Copy, Debug)]
pub struct Asking<Q>(PhantomData<Q>);

impl<Q: Question> Operation for Asking<Q> {
    type State<'a> = &'a mut dyn Reworking;
    type Args = Q::Args;
    type Ask = Rework;
    type Next = Progress<Q>;

    fn start(state: Self::State<'_>, args: Q::Args) -> Result<Step<Rework, Progress<Q>>, Halt> {
        let Some((handle, question)) = Q::asked(state.guest(), args)? else { return Ok(Step::Done(INVALID)) };
        let purpose = if question.rewrites() { Purpose::Rewrites } else { Purpose::Reads };
        let Some(file) = opened(state, handle, purpose)? else { return Ok(Step::Done(INVALID)) };
        Ok(Step::Ask(Rework { file, act: Act::Read }, Progress::Reading { file, question }))
    }

    fn resume(state: Self::State<'_>, next: Progress<Q>, got: Result<Vec<u8>, Unread>) -> Result<Step<Rework, Progress<Q>>, Halt> {
        let bytes = match settled(got)? {
            Ok(bytes) => bytes,
            Err(answer) => return Ok(Step::Done(answer)),
        };
        match next {
            Progress::Reading { file, question } => {
                let Some(image) = Image::open(&bytes) else { return Ok(Step::Done(INVALID)) };
                match question.answer(state.guest(), &image)? {
                    Said::Now(answer) => Ok(Step::Done(answer)),
                    Said::Rewrite { file: rewritten, then } => rewriting(state, file, (rewritten, bytes.len()), then),
                }
            }
            Progress::Shrinking(rest) => Ok(Step::Ask(Rework { file: rest.file, act: Act::Resize(rest.length) }, Progress::Finishing(rest))),
            Progress::Finishing(rest) => finished(state, rest).map(Step::Done),
        }
    }
}
