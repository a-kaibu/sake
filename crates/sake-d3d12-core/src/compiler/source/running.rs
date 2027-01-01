//! 前処理を一段ずつ進める。

use sake_num::{Absent, OrAbsent as _};
use sake_shader::preprocess::{Outcome, Request, Verdict, run, sealed};
use sake_winapi::args::ComObject;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::Argument;
use sake_winapi::step::Halt;
use sake_winapi::word::Word;

use super::super::cases::D3dcompilerCase;
use super::super::container::E_FAIL;
use super::super::failure;
use super::preprocessing::{Goal, Handler, NAME_ROOM, Preprocessing, Stage};
use super::reading::{Name, Progress, Reading};
use super::{E_INVALIDARG, Got, Moved, S_OK, Work, broken, done, method_at};
use sake_num::host_len;

/// 呼び出し側のマクロに誤りがあるときの答え。
const BAD_DEFINES: u32 = 0x8876_0B59;
/// ERROR_INSUFFICIENT_BUFFER。
const INSUFFICIENT_BUFFER: u32 = 122;
/// ID3DInclude の Open の、表の中の番号。
const OPEN: u32 = 0;
/// ID3DInclude の Close の、表の中の番号。
const CLOSE: u32 = 1;

impl Preprocessing {
    /// 届いた `got` で進める。
    pub(super) fn resume(mut self, guest: &mut Guest<'_>, got: Got) -> Moved {
        match core::mem::replace(&mut self.stage, Stage::Opening) {
            Stage::Naming => {
                let returned = got.returned()?;
                if (1..NAME_ROOM).contains(&returned.value) {
                    let full = returned.blocks.last().ok_or(broken("完全な名前"))?;
                    self.input.name = full.iter().copied().take_while(|&byte| byte != 0).collect();
                }
                self.run(guest)
            }
            Stage::Closing(outcome) => self.advance(guest, outcome),
            Stage::Opening => {
                let returned = got.returned()?;
                let block = |at: usize| returned.blocks.get(at).ok_or(broken("取り込みの答え"));
                // 取り込みが渡すのは中身の番地 (番地の幅) とバイト数 (UINT)。名前の中身は一つ目。
                let place = block(1)?;
                let place = match self.word {
                    Word::Narrow => place.first_chunk::<4>().map(|bytes| u32::from_le_bytes(*bytes)),
                    Word::Wide => place.first_chunk::<8>().and_then(|bytes| u32::try_from(u64::from_le_bytes(*bytes)).ok()),
                }
                .ok_or(broken("取り込みの中身の番地"))?;
                let size = block(2)?.first_chunk::<4>().map(|bytes| u32::from_le_bytes(*bytes)).ok_or(broken("取り込みのバイト数"))?;
                let text = if returned.value.cast_signed() < 0 {
                    None
                } else {
                    let Ok(text) = guest.read_vec(Va::new(place), host_len(size)) else { return Err(Halt::Refused(D3dcompilerCase::UnreadableInclude.into())) };
                    Some(text)
                };
                self.places.push(place);
                self.given.push(text.as_deref().map(sealed));
                self.run(guest)
            }
            Stage::Loading { reading, other } => {
                let progress = reading.resume(guest, got)?;
                self.loaded(guest, progress, other)
            }
            Stage::Finishing(outcome) => self.finish(guest, outcome),
            Stage::Coding { answer, errors } => {
                let blob = got.word()?.ok_or(broken("答えの ID3DBlob"))?;
                guest.write(self.code.at(), &self.code.encoded(blob))?;
                self.explain(guest, answer, &errors)
            }
            Stage::Explaining { answer } => {
                let blob = got.word()?.ok_or(broken("誤りの文の ID3DBlob"))?;
                guest.write(self.errors.at(), &self.errors.encoded(blob))?;
                done(answer)
            }
        }
    }

    /// 今ある取り込みで、初めから前処理をする。
    fn run(mut self, guest: &mut Guest<'_>) -> Moved {
        let outcome = match &mut self.goal {
            Goal::Text => run(&self.input, &self.given).map_err(|refusal| Halt::Refused(D3dcompilerCase::from(refusal).into()))?,
            Goal::Shader(translation) => translation.outcome(guest, &self.input, &self.given)?,
        };
        self.advance(guest, outcome)
    }

    /// 前処理の答え `outcome` を受けて、閉じるソースを閉じ、要る取り込みを頼むか、終わる。閉じる呼び出しは、次に開く前か答えを
    /// 渡す前に、閉じる順に行う。中身が NULL のソースは閉じない。
    fn advance(mut self, guest: &mut Guest<'_>, outcome: Outcome) -> Moved {
        while let (Handler::Guest(object), Some(&index)) = (self.handler, outcome.closed.get(self.closed)) {
            self.closed = self.closed.saturating_add(1);
            let place = self.places.get(index).copied().ok_or(broken("閉じるソース"))?;
            if place == 0 {
                continue;
            }
            let target = method_at(guest, ComObject(object), CLOSE, self.word)?;
            return self.wait(Stage::Closing(outcome), Work::At(target, vec![Argument::Value(object), Argument::Value(place)]));
        }
        let Verdict::Open(Request { name, system, parent }) = outcome.verdict else { return self.wait(Stage::Finishing(outcome), Work::ClearError) };
        match self.handler {
            Handler::Guest(object) => {
                let parent = match parent {
                    Some(index) => *self.places.get(index).ok_or(broken("取り込む側のソース"))?,
                    None => 0,
                };
                let name = Argument::Block([name.as_slice(), b"\0"].concat());
                let place = vec![0; usize::from(self.word == Word::Wide).wrapping_mul(4).wrapping_add(4)];
                let args = vec![Argument::Value(object), Argument::Value(u32::from(system)), name, Argument::Value(parent), Argument::Block(place), Argument::Block(vec![0; 4])];
                let target = method_at(guest, ComObject(object), OPEN, self.word)?;
                self.wait(Stage::Opening, Work::At(target, args))
            }
            Handler::Standard | Handler::Absent => {
                // 標準の取り込みは、名前の書き方に関わらず、まず最初のソースのディレクトリから探す。
                let size = self.input.name.iter().rposition(|&byte| byte == b'\\').map(|at| at.saturating_add(1)).absent(Absent::NotFound, 0);
                let folder = self.input.name.get(..size).absent_default(Absent::PastEnd);
                let near = [folder, &name].concat();
                self.loaded(guest, Reading::start(Name::Narrow(near)), Some(name))
            }
        }
    }

    /// 標準の取り込みを `progress` へ進める。開けなければ、次は名前 `other` で探す。どちらの名前でも開けなければ、開けなかった取り込み。
    fn loaded(mut self, guest: &mut Guest<'_>, progress: Progress, other: Option<Vec<u8>>) -> Moved {
        let (progress, other) = match (progress, other) {
            (Progress::Done(Err(_)), Some(name)) => (Reading::start(Name::Narrow(name)), None),
            (progress, other) => (progress, other),
        };
        match progress {
            Progress::Ask(work, reading) => self.wait(Stage::Loading { reading, other }, work),
            Progress::Done(read) => {
                self.places.push(0);
                self.given.push(read.ok().as_deref().map(sealed));
                self.run(guest)
            }
        }
    }

    /// 前処理の答え `outcome` を出力先に書く。済んだときだけ答えの文を書く。
    fn finish(self, guest: &mut Guest<'_>, outcome: Outcome) -> Moved {
        let Outcome { verdict, errors, .. } = outcome;
        let (answer, code, silent) = match verdict {
            Verdict::Done(text) => (S_OK, Some(text), false),
            // 容器の出力先は、文の出力先と違って省ける
            Verdict::Made { result, code } => (result, code.filter(|_| self.code.at().get() != 0), false),
            Verdict::Defines => (BAD_DEFINES, None, false),
            Verdict::Failed => (E_FAIL, None, false),
            Verdict::Invalid => (E_INVALIDARG, None, true),
            Verdict::Long => (failure(INSUFFICIENT_BUFFER), None, true),
            Verdict::Open(_) => return Err(broken("取り込みの済んでいない前処理")),
        };
        let errors = if silent { Vec::new() } else { errors };
        match code {
            Some(code) => self.wait(Stage::Coding { answer, errors }, Work::Blob(code)),
            None => self.explain(guest, answer, &errors),
        }
    }

    /// 誤りの文を書いて答える。誤りの文が無ければ NULL を書く。
    fn explain(self, guest: &mut Guest<'_>, answer: u32, errors: &[u8]) -> Moved {
        if self.errors.at().get() == 0 {
            return done(answer);
        }
        if errors.is_empty() {
            guest.write(self.errors.at(), &self.errors.encoded(0))?;
            return done(answer);
        }
        self.wait(Stage::Explaining { answer }, Work::Blob([errors, b"\0"].concat()))
    }
}
