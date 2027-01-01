//! MCI の装置の名前と番号: 命令の文字列の読み方、開かずに使える装置の種類、`mciGetDeviceIDA`・`mciGetDeviceIDW`。
//!
//! 規則は Windows 実機 (guest/mciwave.golden)。

use kome::ThreadId;
use sake_kernel32_core::codepage::{self, CodePage};
use sake_kernel32_core::encoding::Encoding;
use sake_text::Wtf8;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::wave::decks::WaveDecks;

#[cfg(test)]
mod tests;

sake_core::cases! {
    /// MCI の名前と命令を読む関数と装置を探す関数の、扱わない使い方。
    MciCase {
        NullName = "NULL の名前",
        NameOverMaxPath = "MAX_PATH を超える名前",
        DeviceTypeOrEmptyName = "装置の種類の名前か空の名前",
        LoneSurrogateCommand = "サロゲートの片割れのある MCI の命令",
        MciOfOtherThread = "別のスレッドが開いた MCI の装置",
        UnmeasuredMciCommand = "測っていない MCI の命令",
        UnmeasuredMciFlags = "測っていない MCI の命令の旗か値",
        UnreadableMciStruct = "読めない MCI の命令の構造体",
        UnmeasuredAnsiName = "1252 の制御文字かサロゲートのある UTF-16 の名前",
        UnwritableAnswerBuffer = "書けない答えの入れ物",
        UnmeasuredAutoOpen = "開いていない WAVE のファイルの名前への、測っていない命令",
        UnmeasuredMciNotify = "測っていない MCI の命令への知らせ",
        UnmeasuredMciWord = "測っていない MCI の命令の語",
        BrokenWaveFile = "空か、開けないか、WAVE として読めない MCI のファイル",
        UnopenableMovie = "開けないか空の動画のファイル",
        SecondMovie = "二つ目の動画の装置",
        UnwritableMciStruct = "書けない MCI の命令の構造体",
        UnstartableMciWait = "待ちの資源が尽きた MCI の命令の待ち",
        BrokenMovie = "復号できない動画",
        MovieWithoutWindow = "映すウィンドウを決めない動画の再生",
        ScaledMovie = "動画と違う大きさに映す",
        SecondMovieWindow = "映すウィンドウの二度目の指定",
        EmptyWaveDevice = "ファイルの無い WAVE の装置への測っていない命令",
        UnmeasuredMciDevice = "開いていない装置の番号への測っていない命令",
        WideMovieCommand = "W 版か、測っていない旗の動画の装置の命令",
    }
}

/// WAVE の装置の種類の名前。
pub const WAVEAUDIO: &str = "waveaudio";
/// 全ての装置を指す名前。
pub const ALL: &str = "all";
/// 全ての装置を指す番号 (MCI_ALL_DEVICE_ID)。
pub const ALL_DEVICES: u32 = u32::MAX;
/// 開かずに使える装置の種類。
const DEVICE_TYPES: [&str; 13] =
    ["cdaudio", WAVEAUDIO, "sequencer", "avivideo", "mpegvideo", "videodisc", "vcr", "overlay", "scanner", "digitalvideo", "dat", "other", "mmmovie"];
/// 文字列の終わりの 0 まで含めて読む文字の数 (MAX_PATH)。
const TEXT_LIMIT: usize = 260;

/// 知らせの理由 (MM_MCINOTIFY の wParam)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// 命令を終えた (MCI_NOTIFY_SUCCESSFUL)。
    Finished,
    /// 途中で止めた (MCI_NOTIFY_ABORTED)。
    Aborted,
    /// 別の命令の知らせに置き換えた (MCI_NOTIFY_SUPERSEDED)。
    Superseded,
}

impl Notice {
    /// wParam の値。
    ///
    /// # 契約
    /// - 後: MCI_NOTIFY_SUCCESSFUL か MCI_NOTIFY_ABORTED か MCI_NOTIFY_SUPERSEDED @test(sake::guests mcistop::the_default_host_matches_windows) @test(sake::guests mcipause::the_default_host_matches_windows)
    #[must_use]
    pub const fn word(self) -> u32 {
        match self {
            Notice::Finished => 1,
            Notice::Superseded => 2,
            Notice::Aborted => 4,
        }
    }
}

/// 開かずに使える装置の種類の名前か、空の名前か。
///
/// # 契約
/// - 後: 種類の名前 (大文字と小文字を区別しない) か空なら真 @test(prop_device_types_are_known_in_any_case) @test(sake::mcistring mcistring::device_type_names_are_unsupported)
#[must_use]
pub fn known_type(name: &str) -> bool {
    name.is_empty() || DEVICE_TYPES.iter().any(|known| name.eq_ignore_ascii_case(known))
}

/// WAVE のファイルの名前の拡張子か。
///
/// # 契約
/// - 後: `.wav` で終われば (大文字と小文字を区別しない) 真 @test(prop_wave_names_end_with_the_extension)
#[must_use]
pub fn is_wave_name(name: &str) -> bool {
    std::path::Path::new(name).extension().is_some_and(|extension| extension.eq_ignore_ascii_case("wav"))
}

/// MCI の文字の引数の読み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reading {
    /// A 版か W 版か。
    pub encoding: Encoding,
    /// A 版の文字を読むコードページ。
    pub code_page: CodePage,
}

impl Reading {
    /// 番地 `at` の文字の引数を読んで文字にする。
    ///
    /// # 契約
    /// - 拒む: NULL か MAX_PATH を超える文字列、変換できないバイト、サロゲートの片割れ
    /// - 後: 既定の ANSI のコードページか UTF-16 から読んだ文字 @test(prop_command_text_is_read_in_both_forms) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// # Errors
    ///
    /// 読めない番地か、扱わない文字列。
    pub fn text(self, guest: &mut Guest<'_>, at: Va) -> Result<String, Halt> {
        if at.get() == 0 {
            return Err(Halt::Refused(MciCase::NullName.into()));
        }
        let too_long = || Halt::Refused(MciCase::NameOverMaxPath.into());
        let units = match self.encoding {
            Encoding::Ansi => {
                let bytes = guest.c_string(at, TEXT_LIMIT)?.ok_or_else(too_long)?;
                codepage::wide(&bytes, self.code_page)
            }
            Encoding::Wide => Some(guest.wide_string(at, TEXT_LIMIT)?.ok_or_else(too_long)?),
        };
        let text = units.and_then(|units| Wtf8::from_units(&units).as_str().map(str::to_owned));
        text.ok_or(Halt::Refused(MciCase::LoneSurrogateCommand.into()))
    }
}

/// 開いた装置を名前で探すもの。
pub trait DeviceNames {
    /// 名前 `name` (大文字と小文字を区別しない) の装置の番号と、開いたスレッド。
    fn device_named(&self, name: &str) -> Option<(u32, ThreadId)>;
}

impl DeviceNames for WaveDecks {
    fn device_named(&self, name: &str) -> Option<(u32, ThreadId)> {
        self.named(name)
    }
}

/// [`device_id_a`] と [`device_id_w`] の借りる状態。
pub struct Naming<'a> {
    /// 名前を読むゲストのメモリ。
    pub guest: Guest<'a>,
    /// 開いている装置。
    pub devices: &'a dyn DeviceNames,
    /// 呼んだスレッド。
    pub thread: ThreadId,
    /// A 版の名前のコードページ。
    pub code_page: CodePage,
}

impl Naming<'_> {
    /// 名前の合う装置の番号。
    ///
    /// # 契約
    /// - 拒む: [`Reading::text`] の拒むもの、開いていない装置の種類の名前、別のスレッドが開いた装置
    /// - 後: 名前の合う装置の番号、all は全ての装置の番号、無ければ 0。最後のエラーは変えない @test(prop_a_device_is_found_by_its_owner) @test(sake::guests mciwave::the_default_host_matches_windows)
    fn device_id(mut self, encoding: Encoding, name: Va) -> Result<Answer, Halt> {
        let name = Reading { encoding, code_page: self.code_page }.text(&mut self.guest, name)?;
        if name.eq_ignore_ascii_case(ALL) {
            return Ok(Answer::new(ALL_DEVICES));
        }
        let Some((id, owner)) = self.devices.device_named(&name) else {
            return if known_type(&name) { Err(Halt::Refused(MciCase::DeviceTypeOrEmptyName.into())) } else { Ok(Answer::new(0)) };
        };
        if owner == self.thread { Ok(Answer::new(id)) } else { Err(Halt::Refused(MciCase::MciOfOtherThread.into())) }
    }
}

/// `mciGetDeviceIDA`。
///
/// # 契約
/// - 後: バイトの名前の装置の番号 @test(prop_a_device_is_found_by_its_owner) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない名前か、扱わない名前。
pub fn mci_get_device_id_a(view: Naming<'_>, (name,): (Va,)) -> Result<Answer, Halt> {
    view.device_id(Encoding::Ansi, name)
}

/// `mciGetDeviceIDW`。
///
/// # 契約
/// - 後: UTF-16 の名前の装置の番号 @test(prop_a_device_is_found_by_its_owner) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// # Errors
///
/// 読めない名前か、扱わない名前。
pub fn mci_get_device_id_w(view: Naming<'_>, (name,): (Va,)) -> Result<Answer, Halt> {
    view.device_id(Encoding::Wide, name)
}
