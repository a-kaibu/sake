//! 実行の設定と結果。

use sake_save::Save;
use kome::{Instant, Limits};

pub use sake_host::screen::{Screen, UnknownScreen};
pub use sake_kernel32_core::codepage::CodePage;

use crate::end::End;
mod program;
pub use program::{Library, ExeName, DEFAULT_NAME, Arguments, join_arguments, Stdin, Program};

/// 実行の設定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    /// 実行する命令の数の上限。超えたら [`End::StepLimit`] で止める。
    pub step_limit: u64,
    /// kome の資源の上限。一度に実行権を借りて実行する命令の数 (`quantum`) もここで決める。
    pub limits: Limits,
    /// 音の出力装置 (ゲストの waveOutGetNumDevs と waveOutOpen が見る)。
    pub speakers: Speakers,
    /// 既定の ANSI コードページ (ゲストの GetACP と CP_ACP が見る)。
    pub code_page: CodePage,
    /// 画面の大きさ (ゲストの GetSystemMetrics・EnumDisplaySettingsA とデスクトップの長方形が見る)。
    pub screen: Screen,
    /// ポップアップメニューを開くか。
    pub popup_menus: PopupMenus,
    /// ゲストから見える OpenGL の版。
    pub opengl: OpenGl,
}

/// ゲストから見える OpenGL の版。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum OpenGl {
    /// 3D の装置のドライバーの無い機械の opengl32 (GDI Generic の 1.1)。
    #[default]
    Generic,
    /// ドライバーのある機械 (2.x)。Windows の答えは Microsoft の互換パックで測る。
    Driver,
}

/// ポップアップメニューを開くか。絵が Windows と同じ画素になるまで、画面を人が見る実行では開かない。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum PopupMenus {
    /// 開こうとすれば扱わない機能として止まる。
    #[default]
    Unsupported,
    /// 絵を描かずに開く (画面を読まずに木で操作する `sake agent`)。
    Undrawn,
}

/// ゲストから見える音の出力装置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum Speakers {
    /// 仮想の装置が一つ (鳴らした音はホストの Speaker へ渡す)。
    #[default]
    Virtual,
    /// 装置が無い (音の装置の無い機械。CI の Windows 実機と同じ)。
    None,
}

impl Speakers {
    /// 記録の形の名前。
    ///
    /// # 契約
    /// - 後: 記録の形の名前 (`from_name` で戻る) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Speakers::Virtual => "virtual",
            Speakers::None => "none",
        }
    }

    /// 記録の形の名前から。
    ///
    /// # 契約
    /// - 拒む: 知らない名前なら `None`
    /// - 後: その名前の音の装置 (`name` の逆) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub fn from_name(name: &str) -> Option<Speakers> {
        [Speakers::Virtual, Speakers::None].into_iter().find(|speakers| speakers.name() == name)
    }
}

impl Default for Options {
    fn default() -> Options {
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT, speakers: Speakers::Virtual, code_page: CodePage::Japanese, screen: Screen::Xga, popup_menus: PopupMenus::Unsupported, opengl: OpenGl::Generic }
    }
}

/// 実行の結果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Outcome {
    /// 終わり方。
    pub end: End,
    /// 実行した命令の数。
    pub steps: u64,
    /// 終わったときの仮想時刻。
    pub time: Instant,
    /// ゲストのメモリの実体の内容が、同時に最も多く占めたバイト数 (メモリの予算の guest)。
    pub peak_guest_bytes: u64,
}

/// 機械のフォントのファイル一つ (Windows の C:\Windows\Fonts のファイル。gdi32 がシステムのフォントとして選ぶ)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MachineFont<'a> {
    /// ファイルの名前。
    pub name: &'a str,
    /// 中身 (TrueType か TrueType の集まり)。
    pub bytes: &'a [u8],
}

/// 書体の列挙 (EnumFontFamiliesExA など) が一覧に出す書体。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub enum FontList {
    /// 受け取ったフォントのファイル ([`Program::fonts`]) の面だけ。機械に有るフォントは受け取ったファイルが全てで、一覧に出た書体は
    /// どれも選んで描ける。
    #[default]
    Supplied,
    /// Windows 実機で測った一覧の全て。その機械の出力と比べるときに使う (ファイルを受け取っていない書体も一覧に出るので、選べば止まる)。
    Measured,
}

impl FontList {
    /// 測った一覧の書体のうち、受け取ったファイルに面が有るか `held` のものを、一覧に出すか。
    ///
    /// # 契約
    /// - 後: 測った一覧の全てを出すか、ファイルに面が有れば真 @kani(font_list_shows)
    #[must_use]
    pub const fn shows(self, held: bool) -> bool {
        match self {
            FontList::Supplied => held,
            FontList::Measured => true,
        }
    }
}

#[cfg(kani)]
mod proofs;
#[cfg(test)]
mod tests;
