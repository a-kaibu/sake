//! 開いた WAVE の装置への命令を行う。構造体の命令と文字列の命令が同じものを使う。装置の進み方は [`super::transport`]。

use kome::Instant;
use sake_core::end::Broken;
use sake_winapi::args::Hwnd;
use sake_winapi::step::Halt;

use super::deck::{Deck, Media};
use super::decks::WaveDecks;
use super::status::{self, Info, Status};
use super::transport::Playing;
use crate::code::Code;
use crate::command::{WaveCommand, refused};
use crate::effect::{Effect, Effects};
use crate::mci::MciCase;

#[cfg(test)]
mod tests;

/// 命令の知らせと待ちの指定。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modes {
    /// 知らせを求めたウィンドウ (MCI_NOTIFY)。
    pub notify: Option<Hwnd>,
    /// 終わりまで戻らない (MCI_WAIT)。
    pub wait: bool,
}

/// 命令の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// 成功か失敗。
    Done(Result<(), Code>),
    /// 問い合わせの値。
    Value(u32),
}

/// 番号 `id` の装置。
fn deck<R>(decks: &mut WaveDecks<R>, id: u32) -> Result<&mut Deck, Halt> {
    decks.get_mut(id).ok_or(Halt::Broken(Broken::State("WAVE の装置が無い")))
}

/// 番号 `id` の装置を閉じて表から外す。
///
/// # 契約
/// - 拒む: 装置が無いのは内部の不変条件の違反
/// - 後: 待っていた知らせを中断として届け、終わりを待つ印を立ててから手放し、装置が無い @test(prop_commands_act_on_the_deck)
///
/// # Errors
///
/// 装置が無い。
pub fn close<R>(decks: &mut WaveDecks<R>, id: u32, now: Instant, effects: &mut Effects) -> Result<(), Halt> {
    Playing { id, deck: deck(decks, id)? }.close(now, effects);
    let gone = decks.remove(id).ok_or(Halt::Broken(Broken::State("WAVE の装置が無い")))?;
    effects.0.extend(gone.ended.map(Effect::Release));
    Ok(())
}

/// 番号 `id` の装置へ命令 `command` を行う。
///
/// # 契約
/// - 拒む: wait と notify を一緒にした play、ファイルの無い装置の長さ以外の状態、測っていない状態の指し方
/// - 後: 命令の結果。ファイルの無い装置の長さは MCIERR_UNSUPPORTED_FUNCTION。能力は渡された値 @test(prop_commands_act_on_the_deck) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// # Errors
///
/// 扱わない使い方と、装置が無いという内部の不変条件の違反。
pub fn run<R>(decks: &mut WaveDecks<R>, id: u32, command: WaveCommand, Modes { notify, wait }: Modes, now: Instant, effects: &mut Effects) -> Result<Outcome, Halt> {
    let done = match command {
        WaveCommand::Play(reach) => {
            if wait && notify.is_some() {
                return Err(refused(MciCase::UnmeasuredMciNotify));
            }
            Playing { id, deck: deck(decks, id)? }.play(reach, notify, now, effects)
        }
        WaveCommand::Stop => {
            Playing { id, deck: deck(decks, id)? }.stop(notify, now, effects);
            Ok(())
        }
        WaveCommand::Pause => Playing { id, deck: deck(decks, id)? }.pause(now, effects),
        WaveCommand::Resume => Playing { id, deck: deck(decks, id)? }.resume(now, effects),
        WaveCommand::Seek(goal) => Playing { id, deck: deck(decks, id)? }.seek(goal, now, effects),
        WaveCommand::SetUnit(unit) => {
            deck(decks, id)?.unit = unit;
            Ok(())
        }
        WaveCommand::Close => {
            close(decks, id, now, effects)?;
            Ok(())
        }
        WaveCommand::Capability(value) => return Ok(Outcome::Value(value)),
        WaveCommand::Status(item, track) => {
            let mut playing = Playing { id, deck: deck(decks, id)? };
            playing.advance(now, effects);
            let at = playing.position(now);
            let deck = deck(decks, id)?;
            let Some(Media { clip, .. }) = &deck.media else {
                return if item == status::STATUS_LENGTH { Ok(Outcome::Done(Err(Code::UnsupportedFunction))) } else { Err(refused(MciCase::EmptyWaveDevice)) };
            };
            return match status::status(item, track, Info { unit: deck.unit, clip, at, travel: deck.travel }) {
                Status::Value(value) => Ok(Outcome::Value(value)),
                Status::Fail(code) => Ok(Outcome::Done(Err(code))),
                Status::Unmeasured => Err(refused(MciCase::UnmeasuredMciFlags)),
            };
        }
    };
    Ok(Outcome::Done(done))
}
