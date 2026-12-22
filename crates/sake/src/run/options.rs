//! 実行の設定と結果。

use kome::{Instant, Limits};

use crate::end::End;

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
}

/// ゲストから見える画面の、始めの大きさ。Windows 実機で測った大きさだけがある (guest/screenhd.golden ほか)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Screen {
    /// 1024x768 (CI の Windows 実機と同じ)。
    #[default]
    Xga,
    /// 1280x720。横に長い画面を要る作品のため。
    Hd,
}

impl Screen {
    /// 測った全ての大きさ。
    pub const ALL: [Screen; 2] = [Screen::Xga, Screen::Hd];

    /// 幅と高さ (画素)。
    ///
    /// # 契約
    /// - 後: どちらも 640・480 以上の、記録の形の名前と同じ大きさ @test(sake::guests screenhd::the_default_host_matches_windows) @kani(user_screen_metrics_follow_the_screen)
    #[must_use]
    ///
    /// 篩型で絞らない: 引数の種類ごとに決まった値を返すだけ
    #[flux_rs::spec(fn(Self) -> (i32, i32))]
    pub const fn size(self) -> (i32, i32) {
        match self {
            Screen::Xga => (1024, 768),
            Screen::Hd => (1280, 720),
        }
    }

    /// 記録の形の名前。
    ///
    /// # 契約
    /// - 後: 記録の形の名前 (`from_name` で戻る) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Screen::Xga => "1024x768",
            Screen::Hd => "1280x720",
        }
    }

    /// 記録の形の名前から。
    ///
    /// # 契約
    /// - 拒む: 知らない名前なら `None`
    /// - 後: その名前の大きさ (`name` の逆) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub fn from_name(name: &str) -> Option<Screen> {
        Screen::ALL.into_iter().find(|screen| screen.name() == name)
    }
}

/// ゲストから見える既定の ANSI コードページ (機械の地域の設定)。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CodePage {
    /// 932 (日本語、Shift_JIS)。日本語の作品のため既定にする。
    #[default]
    Japanese,
    /// 1252 (西欧。CI の Windows 実機と同じ)。
    Western,
}

impl CodePage {
    /// コードページの番号。
    ///
    /// # 契約
    /// - 後: 932 か 1252 @test(sake::guests acp::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn number(self) -> u32 {
        match self {
            CodePage::Japanese => 932,
            CodePage::Western => 1252,
        }
    }

    /// 同じ地域の設定の OEM コードページの番号 (コンソールの始めのコードページ)。
    ///
    /// # 契約
    /// - 後: 932 なら 932、1252 なら 437 @test(sake::guests concode::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 番号はどの値でも (欄を返すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn oem(self) -> u32 {
        match self {
            CodePage::Japanese => 932,
            CodePage::Western => 437,
        }
    }

    /// 記録の形の名前 (番号の十進)。
    ///
    /// # 契約
    /// - 後: 記録の形の名前 (`from_name` で戻る) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            CodePage::Japanese => "932",
            CodePage::Western => "1252",
        }
    }

    /// 記録の形の名前から。
    ///
    /// # 契約
    /// - 拒む: 知らない名前なら `None`
    /// - 後: その名前のコードページ (`name` の逆) @test(any_recorded_run_replays_the_same)
    #[must_use]
    pub fn from_name(name: &str) -> Option<CodePage> {
        [CodePage::Japanese, CodePage::Western].into_iter().find(|page| page.name() == name)
    }
}

/// ゲストから見える音の出力装置。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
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
        Options { step_limit: 1_000_000_000, limits: Limits::DEFAULT, speakers: Speakers::Virtual, code_page: CodePage::Japanese, screen: Screen::Xga }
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
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FontList {
    /// 受け取ったフォントのファイル ([`Program::fonts`]) の面だけ。機械に有るフォントは受け取ったファイルが全てで、一覧に出た書体は
    /// どれも選んで描ける。
    #[default]
    Supplied,
    /// Windows 実機で測った一覧の全て。その機械の出力と比べるときに使う (ファイルを受け取っていない書体も一覧に出るので、選べば止まる)。
    Measured,
}

impl FontList {
    /// コマンドの選択肢の名前 (`sake run --font-list`) から。
    ///
    /// # 契約
    /// - 拒む: 知らない名前なら `None`
    /// - 後: "supplied" は `Supplied`、"measured" は `Measured` @test(sake-cli::cli the_measured_font_list_matches_windows)
    #[must_use]
    pub fn from_name(name: &str) -> Option<FontList> {
        match name {
            "supplied" => Some(FontList::Supplied),
            "measured" => Some(FontList::Measured),
            _ => None,
        }
    }

    /// 測った一覧の書体のうち、受け取ったファイルに面が有るか `held` のものを、一覧に出すか。
    ///
    /// # 契約
    /// - 後: 測った一覧の全てを出すか、ファイルに面が有れば真 @kani(font_list_shows)
    #[must_use]
    ///
    /// 篩型で絞らない: 二つの真偽を合わせるだけ
    #[flux_rs::spec(fn(Self, bool) -> bool)]
    pub const fn shows(self, held: bool) -> bool {
        match self {
            FontList::Supplied => held,
            FontList::Measured => true,
        }
    }
}

/// 実行ファイルと同じ所にある DLL 一つ。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Library<'a> {
    /// ファイルの名前 (大文字と小文字は区別しない)。
    pub name: &'a str,
    /// 中身。互換層は写さずに分け持ち、DLL を読み込むたびにここから読む (ホストが読んだ中身を、互換層がもう一つ
    /// 写して実行の終わりまで持たない)。
    pub bytes: std::rc::Rc<[u8]>,
}

/// 実行ファイルの名前 (記憶域の根 `C:\` に置く)。制御文字と、パスの区切りとファイル名に
/// 使えない文字 (`\ / : * ? " < > |`) を含まず、空でない。ASCII でない文字は、プロセスが
/// 読むとき既定の ANSI コードページのバイトにする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExeName<'a>(&'a str);

impl<'a> ExeName<'a> {
    /// 名前として使えなければ `None`。
    ///
    /// # 契約
    /// - 拒む: 空、または制御文字 (U+0000..U+001F・U+007F) か `\ / : * ? " < > |` を含めば `None`。ASCII でない文字は受ける
    ///   (ゲストが見る ANSI のバイトは、プロセスを始めるときに既定の ANSI コードページで作る)
    /// - 後: 実行ファイルの名前 @test(names_take_only_plain_file_names)
    #[must_use]
    pub fn new(name: &'a str) -> Option<Self> {
        let usable = |ch: char| !ch.is_ascii_control() && !"\\/:*?\"<>|".contains(ch);
        (!name.is_empty() && name.chars().all(usable)).then_some(ExeName(name))
    }

    /// 名前の文字。
    ///
    /// # 契約
    /// - 後: 名前の文字 @test(the_command_line_quotes_the_path_and_appends_the_arguments)
    #[must_use]
    pub const fn get(self) -> &'a str {
        self.0
    }
}

/// 名前を与えない実行の、実行ファイルの名前。製品のコードは実行ファイルの名前を書かない
/// (lint compat-titles) ので、拡張子を付けない。
pub const DEFAULT_NAME: ExeName<'static> = ExeName("program");

/// コマンド行の、実行ファイルの名前の後の引数の部分。表示できる ASCII と空白・タブだけ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arguments<'a>(&'a str);

impl<'a> Arguments<'a> {
    /// 引数が無い。
    pub const NONE: Arguments<'static> = Arguments("");

    /// 引数として使えなければ `None`。
    ///
    /// # 契約
    /// - 拒む: タブと印字できる ASCII の他の文字を含めば `None`
    /// - 後: コマンド行の引数 @test(names_take_only_plain_file_names)
    #[must_use]
    pub fn new(text: &'a str) -> Option<Self> {
        text.bytes().all(|byte| byte == b'\t' || (0x20..=0x7E).contains(&byte)).then_some(Arguments(text))
    }

    /// 引数の文字。
    ///
    /// # 契約
    /// - 後: 引数の文字 @test(the_command_line_quotes_the_path_and_appends_the_arguments)
    #[must_use]
    pub const fn get(self) -> &'a str {
        self.0
    }
}

/// 実行するもの: 実行ファイルと、同じ所にある DLL (import の名前で探す)、実行ファイルの名前と引数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Program<'a> {
    /// 実行ファイル。
    pub exe: &'a [u8],
    /// 同じ所の DLL。
    pub libraries: &'a [Library<'a>],
    /// 実行ファイルの名前 (GetModuleFileNameA と GetCommandLineA が見る)。
    pub name: ExeName<'a>,
    /// コマンド行の引数 (GetCommandLineA は `"C:\<名前>"` の後に空白一つと引数を続ける)。
    pub arguments: Arguments<'a>,
    /// 機械のフォントのファイル (無ければシステムのフォントを選ぶ関数は止まる)。
    pub fonts: &'a [MachineFont<'a>],
    /// 書体の列挙が一覧に出す書体。
    pub font_list: FontList,
}

impl<'a> From<&'a [u8]> for Program<'a> {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (持つだけ)
    #[flux_rs::spec(fn(&[u8]) -> Program)]
    fn from(exe: &'a [u8]) -> Program<'a> {
        Program::exe(exe)
    }
}

impl<'a> From<&'a Vec<u8>> for Program<'a> {
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (持つだけ)
    #[flux_rs::spec(fn(&Vec<u8>) -> Program)]
    fn from(exe: &'a Vec<u8>) -> Program<'a> {
        Program::exe(exe)
    }
}

impl<'a> Program<'a> {
    /// DLL を伴わない実行ファイル。
    ///
    /// # 契約
    /// - 後: DLL を伴わず、既定の名前で引数の無い実行ファイル @test(the_command_line_quotes_the_path_and_appends_the_arguments)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(&[u8]) -> Program)]
    pub const fn exe(exe: &'a [u8]) -> Program<'a> {
        Program { exe, libraries: &[], name: DEFAULT_NAME, arguments: Arguments::NONE, fonts: &[], font_list: FontList::Supplied }
    }

    /// 同じ所の DLL を伴う。
    ///
    /// # 契約
    /// - 後: 同じ所の DLL を `libraries` にした実行するもの @test(exports_are_read_by_name_ordinal_and_forward)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(Self, &[Library]) -> Program)]
    pub const fn with_libraries(self, libraries: &'a [Library<'a>]) -> Program<'a> {
        Program { libraries, ..self }
    }

    /// 実行ファイルの名前を変える。
    ///
    /// # 契約
    /// - 後: 実行ファイルの名前を `name` にした実行するもの @test(the_command_line_quotes_the_path_and_appends_the_arguments)
    #[must_use]
    pub const fn named(self, name: ExeName<'a>) -> Program<'a> {
        Program { name, ..self }
    }

    /// コマンド行の引数を与える。
    ///
    /// # 契約
    /// - 後: コマンド行の引数を `arguments` にした実行するもの @test(the_command_line_quotes_the_path_and_appends_the_arguments)
    #[must_use]
    pub const fn with_arguments(self, arguments: Arguments<'a>) -> Program<'a> {
        Program { arguments, ..self }
    }

    /// 機械のフォントのファイルを与える。
    ///
    /// # 契約
    /// - 後: 機械のフォントを `fonts` にした実行するもの @test(the_pgothic_dialog_font_has_measured_base_units)
    #[must_use]
    ///
    /// 篩型で絞らない: 切れ端はどの長さでも (内容をそのまま渡すだけ)
    #[flux_rs::spec(fn(Self, &[MachineFont]) -> Program)]
    pub const fn with_fonts(self, fonts: &'a [MachineFont<'a>]) -> Program<'a> {
        Program { fonts, ..self }
    }

    /// 書体の列挙が一覧に出す書体を選ぶ。
    ///
    /// # 契約
    /// - 後: 一覧に出す書体を `font_list` にした実行するもの @test(the_supplied_list_shows_only_faces_with_files)
    #[must_use]
    ///
    /// 篩型で絞らない: 二つの値のどちらかを持つだけ
    #[flux_rs::spec(fn(Self, FontList) -> Program)]
    pub const fn listing(self, font_list: FontList) -> Program<'a> {
        Program { font_list, ..self }
    }

    /// ゲストが見るコマンド行 (ANSI)。
    ///
    /// # 契約
    /// - 後: `"C:\名前"`、引数があれば空白と引数を続けたコマンド行 @test(the_command_line_quotes_the_path_and_appends_the_arguments)
    #[must_use]
    pub fn command_line(&self) -> String {
        let quoted = format!("\"C:\\{}\"", self.name.get());
        if self.arguments.get().is_empty() { quoted } else { format!("{quoted} {}", self.arguments.get()) }
    }
}

#[cfg(kani)]
mod proofs;
