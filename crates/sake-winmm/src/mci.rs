//! winmm の MCI の、文字列の命令 ([`super::mcistring`]) と構造体の命令 ([`super::mcicommand`]) が分け合うものと、装置の番号
//! (`mciGetDeviceIDA`・`mciGetDeviceIDW`)。
//!
//! 装置は WAVE ([`super::mciwave`]) と動画 ([`super::mcimovie`])。番号は両方で分け合い、最も小さい空いている数を使う。

use sake_save::Save;
use sake::end::End;
use sake::guest::Va;
use sake::win::api::{Api, api, unsupported};
use crate::cases::WinmmCase;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake::win::kernel32::folders::Chars;
use sake::win::args::Hwnd;
use sake::win::{Reply, state};

use super::Winmm;
use super::api::write_word;
use sake_winmm_core::code::Code;
use sake_winmm_core::words::Reach;
use super::{mciwave, needs};

/// 装置の番号の関数。
pub static APIS: [Api; 2] = [
    api!(Winmm, "mciGetDeviceIDA", mci_get_device_id_a, loads Unmeasured),
    api!(Winmm, "mciGetDeviceIDW", mci_get_device_id_w, loads Unmeasured),
];

/// WAVE の装置の種類の名前。
pub(super) const WAVEAUDIO: &str = "waveaudio";
/// 全ての装置を指す名前。
pub(super) const ALL: &str = "all";
/// 全ての装置を指す番号 (MCI_ALL_DEVICE_ID)。
pub(super) const ALL_DEVICES: u32 = u32::MAX;
/// 開かずに使える装置の種類。
const DEVICE_TYPES: [&str; 13] =
    ["cdaudio", WAVEAUDIO, "sequencer", "avivideo", "mpegvideo", "videodisc", "vcr", "overlay", "scanner", "digitalvideo", "dat", "other", "mmmovie"];

/// MCI_STATUS_LENGTH。
pub(super) const STATUS_LENGTH: u32 = 1;
/// MCI_STATUS_POSITION。
pub(super) const STATUS_POSITION: u32 = 2;
/// MCI_STATUS_NUMBER_OF_TRACKS。
pub(super) const STATUS_TRACKS: u32 = 3;
/// MCI_STATUS_MODE。
pub(super) const STATUS_MODE: u32 = 4;
/// MCI_STATUS_MEDIA_PRESENT。
pub(super) const STATUS_MEDIA: u32 = 5;
/// MCI_STATUS_TIME_FORMAT。
pub(super) const STATUS_FORMAT: u32 = 6;
/// MCI_STATUS_READY。
pub(super) const STATUS_READY: u32 = 7;
/// MCI_STATUS_CURRENT_TRACK。
pub(super) const STATUS_TRACK: u32 = 8;
/// MCI_WAVE_STATUS_FORMATTAG。
pub(super) const STATUS_TAG: u32 = 0x4001;
/// MCI_WAVE_STATUS_CHANNELS。
pub(super) const STATUS_CHANNELS: u32 = 0x4002;
/// MCI_WAVE_STATUS_SAMPLESPERSEC。
pub(super) const STATUS_RATE: u32 = 0x4003;
/// MCI_WAVE_STATUS_AVGBYTESPERSEC。
pub(super) const STATUS_BYTES: u32 = 0x4004;
/// MCI_WAVE_STATUS_BLOCKALIGN。
pub(super) const STATUS_BLOCK: u32 = 0x4005;
/// MCI_WAVE_STATUS_BITSPERSAMPLE。
pub(super) const STATUS_BITS: u32 = 0x4006;
/// MCI_WAVE_INPUT。
pub(super) const STATUS_INPUT: u32 = 0x4007;

/// プロセスの MCI の状態。
#[derive(Debug, Default, Save)]
pub struct Mci {
    /// 動画の装置を一度でも開こうとした (初めて開けたときだけ最後のエラーが違う)。
    #[save(1)]
    pub(super) used: bool,
    /// 開いていない別名への文字列の命令があった (初めてのものだけが最後のエラーを 0 にする)。
    #[save(2)]
    pub(super) missed: bool,
}

/// 最後のエラーを 0 にして 0 (MCI の成功) を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが 0 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(super) fn succeed(ctx: &mut Ctx<'_, '_, Winmm>) -> Result<Reply, End> {
    settle(ctx, Ok(()))
}

/// 装置の失敗: 最後のエラーを 0 にして `code` を返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが `code` の番号 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(super) fn fail(ctx: &mut Ctx<'_, '_, Winmm>, code: Code) -> Result<Reply, End> {
    settle(ctx, Err(code))
}

/// 装置の命令の結果を、最後のエラーを 0 にして返す。
///
/// # 契約
/// - 拒む: 最後のエラーを書けなければ `End`
/// - 後: 最後のエラーが 0 で、答えが 0 か誤りの番号 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
pub(super) fn settle(ctx: &mut Ctx<'_, '_, Winmm>, result: Result<(), Code>) -> Result<Reply, End> {
    ctx.set_last_error(WinError::SUCCESS)?;
    let word = match result {
        Ok(()) => 0,
        Err(code) => code.word(),
    };
    Ok(Reply::Return(word))
}

/// 新しい装置の番号。
///
/// # 契約
/// - 後: WAVE の装置にも動画の装置にも使っていない、1 から数えて最も小さい数 @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
pub(super) fn lowest_free(winmm: &Winmm) -> Result<u32, End> {
    (1..u32::MAX).find(|id| !winmm.decks.open(*id) && !winmm.movies.open(*id)).ok_or(state("MCI の装置の番号が尽きた"))
}

/// 構造体の語 `at` に `value` を書く。
///
/// # 契約
/// - 拒む: 書けなければ `Unsupported`
/// - 後: `at` に `value` がある @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Va, u32) -> Result<(), End>)]
pub(super) fn write_number(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, at: Va, value: u32) -> Result<(), End> {
    let (_, core, env) = ctx.parts();
    if write_word(core.process, env, at.get(), value)? { Ok(()) } else { Err(unsupported(api, WinmmCase::UnwritableMciStruct)) }
}

/// WAVE のファイルの名前の拡張子か。
///
/// # 契約
/// - 後: `.wav` で終われば (大文字と小文字を区別しない) 真 @test(wave_names_are_known_by_extension)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
pub(super) fn is_wave_name(name: &str) -> bool {
    std::path::Path::new(name).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
}

/// 名前 `name` を今使えない訳。
///
/// # 契約
/// - 拒む: 使っていない名前なら `None`
/// - 後: 使っている名前なら、別名 (`alias`) は MCIERR_DUPLICATE_ALIAS、ファイルの名前は MCIERR_DEVICE_OPEN @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
pub(super) fn taken(winmm: &Winmm, name: &str, alias: bool) -> Option<Code> {
    winmm.decks.named(name).map(|_| if alias { Code::DuplicateAlias } else { Code::DeviceOpen })
}

/// 開かずに使える装置の種類の名前か、空の名前か。
///
/// # 契約
/// - 後: 種類の名前 (大文字と小文字を区別しない) か空なら真 @test(sake::mcistring mcistring::device_type_names_are_unsupported)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
pub(super) fn known_type(name: &str) -> bool {
    name.is_empty() || DEVICE_TYPES.iter().any(|known| name.eq_ignore_ascii_case(known))
}

/// 種類の名前 `kind` (無ければファイルの拡張子) が WAVE の装置か。
///
/// # 契約
/// - 拒む: 他の装置の種類か、種類の無い他の拡張子 (測っていない) は `Unsupported`
/// - 後: WAVE なら成功、知らない種類なら MCIERR_INVALID_DEVICE_NAME @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 名前はどの長さでも (比べるだけ)
pub(super) fn wave_kind(api: &'static str, kind: Option<&str>, file: &str) -> Result<Result<(), Code>, End> {
    match kind {
        Some(kind) if kind.eq_ignore_ascii_case(WAVEAUDIO) => Ok(Ok(())),
        Some(kind) if !known_type(kind) => Ok(Err(Code::InvalidDeviceName)),
        None if is_wave_name(file) => Ok(Ok(())),
        Some(_) | None => Err(unsupported(api, WinmmCase::DeviceTypeOrEmptyName)),
    }
}

/// 再生を始める。知らせと終わりまでの待ちを一緒に求めたものは測っていない。
///
/// # 契約
/// - 拒む: 知らせと待ちの両方は `Unsupported`、[`mciwave::play`] の拒むもの
/// - 後: [`mciwave::play`] の答え @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 鳴らし始めた後で止まる
///
/// 篩型で絞らない: 番号はどの値でも (表を引くだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, u32, Reach, Option<Hwnd>, bool) -> Result<Result<(), Code>, End>)]
pub(super) fn play(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, id: u32, reach: Reach, notify: Option<Hwnd>, wait: bool) -> Result<Result<(), Code>, End> {
    if wait && notify.is_some() {
        return Err(unsupported(api, WinmmCase::UnmeasuredMciNotify));
    }
    mciwave::play(ctx, id, reach, notify)
}

/// mciGetDeviceIDA・W の処理。
///
/// # 契約
/// - 拒む: NULL か MAX_PATH を超える名前、装置の種類の名前、別のスレッドが開いた装置は `Unsupported`
/// - 後: 名前の合う装置の番号、all は全ての装置の番号、無ければ 0。最後のエラーは変えない @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 名前を読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, &str, Chars, u32) -> Result<Reply, End>)]
fn device_id(ctx: &mut Ctx<'_, '_, Winmm>, api: &'static str, chars: Chars, name: u32) -> Result<Reply, End> {
    let name = match needs::command_text(ctx, api, name, chars)? {
        Ok(text) => text,
        Err(reply) => return Ok(reply),
    };
    if name.eq_ignore_ascii_case(ALL) {
        return Ok(Reply::Return(ALL_DEVICES));
    }
    let Some((id, owner)) = ctx.dll().decks.named(&name) else {
        return if known_type(&name) { Err(unsupported(api, WinmmCase::DeviceTypeOrEmptyName)) } else { Ok(Reply::Return(0)) };
    };
    if owner == ctx.thread() { Ok(Reply::Return(id)) } else { Err(unsupported(api, WinmmCase::MciOfOtherThread)) }
}

/// `mciGetDeviceIDA`。
///
/// # 契約
/// - 拒む: [`device_id`] の拒むもの
/// - 後: [`device_id`] のバイトの形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`device_id`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va,)) -> Result<Reply, End>)]
fn mci_get_device_id_a(ctx: &mut Ctx<'_, '_, Winmm>, (name,): (Va,)) -> Result<Reply, End> {
    device_id(ctx, "mciGetDeviceIDA", Chars::Ansi, name.get())
}

/// `mciGetDeviceIDW`。
///
/// # 契約
/// - 拒む: [`device_id`] の拒むもの
/// - 後: [`device_id`] の UTF-16 の形 @test(sake::guests mciwave::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`device_id`] の失敗
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Winmm>, (Va,)) -> Result<Reply, End>)]
fn mci_get_device_id_w(ctx: &mut Ctx<'_, '_, Winmm>, (name,): (Va,)) -> Result<Reply, End> {
    device_id(ctx, "mciGetDeviceIDW", Chars::Wide, name.get())
}

#[cfg(test)]
mod tests {
    use super::is_wave_name;

    /// 拡張子は大文字と小文字を区別しない。
    #[test]
    fn wave_names_are_known_by_extension() {
        let known = ["a.wav", "B.WAV", "dir\\c.d.Wav"].map(is_wave_name);
        let unknown = ["se", "wav", "a.wave", "a.mp3"].map(is_wave_name);
        assert_eq!((known, unknown), ([true; 3], [false; 4]));
    }
}
