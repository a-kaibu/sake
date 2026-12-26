//! MCI の WAVE の装置 (`waveaudio`): ファイルを開き、鳴らし、位置と状態を答える。
//!
//! 規則は Windows 実機 (guest/mciwave.golden)。ファイルは開くときに全体を読む。鳴った音は動画と同じスレッド ([`super::mcimovie`]) が
//! 仮想の時計に沿ってホストへ渡す。待っている知らせは、鳴らし直す・止める・閉じるときに中断 (MCI_NOTIFY_ABORTED) として届く。
//! 命令の文字列と構造体を読むのは [`super::mcistring`] と [`super::mcicommand`]。

pub(super) mod clip;
mod deck;

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake_ordered::BTreeMap;

use kome::{Deadline, Instant, Interruptible, IoId, ObjectId, SignalMode, SignalOp, SignalSpec, ThreadId, WaitMode, WaitStart};

use sake::end::{End, or_limit};
use sake::guest::Va;
use sake::host::{Output, Sound, SoundStream};
use sake::run::Speakers;
use sake::win::api::{Api, Dll, unsupported};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::file::{Started, Unstarted, whole_bytes};
use sake::win::leaf::Finished;
use sake::win::args::Hwnd;
use sake::win::{Answered, Env, Pending, Reply, Whole, state};

use self::clip::Clip;
use sake_winmm_core::unit::Unit;
use self::deck::{Deck, Media, Travel};
use super::Winmm;
use super::mci;
use super::mcistring::{self, Talk};
use sake_winmm_core::code::Code;
use super::mcimovie::{self, MM_MCINOTIFY, Notice};
use sake_winmm_core::words::{Goal, Order, Reach, Track};
use super::needs;

/// MCI_MODE_STOP。
const MODE_STOP: u32 = 0x020D;
/// MCI_MODE_PLAY。
const MODE_PLAY: u32 = 0x020E;
/// MCI_MODE_PAUSE。
const MODE_PAUSE: u32 = 0x0211;
/// MCI_DEVTYPE_WAVEFORM_AUDIO。
pub(super) const DEVTYPE_WAVEFORM_AUDIO: u32 = 0x020A;

/// ファイルを読み終えた後に続けること。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum After {
    /// 装置の番号を語に書く (mciSendCommand の MCI_OPEN)。
    #[save(1)]
    Number {
        /// 書く所。
        #[save(1)]
        at: Va,
    },
    /// 装置の番号を文字で答える (mciSendString の open)。
    #[save(2)]
    Text(#[save(1)] Talk),
    /// 命令を一つだけして、閉じる (開いていないファイルの名前への命令)。
    #[save(3)]
    Once {
        /// 答え方。
        #[save(1)]
        talk: Talk,
        /// 命令。
        #[save(2)]
        order: Order,
        /// 終わりまで待つ。
        #[save(3)]
        wait: bool,
    },
}

/// 開く装置。
#[derive(Debug, Save)]
pub(super) struct Request {
    /// 呼ばれた関数。
    #[save(1)]
    pub api: &'static Api,
    /// 別名 (無ければ開いた名前)。
    #[save(2)]
    pub name: String,
    /// 完全な名前。
    #[save(3)]
    pub full: String,
    /// 続けること。
    #[save(4)]
    pub after: After,
}

/// 読んでいるファイルと、読んだ中身。
#[derive(Debug, Save)]
struct Load {
    #[save(1)]
    request: Request,
    #[save(2)]
    clip: Option<Clip>,
}

/// 再生の終わりを待つスレッドの、待った後にすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
enum Waited {
    /// 成功を答える。
    #[save(1)]
    Answer,
    /// 鳴らすために開いた装置を閉じて成功を答える (最後のエラーは変えない)。
    #[save(2)]
    Close(#[save(1)] u32),
}

/// WAVE の装置の全て。
#[derive(Debug, Default, Save)]
pub(super) struct WaveDecks {
    /// 装置の番号から装置へ。
    #[save(1)]
    decks: BTreeMap<u32, Deck>,
    /// 読んでいるファイル (要求の番号ごと、[`super::READS`])。
    #[save(2)]
    loads: BTreeMap<IoId, Load>,
    /// 再生の終わりを待つスレッド。
    #[save(3)]
    waits: BTreeMap<ThreadId, Waited>,
}

impl WaveDecks {
    /// 番号 `id` の装置を開いているか。
    ///
    /// # 契約
    /// - 後: 開いていれば真 @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn open(&self, id: u32) -> bool {
        self.decks.contains_key(&id)
    }

    /// 開いている装置の番号。
    ///
    /// # 契約
    /// - 後: 小さい順の番号 @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (写すだけ)
    pub(super) fn ids(&self) -> Vec<u32> {
        self.decks.keys().copied().collect()
    }

    /// 名前 `name` の装置の番号と、開いたスレッド。
    ///
    /// # 契約
    /// - 拒む: 無ければ `None`
    /// - 後: 大文字と小文字を区別せずに名前の合う装置 @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
    pub(super) fn named(&self, name: &str) -> Option<(u32, ThreadId)> {
        self.decks.iter().find(|(_, deck)| deck.name.eq_ignore_ascii_case(name)).map(|(id, deck)| (*id, deck.owner))
    }

    /// 番号 `id` の装置を開いたスレッド。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 開いたスレッド @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn owner(&self, id: u32) -> Option<ThreadId> {
        self.decks.get(&id).map(|deck| deck.owner)
    }

    /// 番号 `id` の装置の、開いたファイルの完全な名前。
    ///
    /// # 契約
    /// - 拒む: 開いていないか、ファイルの無い装置なら `None`
    /// - 後: 完全な名前 @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn file(&self, id: u32) -> Option<String> {
        self.decks.get(&id)?.media.as_ref().map(|media| media.full.clone())
    }

    /// 番号 `id` の装置の時の単位。
    ///
    /// # 契約
    /// - 拒む: 開いていなければ `None`
    /// - 後: 時の単位 @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn unit(&self, id: u32) -> Option<Unit> {
        self.decks.get(&id).map(|deck| deck.unit)
    }

    /// 番号 `id` の装置は、ファイルの名前への play が開いたものか。
    ///
    /// # 契約
    /// - 後: 終わるか止めれば閉じる装置なら真 @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
    pub(super) fn auto_opened(&self, id: u32) -> bool {
        self.decks.get(&id).is_some_and(|deck| deck.once)
    }

    /// 要求 `io` で WAVE のファイルを読んでいるか。
    ///
    /// # 契約
    /// - 後: 終端したか、まだ読んでいるなら真 @test(sake::guests mciwave::the_default_host_matches_windows)
    pub(super) fn loading(&self, io: IoId) -> bool {
        self.loads.contains_key(&io)
    }

    /// 待っていたスレッドが終わった読み込み `io` の覚えを捨てる。
    ///
    /// # 契約
    /// - 後: 要求 `io` を覚えていない @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: self.loads
    pub(super) fn forget_read(&mut self, io: IoId) {
        self.loads.remove(&io);
    }

    /// 終わったスレッド `thread` の再生の終わりの待ちの覚えを捨てる。
    ///
    /// # 契約
    /// - 後: スレッドの待ちが無い @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: self.waits
    pub(super) fn forget_wait(&mut self, thread: ThreadId) {
        self.waits.remove(&thread);
    }

    /// プロセスの終わりに、開いている音の流れを閉じ、覚えを捨てる。
    ///
    /// # 契約
    /// - 後: 開いている音の流れを一度だけ閉じ、読み込みと待ちの覚えが無い @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: env, self
    pub(super) fn release(&mut self, env: &mut Env<'_>) {
        self.loads.clear();
        self.waits.clear();
        for (id, deck) in &mut self.decks {
            silence(deck, env, *id);
        }
    }
}

/// 番号 `id` の装置の音の流れ (動画の装置と番号を分け合うので重ならない。HWAVEOUT は奇数、DirectSound のバッファは 16 の倍数)。
///
/// # 契約
/// - 後: 番号ごとに違う、16 で割って 2 余る値 @kani(mci_streams)
///
/// 篩型で絞らない: 番号はどの値でも (巡回して計算する)
pub(super) const fn stream(id: u32) -> SoundStream {
    SoundStream(id.wrapping_mul(16).wrapping_sub(14))
}

/// 開いている音の流れを閉じる。
///
/// # 契約
/// - 後: 音の流れを開いていない。開いていたなら閉じる知らせを一つ出す @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: deck, env
///
/// 篩型で絞らない: 番号はどの値でも (渡すだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 借りるだけで何も書かない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<&mut Deck, End>)]
fn deck<'c>(ctx: &'c mut Ctx<'_, '_, Winmm>, id: u32) -> Result<&'c mut Deck, End> {
    ctx.dll_mut().decks.decks.get_mut(&id).ok_or(state("WAVE の装置が無い"))
}

/// 再生の終わりを待つスレッドを起こす。
///
/// # 契約
/// - 拒む: 印を立てられなければ `End`
/// - 後: 待つ資源があれば立っている @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 印を立てる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
fn finish_waits(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<(), End> {
    let ended = deck(ctx, id)?.ended;
    let process = ctx.process();
    let Some(ended) = ended else { return Ok(()) };
    ctx.env().kernel.signal(process, ended, SignalOp::Set(1))?;
    Ok(())
}

/// 番号 `id` の装置を今まで進める: 鳴った音をホストへ渡し、終わりなら止めて知らせる。
///
/// # 契約
/// - 拒む: 知らせを積めなければ `End`
/// - 後: 鳴っていれば今の時刻まで進めて次に進める時刻。止まっているか、今終わったなら `None` @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 進めた後で、知らせる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置が無ければ何も閉じない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
fn quiet(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<(), End> {
    let (winmm, _, env) = ctx.parts();
    let deck = winmm.decks.decks.get_mut(&id).ok_or(state("WAVE の装置が無い"))?;
    silence(deck, env, id);
    Ok(())
}

/// 全ての WAVE の装置を今まで進める ([`super::mcimovie::service`] のスレッドが呼ぶ)。
///
/// # 契約
/// - 拒む: [`advance`] の拒むもの
/// - 後: 鳴っている装置の、次に進める時刻のうち最も早いもの。一度だけ鳴らすために開いた装置は、止まっていれば閉じる @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 進める途中で止まる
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
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 積む途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Hwnd, Notice) -> Result<(), End>)]
pub(super) fn tell(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, target: Hwnd, notice: Notice) -> Result<(), End> {
    needs::post_to_window(ctx, target, MM_MCINOTIFY, notice.word(), id)
}

/// 今の再生を `at` で終わらせる: 待っている知らせを中断として届け、終わりを待つスレッドを起こす。
///
/// # 契約
/// - 拒む: 知らせを積めなければ `End`
/// - 後: 装置は `at` で止まり、音の流れも待っている知らせも無い @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 止めた後で、知らせる途中で止まる
///
/// 篩型で絞らない: 番号と位置はどの値でも (渡すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, u32) -> Result<(), End>)]
fn halt(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, at: u32) -> Result<(), End> {
    let deck = deck(ctx, id)?;
    deck.travel = Travel::Stopped { at };
    let waiting = deck.notify.take();
    quiet(ctx, id)?;
    finish_waits(ctx, id)?;
    waiting.into_iter().try_for_each(|target| tell(ctx, id, target, Notice::Aborted))
}

/// 番号 `id` の装置の今の位置。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`
/// - 後: 位置のバイト (ファイルの無い装置は 0) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
fn position(ctx: &Ctx<'_, '_, Winmm>, id: u32) -> Result<u32, End> {
    let now = ctx.now();
    let deck = ctx.dll().decks.decks.get(&id).ok_or(state("WAVE の装置が無い"))?;
    Ok(deck.media.as_ref().map(|media| deck.travel.position(media.clip.pcm, deck.end, now)).absent(Absent::Windows("mciwave"), 0))
}

/// WAVE のファイルを読んで、装置を開き始める。
///
/// # 契約
/// - 拒む: 空か開けないファイルは `End`
/// - 後: 無いファイルは MCIERR_FILE_NOT_FOUND ([`refuse`])。他はファイルの読み込みを出してスレッドを止め、[`resumed`] で続ける @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開く途中で止まる
pub(super) fn open(ctx: &mut Ctx<'_, '_, Winmm>, path: &sake::host::HostPath, request: Request) -> Result<Reply, End> {
    match needs::read_movie(ctx, path)? {
        Ok(Started::Reading(io, file)) => {
            ctx.dll_mut().decks.loads.insert(io, Load { request, clip: None });
            Ok(Reply::Block(Pending::Whole { io, file, reader: Whole::Leaf(Dll::Winmm), answer: None }))
        }
        Ok(Started::Missing) => refuse(ctx, &request, Code::FileNotFound),
        Ok(Started::Empty) | Err(Unstarted::NoDirectory | Unstarted::Unopenable | Unstarted::Shared | Unstarted::TooLarge | Unstarted::NoResources) => {
            Err(unsupported(request.api.name, WinmmCase::BrokenWaveFile))
        }
    }
}

/// 開けなかった装置の答え。
///
/// # 契約
/// - 拒む: 答えを書けなければ `End`
/// - 後: 命令の形なら使うはずだった番号を書く。文字の形なら空の答えを書く。最後のエラーは、鳴らすために開いたのでなければ 0。`code` を答える @test(sake::guests mciwave::the_default_host_matches_windows) @test(sake::mciwave mciwave::a_machine_without_speakers_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
fn refuse(ctx: &mut Ctx<'_, '_, Winmm>, request: &Request, code: Code) -> Result<Reply, End> {
    match request.after {
        After::Number { at } => {
            let id = mci::lowest_free(ctx.dll())?;
            mci::write_number(ctx, request.api.name, at, id)?;
            mci::fail(ctx, code)
        }
        After::Text(talk) | After::Once { talk, .. } => talk.done(ctx, Err(code)),
    }
}

/// WAVE のファイルの読み込みが終端した。中身を読み取って覚え、ファイルを閉じる。
///
/// # 契約
/// - 拒む: 覚えていない読み込み、表に無いファイルは `End`。失敗か取消の終端、読む途中で変わったファイル、WAVE として読めない中身は `Unsupported`
/// - 後: 読み取った中身を覚える。答えは待ちが解けた後の [`resumed`] が決める @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 中身を覚えた後で止まる
///
/// 篩型で絞らない: 切れ端はどの長さでも (読むだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Finished) -> Result<Answered, End>)]
pub(super) fn settled(ctx: &mut Ctx<'_, '_, Winmm>, Finished { io, file, outcome, data }: Finished<'_>) -> Result<Answered, End> {
    let expected = ctx.core().files.length(file).ok_or(state("読んでいる WAVE のファイルが表に無い"))?;
    let load = ctx.dll_mut().decks.loads.get_mut(&io).ok_or(state("覚えていない WAVE のファイルの読み込み"))?;
    let broken = unsupported(load.request.api.name, WinmmCase::BrokenWaveFile);
    let clip = match whole_bytes(outcome, expected, data)? {
        Some(bytes) => Clip::parse(bytes),
        None => None,
    };
    load.clip = Some(clip.ok_or(broken)?);
    let (_, core, env) = ctx.parts();
    core.files.finish_reading(file, expected, env.host);
    Ok(Answered { value: 0, error: WinError::SUCCESS })
}

/// ファイルの読み込みの待ちが解けた。装置を開いて、続けることをする。
///
/// # 契約
/// - 拒む: 覚えていない読み込みか、読み取っていない中身は `End`
/// - 後: 音の装置が無ければ MCIERR_WAVE_OUTPUTSUNSUITABLE ([`refuse`])。他は最も小さい空いている番号で装置を開き、番号を答えるか、鳴らし始めて終わりを待つ @test(sake::guests mciwave::the_default_host_matches_windows) @test(sake::mciwave mciwave::a_machine_without_speakers_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置を開いた後で、答えを書く途中で止まる
pub(super) fn resumed(ctx: &mut Ctx<'_, '_, Winmm>, io: IoId) -> Result<Reply, End> {
    let Load { request, clip } = ctx.dll_mut().decks.loads.remove(&io).ok_or(state("覚えていない WAVE のファイルの読み込み"))?;
    let clip = clip.ok_or(state("読み取っていない WAVE のファイル"))?;
    if ctx.core().speakers == Speakers::None {
        return refuse(ctx, &request, Code::NoWaveOutput);
    }
    let id = install(ctx, request.name, Some(Media { full: request.full, clip }))?;
    match request.after {
        After::Number { at } => {
            mci::write_number(ctx, request.api.name, at, id)?;
            mci::succeed(ctx)
        }
        After::Text(talk) => talk.answer(ctx, &mcistring::Said::Number(id)),
        After::Once { talk, order, wait: true } if matches!(order, Order::Play(_)) => match started(ctx, talk, id, &order)? {
            Ok(()) => wait(ctx, id, Waited::Close(id)),
            Err(code) => Ok(Reply::Return(code.word())),
        },
        After::Once { talk, order, .. } if matches!(order, Order::Play(_)) => {
            deck(ctx, id)?.once = true;
            let word = match started(ctx, talk, id, &order)? {
                Ok(()) => 0,
                Err(code) => code.word(),
            };
            Ok(Reply::Return(word))
        }
        After::Once { talk, order, .. } => {
            let reply = mcistring::device(ctx, talk, id, &order, false, None)?;
            drop_deck(ctx, id)?;
            Ok(reply)
        }
    }
}

/// 一度だけ鳴らすために開いた装置 `id` を、play の命令 `order` で鳴らし始める。
///
/// # 契約
/// - 拒む: play でない命令は内部の不変条件の違反、[`play`] の拒むもの
/// - 後: 入れ物を空にし、鳴らし始める。範囲の誤りなら装置を閉じてその誤り @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鳴らし始めた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Talk, u32, &Order) -> Result<Result<(), Code>, End>)]
fn started(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, id: u32, order: &Order) -> Result<Result<(), Code>, End> {
    let Order::Play(reach) = order else { return Err(state("play でない命令で鳴らした")) };
    talk.clear(ctx)?;
    let result = play(ctx, id, *reach, None)?;
    if result.is_err() {
        drop_deck(ctx, id)?;
    }
    Ok(result)
}

/// 装置を表に足す。
///
/// # 契約
/// - 後: 呼び出し元のスレッドの装置を足した番号 (最も小さい空いている番号) @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番号はどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, String, Option<Media>) -> Result<u32, End>)]
fn install(ctx: &mut Ctx<'_, '_, Winmm>, name: String, media: Option<Media>) -> Result<u32, End> {
    let owner = ctx.thread();
    let id = mci::lowest_free(ctx.dll())?;
    ctx.dll_mut().decks.decks.insert(id, Deck::new(owner, name, media));
    Ok(id)
}

/// ファイルの無い装置を開く (`open waveaudio`)。
///
/// # 契約
/// - 後: 装置を足した番号 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
///
/// 篩型で絞らない: 番号はどの値でも (返すだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, String) -> Result<u32, End>)]
pub(super) fn open_empty(ctx: &mut Ctx<'_, '_, Winmm>, name: String) -> Result<u32, End> {
    install(ctx, name, None)
}

/// 番号 `id` の装置を閉じて表から外す。
///
/// # 契約
/// - 拒む: 知らせを積めないか、資源を手放せなければ `End`
/// - 後: 待っていた知らせを中断として届け、終わりを待つスレッドを起こし、装置が無い @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 止めた後で、外す途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<(), End>)]
pub(super) fn drop_deck(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<(), End> {
    advance(ctx, id)?;
    let at = position(ctx, id)?;
    halt(ctx, id, at)?;
    let gone = ctx.dll_mut().decks.decks.remove(&id).ok_or(state("WAVE の装置が無い"))?;
    if let Some(ended) = gone.ended {
        let process = ctx.process();
        ctx.env().kernel.release_object(process, ended)?;
    }
    Ok(())
}

/// 番号 `id` の装置を鳴らす。
///
/// # 契約
/// - 拒む: 資源を作れなければ `Limit`、知らせを積めなければ `End`
/// - 後: 範囲の誤りは [`Deck::range`] の答え。他は前の再生を中断し、範囲の始まりから進み、終わりに `notify` へ知らせる @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の再生を止めた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Reach, Option<Hwnd>) -> Result<Result<(), Code>, End>)]
pub(super) fn play(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, reach: Reach, notify: Option<Hwnd>) -> Result<Result<(), Code>, End> {
    advance(ctx, id)?;
    let now = ctx.now();
    let (from, to) = match deck(ctx, id)?.range(reach, now) {
        Ok(range) => range,
        Err(code) => return Ok(Err(code)),
    };
    halt(ctx, id, from)?;
    let deck = deck(ctx, id)?;
    deck.travel = Travel::Playing { anchor: now, base: from };
    deck.end = to;
    deck.heard = from;
    deck.notify = notify;
    deck.sounding = true;
    let pcm = deck.media.as_ref().ok_or(state("ファイルの無い装置を鳴らした"))?.clip.pcm;
    let format = pcm.sound();
    ctx.env().outputs.push(Output::Sound(Sound::Open { stream: stream(id), format }));
    if advance(ctx, id)?.is_some() {
        mcimovie::wake(ctx)?;
    }
    Ok(Ok(()))
}

/// 番号 `id` の装置の再生の終わりを待つ。
///
/// # 契約
/// - 拒む: 資源を作れなければ `Limit`、待ちを登録できなければ `End`
/// - 後: 鳴っていれば、終わるか止まるまでスレッドを止める。鳴っていなければ、直ちに待った後の答え @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 資源を作った後で、待ちを登録する途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Waited) -> Result<Reply, End>)]
fn wait(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, then: Waited) -> Result<Reply, End> {
    let thread = ctx.thread();
    let process = ctx.process();
    let Deck { travel, ended, .. } = deck(ctx, id)?;
    let (playing, known) = (matches!(travel, Travel::Playing { .. }), *ended);
    if !playing {
        return after_wait(ctx, then);
    }
    let object = match known {
        Some(object) => {
            ctx.env().kernel.signal(process, object, SignalOp::Set(0))?;
            object
        }
        None => made(ctx, id)?,
    };
    match or_limit(ctx.env().kernel.wait(thread, &[object], WaitMode::Any, Deadline::Never, Interruptible::No))? {
        Ok(WaitStart::Blocked) => {
            ctx.dll_mut().decks.waits.insert(thread, then);
            Ok(Reply::Block(Pending::Leaf(Dll::Winmm)))
        }
        Ok(WaitStart::Done(_)) => Err(state("立っていない印の待ちが直ちに解けた")),
        Err(resource) => Err(End::Limit(resource)),
    }
}

/// 番号 `id` の装置の、再生の終わりを待つ資源を作る。
///
/// # 契約
/// - 拒む: 作れなければ `Limit`
/// - 後: 立っていない、待っても消えない印を装置に覚える @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 作った後で装置が無いと分かる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<ObjectId, End>)]
fn made(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<ObjectId, End> {
    let process = ctx.process();
    let object = or_limit(ctx.env().kernel.create_object(process, SignalSpec::new(SignalMode::Keep, 1)))?.map_err(End::Limit)?;
    deck(ctx, id)?.ended = Some(object);
    Ok(object)
}

/// 再生の終わりを待った後の答え。
///
/// # 契約
/// - 拒む: 装置を閉じられなければ `End`
/// - 後: 鳴らすために開いた装置なら閉じて (最後のエラーは変えない)、他は最後のエラーを 0 にして、0 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じる途中で止まる
fn after_wait(ctx: &mut Ctx<'_, '_, Winmm>, then: Waited) -> Result<Reply, End> {
    match then {
        Waited::Answer => mci::succeed(ctx),
        Waited::Close(id) => {
            if ctx.dll().decks.open(id) {
                drop_deck(ctx, id)?;
            }
            Ok(Reply::Return(0))
        }
    }
}

/// 再生の終わりの待ちが解けた。
///
/// # 契約
/// - 拒む: 覚えていない待ちは `End`
/// - 後: [`after_wait`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`after_wait`] の失敗
pub(super) fn woken(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    let thread = ctx.thread();
    let then = ctx.dll_mut().decks.waits.remove(&thread).ok_or(state("覚えていない再生の終わりの待ち"))?;
    after_wait(ctx, then)
}

/// 再生の終わりを待って成功を答える (play の wait)。
///
/// # 契約
/// - 拒む: [`wait`] の拒むもの
/// - 後: 終わるか止まるまでスレッドを止めて、0 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`wait`] の失敗
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Reply, End>)]
pub(super) fn wait_for_end(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Reply, End> {
    wait(ctx, id, Waited::Answer)
}

/// 番号 `id` の装置を今の所で止める。
///
/// # 契約
/// - 拒む: 知らせを積めなければ `End`
/// - 後: 前の再生を中断し、`notify` があれば終わりを知らせる。一度だけ鳴らすために開いた装置は、映像と音のスレッドが閉じる @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 止めた後で、知らせる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Option<Hwnd>) -> Result<(), End>)]
pub(super) fn stop(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, notify: Option<Hwnd>) -> Result<(), End> {
    advance(ctx, id)?;
    let at = position(ctx, id)?;
    halt(ctx, id, at)?;
    if deck(ctx, id)?.once {
        mcimovie::wake(ctx)?;
    }
    notify.into_iter().try_for_each(|target| tell(ctx, id, target, Notice::Finished))
}

/// 番号 `id` の装置を一時停止する。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`
/// - 後: 鳴っていれば今の位置で一時停止する。一時停止していれば何も変えない。止まっていれば MCIERR_NONAPPLICABLE_FUNCTION @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 今まで進めた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Result<(), Code>, End>)]
pub(super) fn pause(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Result<(), Code>, End> {
    advance(ctx, id)?;
    let at = position(ctx, id)?;
    let deck = deck(ctx, id)?;
    match deck.travel {
        Travel::Playing { .. } => {
            deck.travel = Travel::Paused { at };
            Ok(Ok(()))
        }
        Travel::Paused { .. } => Ok(Ok(())),
        Travel::Stopped { .. } => Ok(Err(Code::NonapplicableFunction)),
    }
}

/// 番号 `id` の装置の一時停止を解く。
///
/// # 契約
/// - 拒む: 印を立てられなければ `End`
/// - 後: 一時停止していれば続きから鳴る。鳴っていれば何も変えない。止まっていれば MCIERR_NONAPPLICABLE_FUNCTION @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鳴らし始めた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32) -> Result<Result<(), Code>, End>)]
pub(super) fn resume(ctx: &mut Ctx<'_, '_, Winmm>, id: u32) -> Result<Result<(), Code>, End> {
    advance(ctx, id)?;
    let now = ctx.now();
    let deck = deck(ctx, id)?;
    match deck.travel {
        Travel::Stopped { .. } => Ok(Err(Code::NonapplicableFunction)),
        Travel::Playing { .. } => Ok(Ok(())),
        Travel::Paused { at } => {
            deck.travel = Travel::Playing { anchor: now, base: at };
            mcimovie::wake(ctx)?;
            Ok(Ok(()))
        }
    }
}

/// 番号 `id` の装置の位置を変える。
///
/// # 契約
/// - 拒む: 知らせを積めなければ `End`
/// - 後: 範囲の誤りは [`Deck::goal`] の答え。他は前の再生を中断し、行き先で止まる @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 止めた後で、知らせる途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Goal) -> Result<Result<(), Code>, End>)]
pub(super) fn seek(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, goal: Goal) -> Result<Result<(), Code>, End> {
    advance(ctx, id)?;
    match deck(ctx, id)?.goal(goal) {
        Ok(at) => halt(ctx, id, at).map(Ok),
        Err(code) => Ok(Err(code)),
    }
}

/// 番号 `id` の装置の時の単位を変える。
///
/// # 契約
/// - 拒む: 装置が無ければ `End`
/// - 後: 時の単位が `unit` @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 装置が無ければ何も書かない
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, u32, Unit) -> Result<(), End>)]
pub(super) fn set_unit(ctx: &mut Ctx<'_, '_, Winmm>, id: u32, unit: Unit) -> Result<(), End> {
    deck(ctx, id)?.unit = unit;
    Ok(())
}

/// 番号 `id` の装置の状態の項目 `item` (MCI_STATUS_* の番号) の値。
///
/// # 契約
/// - 拒む: ファイルの無い装置の、長さの他の項目と、長さの他のトラックの値 (測っていない) は `Unsupported`
/// - 後: 項目の値。トラックは 1 だけで、他は MCIERR_OUTOFRANGE。録音の装置の番号は MCIERR_WAVE_INPUTSUNSUITABLE、装置に無い項目は MCIERR_UNSUPPORTED_FUNCTION @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 今まで進めた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, u32, Track) -> Result<Result<u32, Code>, End>)]
pub(super) fn status(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, item: u32, track: Track) -> Result<Result<u32, Code>, End> {
    advance(ctx, id)?;
    let at = position(ctx, id)?;
    let deck = deck(ctx, id)?;
    let Some(Media { clip, .. }) = &deck.media else {
        return if item == mci::STATUS_LENGTH { Ok(Err(Code::UnsupportedFunction)) } else { Err(unsupported(api, WinmmCase::EmptyWaveDevice)) };
    };
    let block = u32::from(clip.pcm.block());
    let value = match (item, track) {
        (mci::STATUS_LENGTH, Track::Whole | Track::Number(1)) => deck.unit.measure(clip.len, clip.rate, block),
        (mci::STATUS_LENGTH, Track::Number(_)) => return Ok(Err(Code::OutOfRange)),
        (mci::STATUS_POSITION, Track::Start) => 0,
        (_, Track::Number(_) | Track::Start) => return Err(unsupported(api, WinmmCase::UnmeasuredMciFlags)),
        (mci::STATUS_POSITION, Track::Whole) => deck.unit.measure(at, clip.rate, block),
        (mci::STATUS_MODE, Track::Whole) => match deck.travel {
            Travel::Stopped { .. } => MODE_STOP,
            Travel::Paused { .. } => MODE_PAUSE,
            Travel::Playing { .. } => MODE_PLAY,
        },
        (mci::STATUS_TRACKS | mci::STATUS_MEDIA | mci::STATUS_READY | mci::STATUS_TRACK | mci::STATUS_TAG, Track::Whole) => 1,
        (mci::STATUS_FORMAT, Track::Whole) => deck.unit.word(),
        (mci::STATUS_CHANNELS, Track::Whole) => u32::from(clip.pcm.channels()),
        (mci::STATUS_RATE, Track::Whole) => clip.pcm.rate(),
        (mci::STATUS_BYTES, Track::Whole) => clip.rate,
        (mci::STATUS_BLOCK, Track::Whole) => block,
        (mci::STATUS_BITS, Track::Whole) => u32::from(clip.pcm.bits()),
        (mci::STATUS_INPUT, Track::Whole) => return Ok(Err(Code::NoWaveInput)),
        (_, Track::Whole) => return Ok(Err(Code::UnsupportedFunction)),
    };
    Ok(Ok(value))
}

/// 状態の値 `mode` の名前。
///
/// # 契約
/// - 後: MCI_MODE_PLAY は playing、MCI_MODE_PAUSE は paused、他 (MCI_MODE_STOP) は stopped @test(answers_are_words)
///
/// 篩型で絞らない: 値はどれでも (選ぶだけ)
pub(super) const fn mode_name(mode: u32) -> &'static str {
    match mode {
        MODE_PLAY => "playing",
        MODE_PAUSE => "paused",
        _ => "stopped",
    }
}

/// WAVE の装置の能力の項目 `item` (MCI_GETDEVCAPS_* の番号) の値。
///
/// # 契約
/// - 拒む: 測っていない項目なら `None`
/// - 後: 録音・動画・取り出しはできず、入力の数は 0、出力の数は 1、装置の種類は WAVE、他はできる @kani(mci_capabilities) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (選ぶだけ)
pub(super) const fn capability(item: u32) -> Option<u32> {
    match item {
        1 | 3 | 7 | 0x4001 => Some(0),
        2 | 5 | 6 | 8 | 9 | 0x4002 => Some(1),
        4 => Some(DEVTYPE_WAVEFORM_AUDIO),
        _ => None,
    }
}

#[cfg(kani)]
mod proofs;
