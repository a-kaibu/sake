//! MCI の WAVE の装置 (`waveaudio`): ファイルを開き、鳴らし、位置と状態を答える。
//!
//! 規則は Windows 実機 (guest/mciwave.golden)。ファイルは開くときに全体を読む。鳴った音は動画と同じスレッド ([`super::mcimovie`]) が
//! 仮想の時計に沿ってホストへ渡す。待っている知らせは、鳴らし直す・止める・閉じるときに中断 (MCI_NOTIFY_ABORTED) として届く。
//! 命令の文字列と構造体を読むのは [`super::mcistring`] と [`super::mcicommand`]。

mod transport;
use self::transport::{halt, position};
pub(super) use self::transport::{play, stop, pause, resume, seek, set_unit, status};
mod loading;
pub(super) use self::loading::{open, settled, resumed, open_empty, drop_deck};
mod waits;
use self::waits::{finish_waits, wait};
pub(super) use self::waits::{woken, wait_for_end};

use sake_winmm_core::layout::mci_stream;
use sake_save::Save;

use kome::Instant;

use sake::end::End;
use sake::guest::Va;
use sake::host::{Output, Sound, SoundStream};
use sake::win::api::Api;
use sake::win::ctx::Ctx;
use sake::win::args::Hwnd;
use sake::win::{Env, state};

use sake_winmm_core::wave::play::Travel;
use sake_winmm_core::wave::deck::{Deck, Media};
use sake_winmm_core::wave::decks::{self, Waited};
use super::Winmm;
use super::mcistring::Talk;
use super::mcimovie::{MM_MCINOTIFY, Notice};
use sake_winmm_core::words::Order;
use super::needs;

/// ファイルを読み終えた後に続けること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum After {
    /// 装置の番号を語に書く (mciSendCommand の MCI_OPEN)。
    Number {
        /// 書く所。
        at: Va,
    },
    /// 装置の番号を文字で答える (mciSendString の open)。
    Text(Talk),
    /// 命令を一つだけして、閉じる (開いていないファイルの名前への命令)。
    Once {
        /// 答え方。
        talk: Talk,
        /// 命令。
        order: Order,
        /// 終わりまで待つ。
        wait: bool,
    },
}

/// 開く装置。
#[derive(Debug, Save)]
pub(super) struct Request {
    /// 呼ばれた関数。
    pub api: &'static Api,
    /// 別名 (無ければ開いた名前)。
    pub name: String,
    /// 完全な名前。
    pub full: String,
    /// 続けること。
    pub after: After,
}

/// WAVE の装置の全て。読み込みの要求は [`Request`]。
pub(super) type WaveDecks = decks::WaveDecks<Request>;

/// プロセスの終わりに、開いている音の流れを閉じ、覚えを捨てる。
///
/// # 契約
/// - 後: 開いている音の流れを一度だけ閉じ、読み込みと待ちの覚えが無い @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn release(table: &mut WaveDecks, env: &mut Env<'_>) {
    table.forget_all();
    for (id, deck) in table.decks_mut() {
        silence(deck, env, id);
    }
}

/// 番号 `id` の装置の音の流れ (動画の装置と番号を分け合うので重ならない。HWAVEOUT は奇数、DirectSound のバッファは 16 の倍数)。
///
/// # 契約
/// - 後: [`mci_stream`] の番号の流れ
pub(super) const fn stream(id: u32) -> SoundStream {
    SoundStream(mci_stream(id))
}

/// 開いている音の流れを閉じる。
///
/// # 契約
/// - 後: 音の流れを開いていない。開いていたなら閉じる知らせを一つ出す @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Deck, &mut Env, u32))]
fn silence(deck: &mut Deck, env: &mut Env<'_>, id: u32) {
    if std::mem::take(&mut deck.sounding) {
        env.outputs.push(Output::Sound(Sound::Close { stream: stream(id) }));
    }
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

/// 番号 `id` の装置を今まで進める: 鳴った音をホストへ渡し、終わりなら止めて知らせる。
///
/// # 契約
/// - 拒む: 知らせを積めなければ `End`
/// - 後: 鳴っていれば今の時刻まで進めて次に進める時刻。止まっているか、今終わったなら `None` @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Option<Instant>, End>)]
fn advance(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Option<Instant>, End> {
    let now = ctx.now();
    let deck = deck(ctx, id)?;
    let Some(step) = deck.advance(now) else { return Ok(None) };
    let target = if step.next.is_none() { deck.notify.take() } else { None };
    if !step.bytes.is_empty() {
        ctx.env().outputs.push(Output::Sound(Sound::Play { stream: stream(id), at: now, bytes: step.bytes }));
    }
    if step.next.is_some() {
        return Ok(step.next);
    }
    quiet(ctx, id)?;
    finish_waits(ctx, id)?;
    if let Some(target) = target {
        tell(ctx, id, target, Notice::Finished)?;
    }
    Ok(None)
}

/// 番号 `id` の装置の音の流れを閉じる ([`silence`])。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`
/// - 後: 音の流れを開いていない @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — 装置が無ければ何も閉じない
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
fn quiet(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<(), End> {
    let (winmm, _, env) = ctx.parts();
    let deck = winmm.decks.get_mut(id).ok_or(state("WAVE の装置が無い"))?;
    silence(deck, env, id);
    Ok(())
}

/// 全ての WAVE の装置を今まで進める ([`super::mcimovie::service`] のスレッドが呼ぶ)。
///
/// # 契約
/// - 拒む: [`advance`] の拒むもの
/// - 後: 鳴っている装置の、次に進める時刻のうち最も早いもの。一度だけ鳴らすために開いた装置は、止まっていれば閉じる @test(sake::guests mciwave::the_default_host_matches_windows)
pub(super) fn advance_all(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Option<Instant>, End> {
    let mut first: Option<Instant> = None;
    for id in ctx.dll().decks.ids() {
        if let Some(next) = advance(ctx, id)? {
            first = first.into_iter().chain([next]).min();
        }
        let ended = deck(ctx, id)?;
        if ended.once && matches!(ended.travel, Travel::Stopped { .. }) {
            drop_deck(ctx, id)?;
        }
    }
    Ok(first)
}

/// ウィンドウへ MM_MCINOTIFY を届ける。
///
/// # 契約
/// - 拒む: 積めなければ `End`
/// - 後: ウィンドウの持ち主の列に、理由と装置の番号を積む @test(sake::guests mciwave::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Hwnd, Notice) -> Result<(), End>)]
pub(super) fn tell(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, target: Hwnd, notice: Notice) -> Result<(), End> {
    needs::post_to_window(ctx, target, MM_MCINOTIFY, notice.word(), id)
}
