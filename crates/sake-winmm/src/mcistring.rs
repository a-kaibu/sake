//! winmm の MCI の文字列の命令 (`mciSendStringA`・`mciSendStringW`)。
//!
//! 命令を読む段の誤りは最後のエラーを変えず、装置へ届いた命令は (失敗も) 0 にする。開いていない別名への命令は、プロセスで
//! 初めてのものだけが 0 にする (guest/mcistring.golden・mciwave.golden)。

use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::abi::{self, Guest};
use sake::win::leaf::called;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::DataLength;
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::kernel32::folders::Chars;
use sake::win::args::Hwnd;
use sake::win::Reply;

use super::Winmm;
use super::mci::{ALL, STATUS_FORMAT, STATUS_MEDIA, STATUS_MODE, STATUS_READY, WAVEAUDIO, fail, is_wave_name, known_type, play, settle, taken, wave_kind};
use sake_winmm_core::code::Code;
use sake_winmm_core::unit::Unit;
use super::mciwave::{self, After, Request};
use sake_winmm_core::words::{Line, Opening, Order, Wrong};
use super::needs;

/// 実装している MCI の文字列の関数。
pub static APIS: [Api; 2] = [
    api!(Winmm, "mciSendStringA", mci_send_string_a, loads Unmeasured),
    api!(Winmm, "mciSendStringW", mci_send_string_w, loads Unmeasured),
];

/// MCI_GETDEVCAPS_DEVICE_TYPE。
const CAPABILITY_TYPE: u32 = 4;

/// 数を答えるのに要る入れ物の文字数。符号つきの 32 ビットの十進の文字と終わりの 0 が収まる大きさ。
const NUMBER_ROOM: u32 = 12;

/// 文字列の命令の答え。入れ物に収まらないときの決まりが、種類ごとに違う。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Said {
    /// 数。
    Number(u32),
    /// winmm の持つ語 (状態、真偽、時の単位、装置の種類)。
    Word(&'static str),
    /// info の、装置の名前。
    Product,
    /// info の、ファイルの完全な名前。
    File(String),
}

impl Said {
    /// 答えの文の全て。
    ///
    /// # 契約
    /// - 後: 数は十進の文字、他はそのままの文 @test(answers_are_words) @test(sake::guests mciwave::the_default_host_matches_windows)
    fn text(&self) -> String {
        match self {
            Said::Number(value) => value.to_string(),
            Said::Word(word) => (*word).to_owned(),
            Said::Product => "Sound".to_owned(),
            Said::File(full) => full.clone(),
        }
    }

    /// info の答えか。
    ///
    /// # 契約
    /// - 後: 装置の名前とファイルの名前なら真 @test(sake::guests mciwave::the_default_host_matches_windows)
    const fn informs(&self) -> bool {
        match self {
            Said::Product | Said::File(_) => true,
            Said::Number(_) | Said::Word(_) => false,
        }
    }
}

/// 文字列の命令の、呼ばれた関数と答えの入れ物。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) struct Talk {
    #[save(1)]
    api: &'static Api,
    #[save(2)]
    chars: Chars,
    #[save(3)]
    at: Va,
    /// 入れ物の文字数。
    #[save(4)]
    size: u32,
    /// 最後のエラーを変えない (開いていないファイルの名前への命令)。
    #[save(5)]
    silent: bool,
}

impl Talk {
    /// 答えの入れ物へ文字の単位の並びを書く。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物は `Unsupported`、既定の ANSI のコードページに無い文字は `End`
    /// - 後: NULL でなく、A 版で大きさ 0 でもなければ、`text` と終わりの 0 が関数の文字の形で入る @test(sake::guests mciwave::the_default_host_matches_windows) @test(sake::guests mcistring::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    ///
    /// 篩型で絞らない: 文はどの長さでも (写すだけ)
    #[flux_rs::spec(fn(Talk, &mut Ctx<Winmm>, &str) -> Result<(), End>)]
    fn put(self, ctx: &mut Ctx<'_, '_, Winmm>, text: &str) -> Result<(), End> {
        if self.at.get() == 0 || self.chars == Chars::Ansi && self.size == 0 {
            return Ok(());
        }
        let bytes = needs::answer_text(ctx, self.api.name, text, self.chars)?;
        let (_, core, env) = ctx.parts();
        abi::write_bytes(core.process, env, self.at, &bytes).or_fault()?.map_err(|_| unsupported(self.api.name, WinmmCase::UnwritableAnswerBuffer))
    }

    /// 答えの入れ物を空の文字列にする。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物は `Unsupported`
    /// - 後: NULL でなければ (W 版は大きさ 0 でも、A 版は大きさ 0 なら触れない)、初めの文字が 0 @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    pub(super) fn clear(self, ctx: &mut Ctx<'_, '_, Winmm>) -> Result<(), End> {
        self.put(ctx, "")
    }

    /// `said` を答える。
    ///
    /// # 契約
    /// - 拒む: [`Talk::put`] の拒むもの。既定の ANSI のコードページで一文字が一バイトでない文を縮めることは `UnmeasuredAnsiName`
    /// - 後: 大きさ 0 なら [`Talk::clear`] をして、info は MCIERR_PARAM_OVERFLOW、他は 0。数は [`NUMBER_ROOM`] に満たない入れ物なら空にして MCIERR_PARAM_OVERFLOW。他は終わりの 0 と合わせて収まるだけ書き、ファイルの名前が縮んだときだけ MCIERR_PARAM_OVERFLOW。W 版の info は入れ物の終わりの文字も 0 @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    pub(super) fn answer(self, ctx: &mut Ctx<'_, '_, Winmm>, said: &Said) -> Result<Reply, End> {
        let Some(last) = self.size.checked_sub(1) else {
            return self.done(ctx, if said.informs() { Err(Code::AnswerOverflow) } else { Ok(()) });
        };
        if self.at.get() == 0 {
            return self.settle(ctx, Ok(()));
        }
        if matches!(said, Said::Number(_)) && self.size < NUMBER_ROOM {
            return self.done(ctx, Err(Code::AnswerOverflow));
        }
        let text = said.text();
        let kept = needs::shortened(ctx, self.api.name, &text, self.chars, sake::guest::host_len(last))?;
        self.put(ctx, kept.absent(Absent::Declined, text.as_str()))?;
        if said.informs() && self.chars == Chars::Wide {
            let end = self.at.get().wrapping_add(last.wrapping_mul(2));
            let (_, core, env) = ctx.parts();
            abi::write_bytes(core.process, env, Va::new(end), &[0, 0]).or_fault()?.map_err(|_| unsupported(self.api.name, WinmmCase::UnwritableAnswerBuffer))?;
        }
        self.settle(ctx, if kept.is_some() && matches!(said, Said::File(_)) { Err(Code::AnswerOverflow) } else { Ok(()) })
    }

    /// 命令を読む段の誤りを答える。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物は `Unsupported`
    /// - 後: 入れ物を空にして `code`。最後のエラーは変えない @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    fn reject(self, ctx: &mut Ctx<'_, '_, Winmm>, code: Code) -> Result<Reply, End> {
        self.clear(ctx)?;
        Ok(Reply::Return(code.word()))
    }

    /// 装置の命令の結果を答える。
    ///
    /// # 契約
    /// - 拒む: 書けない入れ物は `Unsupported`
    /// - 後: 入れ物を空にして [`Talk::settle`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    pub(super) fn done(self, ctx: &mut Ctx<'_, '_, Winmm>, result: Result<(), Code>) -> Result<Reply, End> {
        self.clear(ctx)?;
        self.settle(ctx, result)
    }

    /// 装置の命令の結果を、入れ物に触れずに答える。
    ///
    /// # 契約
    /// - 拒む: 最後のエラーを書けなければ `End`
    /// - 後: 0 か誤りの番号。最後のエラーは、開いていないファイルの名前への命令なら変えず、他は 0 @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
    fn settle(self, ctx: &mut Ctx<'_, '_, Winmm>, result: Result<(), Code>) -> Result<Reply, End> {
        if !self.silent {
            return settle(ctx, result);
        }
        let word = match result {
            Ok(()) => 0,
            Err(code) => code.word(),
        };
        Ok(Reply::Return(word))
    }

    /// 旗の語の誤りを答える。
    ///
    /// # 契約
    /// - 拒む: 測っていない語は `Unsupported`、書けない入れ物も `Unsupported`
    /// - 後: [`Talk::reject`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
    /// - 変える: ctx
    /// - 失敗: 変えうる ctx — 書く途中で止まる
    fn wrong(self, ctx: &mut Ctx<'_, '_, Winmm>, wrong: Wrong) -> Result<Reply, End> {
        match wrong {
            Wrong::Code(code) => self.reject(ctx, code),
            Wrong::Unmeasured => Err(unsupported(self.api.name, WinmmCase::UnmeasuredMciWord)),
        }
    }
}

/// mciSendStringA・W の処理。
///
/// # 契約
/// - 拒む: NULL か MAX_PATH を超える命令、測っていない命令や語、開いていない装置の種類の名前、別のスレッドが開いた装置、書けない答えの入れ物は `Unsupported`
/// - 後: 読む段の誤りはその番号で、最後のエラーを変えない。開いていない別名は MCIERR_INVALID_DEVICE_NAME (知らせを求めれば MCIERR_NOTIFY_ON_AUTO_OPEN) で、プロセスで初めてのものだけが最後のエラーを 0 にする。装置へ届いた命令は最後のエラーを 0 にして (ファイルの名前への play が開いた装置なら変えずに) [`device`] の答え @test(sake::guests mcistring::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 命令の途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Chars, (Va, Va, DataLength, Hwnd)) -> Result<Reply, End>)]
fn send_string(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, (command, at, size, callback): (Va, Va, DataLength, Hwnd)) -> Result<Reply, End> {
    let talk = Talk { api: called(crate::TABLES, api)?, chars, at, size: size.0, silent: false };
    let text = match needs::command_text(ctx, api, command.get(), chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    let line = match Line::read(&text) {
        Ok(line) => line,
        Err(wrong) => return talk.wrong(ctx, wrong),
    };
    if let Ok(Order::Open(opening)) = line.order {
        if line.ending.notify {
            return Err(unsupported(api, WinmmCase::UnmeasuredMciNotify));
        }
        return open_text(ctx, talk, line.name, opening);
    }
    if line.name.eq_ignore_ascii_case(ALL) {
        return all(ctx, talk, &line);
    }
    match ctx.dll().decks.named(&line.name) {
        Some((id, owner)) if owner == ctx.thread() => match line.order {
            Ok(ref order) => device(ctx, Talk { silent: ctx.dll().decks.auto_opened(id), ..talk }, id, order, line.ending.wait, line.ending.notify.then_some(Hwnd(callback.0))),
            Err(wrong) => talk.wrong(ctx, wrong),
        },
        Some(_) => Err(unsupported(api, WinmmCase::MciOfOtherThread)),
        None => unopened(ctx, talk, line),
    }
}

/// `all` への命令。
///
/// # 契約
/// - 拒む: close の他の命令、知らせ、動画の装置を開いているとき (測っていない) は `Unsupported`
/// - 後: 全ての装置を閉じて 0。最後のエラーは、開いていた装置があれば 0、無ければ変えない @test(sake::guests mciwave::the_default_host_matches_windows) @test(sake::mciwave mciwave::a_machine_without_speakers_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 閉じる途中で止まる
fn all(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, line: &Line) -> Result<Reply, End> {
    if line.order != Ok(Order::Close) || line.ending.notify || ctx.dll().movies.any_open() {
        return Err(unsupported(talk.api.name, WinmmCase::DeviceTypeOrEmptyName));
    }
    let ids = ctx.dll().decks.ids();
    if ids.is_empty() {
        talk.clear(ctx)?;
        return Ok(Reply::Return(0));
    }
    for id in ids {
        if ctx.dll().decks.owner(id) != Some(ctx.thread()) {
            return Err(unsupported(talk.api.name, WinmmCase::MciOfOtherThread));
        }
        mciwave::drop_deck(ctx, id)?;
    }
    talk.done(ctx, Ok(()))
}

/// 開いていない名前への命令。
///
/// # 契約
/// - 拒む: 装置の種類の名前、WAVE のファイルの名前への stop・pause・resume・seek・set (測っていない) は `Unsupported`
/// - 後: WAVE のファイルの名前への play・status・capability・info は、開いて命令をして閉じる (最後のエラーは変えない)。close は開いていない別名と同じ。知らせを求めれば MCIERR_NOTIFY_ON_AUTO_OPEN。他は MCIERR_INVALID_DEVICE_NAME で、プロセスで初めてのものだけが最後のエラーを 0 にする @test(sake::guests mciwave::the_default_host_matches_windows) @test(sake::guests mcistring::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開くか答えを書く途中で止まる
fn unopened(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, line: Line) -> Result<Reply, End> {
    let Line { name, order, ending } = line;
    if known_type(&name) {
        return Err(unsupported(talk.api.name, WinmmCase::DeviceTypeOrEmptyName));
    }
    if ending.notify {
        return talk.reject(ctx, Code::NotifyOnAutoOpen);
    }
    if is_wave_name(&name) {
        let order = match order {
            Ok(Order::Close) => return miss(ctx, talk),
            Ok(order @ (Order::Play(_) | Order::Status(..) | Order::Capability(_) | Order::Product | Order::File)) => order,
            Ok(Order::Open(_) | Order::Stop | Order::Pause | Order::Resume | Order::Seek(_) | Order::SetUnit(_)) | Err(_) => {
                return Err(unsupported(talk.api.name, WinmmCase::UnmeasuredAutoOpen));
            }
        };
        let (path, full) = needs::wave_file(ctx, talk.api.name, &name)?;
        return mciwave::open(ctx, &path, Request { api: talk.api, name, full, after: After::Once { talk: Talk { silent: true, ..talk }, order, wait: ending.wait } });
    }
    miss(ctx, talk)
}

/// 開いていない別名への命令の答え。
///
/// # 契約
/// - 拒む: 書けない答えの入れ物は `Unsupported`
/// - 後: 入れ物を空にして MCIERR_INVALID_DEVICE_NAME。プロセスで初めてのものだけが最後のエラーを 0 にする @test(sake::guests mcistring::the_default_host_matches_windows) @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
fn miss(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk) -> Result<Reply, End> {
    talk.clear(ctx)?;
    if std::mem::replace(&mut ctx.dll_mut().mci.missed, true) {
        return Ok(Reply::Return(Code::InvalidDeviceName.word()));
    }
    fail(ctx, Code::InvalidDeviceName)
}

/// 文字列の open。
///
/// # 契約
/// - 拒む: WAVE でない種類か拡張子、開けないファイルは `Unsupported`
/// - 後: 使っている別名は MCIERR_DUPLICATE_ALIAS (最後のエラーを変えない)、知らない種類は MCIERR_INVALID_DEVICE_NAME。waveaudio だけならファイルの無い装置を開き、他はファイルを読んで開く ([`mciwave::open`])。答えは番号の文字 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ファイルを開くか答えを書く途中で止まる
fn open_text(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, file: String, Opening { kind, alias }: Opening) -> Result<Reply, End> {
    if let Some(code) = taken(ctx.dll(), alias.as_deref().absent(Absent::Omitted, &file), alias.is_some()) {
        return talk.reject(ctx, code);
    }
    if kind.is_none() && file.eq_ignore_ascii_case(WAVEAUDIO) {
        let id = mciwave::open_empty(ctx, alias.absent(Absent::Omitted, file))?;
        return talk.answer(ctx, &Said::Number(id));
    }
    if let Err(code) = wave_kind(talk.api.name, kind.as_deref(), &file)? {
        return talk.done(ctx, Err(code));
    }
    let (path, full) = needs::wave_file(ctx, talk.api.name, &file)?;
    mciwave::open(ctx, &path, Request { api: talk.api, name: alias.absent(Absent::Omitted, file), full, after: After::Text(talk) })
}

/// 開いている WAVE の装置 `id` への文字列の命令。`notify` は知らせを求めたウィンドウ。
///
/// # 契約
/// - 拒む: 再生と停止の他の命令への知らせ (測っていない)、各々の命令の拒むものは `End`
/// - 後: 命令をして、答えの文字を書き、最後のエラーは [`Talk::settle`] のとおり @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 命令の途中で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, Talk, u32, &Order, bool, Option<Hwnd>) -> Result<Reply, End>)]
pub(super) fn device(ctx: &mut Ctx<'_, '_, Winmm>, talk: Talk, id: u32, order: &Order, wait: bool, notify: Option<Hwnd>) -> Result<Reply, End> {
    if notify.is_some() && !matches!(order, Order::Play(_) | Order::Stop) {
        return Err(unsupported(talk.api.name, WinmmCase::UnmeasuredMciNotify));
    }
    let result = match order {
        Order::Play(reach) => {
            let started = play(ctx, talk.api.name, id, *reach, notify, wait)?;
            if started.is_ok() && wait {
                talk.clear(ctx)?;
                return mciwave::wait_for_end(ctx, id);
            }
            started
        }
        Order::Stop => Ok(mciwave::stop(ctx, id, notify)?),
        Order::Pause => mciwave::pause(ctx, id)?,
        Order::Resume => mciwave::resume(ctx, id)?,
        Order::Seek(goal) => mciwave::seek(ctx, id, *goal)?,
        Order::SetUnit(unit) => Ok(mciwave::set_unit(ctx, id, *unit)?),
        Order::Close => Ok(mciwave::drop_deck(ctx, id)?),
        Order::Status(item, track) => {
            return match mciwave::status(ctx, talk.api.name, id, *item, *track)? {
                Ok(value) => {
                    let said = status_answer(ctx.dll().decks.unit(id), *item, value);
                    talk.answer(ctx, &said)
                }
                Err(code) => talk.done(ctx, Err(code)),
            };
        }
        Order::Capability(item) => {
            let value = sake_winmm_core::wave::status::capability(*item).ok_or(unsupported(talk.api.name, WinmmCase::UnmeasuredMciWord))?;
            return talk.answer(ctx, &Said::Word(if *item == CAPABILITY_TYPE { WAVEAUDIO } else { truth(value) }));
        }
        Order::Product => return talk.answer(ctx, &Said::Product),
        Order::File => {
            let full = ctx.dll().decks.file(id).ok_or(unsupported(talk.api.name, WinmmCase::EmptyWaveDevice))?;
            return talk.answer(ctx, &Said::File(full));
        }
        Order::Open(_) => return Err(sake::win::state("open が開いた装置へ届いた")),
    };
    talk.done(ctx, result)
}

/// 真偽の答えの文字。
///
/// # 契約
/// - 後: 0 なら false、他は true @test(answers_are_words)
///
/// 篩型で絞らない: 値はどれでも (0 と比べるだけ)
const fn truth(value: u32) -> &'static str {
    if value == 0 { "false" } else { "true" }
}

/// status の項目 `item` の値 `value` の答え。
///
/// # 契約
/// - 後: 状態と時の単位は名前、用意と媒体の有無は真偽、他は数 @test(answers_are_words) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 値はどれでも (写すだけ)
const fn status_answer(unit: Option<Unit>, item: u32, value: u32) -> Said {
    match (item, unit) {
        (STATUS_MODE, _) => Said::Word(sake_winmm_core::wave::status::mode_name(value)),
        (STATUS_FORMAT, Some(unit)) => Said::Word(unit.name()),
        (STATUS_MEDIA | STATUS_READY, _) => Said::Word(truth(value)),
        _ => Said::Number(value),
    }
}

/// `mciSendStringA`。
///
/// # 契約
/// - 拒む: [`send_string`] の拒むもの
/// - 後: [`send_string`] のバイトの形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`send_string`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Va, DataLength, Hwnd)) -> Result<Reply, End>)]
fn mci_send_string_a(ctx: &mut Ctx<'_, '_, Winmm>, args: (Va, Va, DataLength, Hwnd)) -> Result<Reply, End> {
    send_string(ctx, "mciSendStringA", Chars::Ansi, args)
}

/// `mciSendStringW`。
///
/// # 契約
/// - 拒む: [`send_string`] の拒むもの
/// - 後: [`send_string`] の UTF-16 の形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`send_string`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va, Va, DataLength, Hwnd)) -> Result<Reply, End>)]
fn mci_send_string_w(ctx: &mut Ctx<'_, '_, Winmm>, args: (Va, Va, DataLength, Hwnd)) -> Result<Reply, End> {
    send_string(ctx, "mciSendStringW", Chars::Wide, args)
}

#[cfg(test)]
mod tests {
    use sake_winmm_core::wave::status::STATUS_LENGTH;
    use super::{STATUS_FORMAT, STATUS_MODE, STATUS_READY, Unit, status_answer};

    /// 答えの文字は項目ごとに名前か真偽か数。
    #[test]
    fn answers_are_words() {
        let text = |item, value| status_answer(Some(Unit::Samples), item, value).text();
        assert_eq!([text(STATUS_MODE, 0x20D), text(STATUS_MODE, 0x20E), text(STATUS_MODE, 0x211)], ["stopped", "playing", "paused"]);
        assert_eq!([text(STATUS_FORMAT, 9), text(STATUS_READY, 1), text(STATUS_READY, 0), text(STATUS_LENGTH, 250)], ["samples", "true", "false", "250"]);
    }
}
