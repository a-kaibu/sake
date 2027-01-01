//! MCI の WAVE の装置 (`waveaudio`): ファイルを開き、鳴らし、位置と状態を答える。
//!
//! 規則は Windows 実機 (guest/mciwave.golden)。ファイルは開くときに全体を読む。鳴った音は動画と同じスレッド ([`super::mcimovie`]) が
//! 仮想の時計に沿ってホストへ渡す。待っている知らせは、鳴らし直す・止める・閉じるときに中断 (MCI_NOTIFY_ABORTED) として届く。
//! 命令は [`sake_winmm_core::send`]。

mod transport;
use self::transport::operate;
pub(super) use self::transport::apply;


use kome::Instant;

use sake::end::End;
use sake::host::Output;
use sake::win::ctx::Ctx;
use sake::win::{Env, state};

use super::Winmm;
use sake_winmm_core::wave::deck::Deck;
use sake_winmm_core::wave::run;
use sake::win::step::ended;
use sake_winmm_core::effect::{Effect, Effects};
use sake_winmm_core::wave::transport::Playing;

pub(super) use sake_winmm_core::wave::decks::WaveDecks;

/// プロセスの終わりに、開いている音の流れを閉じ、覚えを捨てる。
///
/// # 契約
/// - 後: 開いている音の流れを一度だけ閉じ、読み込みと待ちの覚えが無い @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn release(table: &mut WaveDecks, env: &mut Env<'_>) {
    for (id, deck) in table.decks_mut() {
        let mut effects = Effects::default();
        Playing { id, deck }.silence(&mut effects);
        release_sounds(env, effects);
    }
}

/// プロセスの終わりに装置を黙らせた後の、音の知らせだけをホストへ渡す (他のことをする相手はもう無い)。
///
/// # 契約
/// - 後: `effects` の音の知らせを順に出す @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn release_sounds(env: &mut Env<'_>, Effects(effects): Effects) {
    env.outputs.extend(effects.into_iter().filter_map(|effect| match effect {
        Effect::Sound(sound) => Some(Output::Sound(sound)),
        Effect::Ended(_) | Effect::Notify { .. } | Effect::Picture { .. } | Effect::Wake | Effect::Release(_) => None,
    }));
}

/// 番号 `id` の開いている装置。
///
/// # 契約
/// - 拒む: 無ければ内部の不変条件の違反
/// - 後: 開いている装置 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 借りるだけで何も書かない
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<&mut Deck, End>)]
fn deck<'c>(ctx: &'c mut Ctx<'_, '_, Winmm>, id: u32) -> Result<&'c mut Deck, End> {
    ctx.dll_mut().decks.get_mut(id).ok_or(state("WAVE の装置が無い"))
}

/// 全ての WAVE の装置を今まで進める ([`super::mcimovie::service`] のスレッドが呼ぶ)。
///
/// # 契約
/// - 拒む: [`operate`] の拒むもの
/// - 後: 鳴っている装置の、次に進める時刻のうち最も早いもの。一度だけ鳴らすために開いた装置は、止まっていれば閉じる @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn advance_all(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Option<Instant>, End> {
    let mut first: Option<Instant> = None;
    for id in ctx.dll().decks.ids() {
        let (next, finished) = operate(ctx, id, |mut playing, now, effects| (playing.advance(now, effects), playing.finished_once()))?;
        if let Some(next) = next {
            first = first.into_iter().chain([next]).min();
        }
        if finished {
            drop_deck(ctx, id)?;
        }
    }
    Ok(first)
}

/// 番号 `id` の装置を閉じて表から外す。
///
/// # 契約
/// - 拒む: 知らせを積めないか、資源を手放せなければ `End`
/// - 後: 待っていた知らせを中断として届け、終わりを待つスレッドを起こし、装置が無い @test(sake::guests mciwave::the_default_host_matches_windows)
fn drop_deck(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<(), End> {
    let now = ctx.now();
    let mut effects = Effects::default();
    run::close(&mut ctx.dll_mut().decks, id, now, &mut effects).map_err(|halt| ended("mciSendCommandA", halt))?;
    apply(ctx, effects)
}
