//! 走らせる物: 実行ファイルと、隣の DLL・書体・引数。

use super::*;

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

/// 名前を与えない実行の、実行ファイルの名前。製品のコードは実行ファイルの名前を書かないので、
/// 拡張子を付けない。
pub const DEFAULT_NAME: ExeName<'static> = ExeName("program");

/// コマンド行の、実行ファイルの名前の後の引数の部分。タブの他の制御文字を含まない。ASCII でない文字は、プロセスが読むとき既定の
/// ANSI コードページのバイトにする。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Arguments<'a>(&'a str);

impl<'a> Arguments<'a> {
    /// 引数が無い。
    pub const NONE: Arguments<'static> = Arguments("");

    /// 引数として使えなければ `None`。
    ///
    /// # 契約
    /// - 拒む: タブの他の制御文字 (U+0000..U+001F・U+007F) を含めば `None`
    /// - 後: コマンド行の引数 @test(names_take_only_plain_file_names)
    #[must_use]
    pub fn new(text: &'a str) -> Option<Self> {
        text.chars().all(|ch| ch == '\t' || !ch.is_ascii_control()).then_some(Arguments(text))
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

/// 引数の列を、Windows のプログラム (msvcrt の main の argv と CommandLineToArgvW) が同じ列に分けるコマンド行の部分にする。
///
/// # 契約
/// - 後: 空か、空白・タブ・`"` を含む引数だけを `"` で囲み、`"` の前と囲みの終わりの前の `\` を二倍にし、中の `"` に `\` を付けて、
///   空白一つで並べたもの @test(joined_arguments_split_back_into_the_same_list)
#[must_use]
pub fn join_arguments(arguments: &[String]) -> String {
    let mut line = String::new();
    for (at, argument) in arguments.iter().enumerate() {
        if at != 0 {
            line.push(' ');
        }
        if !argument.is_empty() && !argument.contains([' ', '\t', '"']) {
            line.push_str(argument);
            continue;
        }
        line.push('"');
        let mut slashes = 0usize;
        for ch in argument.chars() {
            if ch == '"' {
                line.extend(std::iter::repeat_n('\\', slashes.saturating_add(1)));
            }
            slashes = if ch == '\\' { slashes.saturating_add(1) } else { 0 };
            line.push(ch);
        }
        line.extend(std::iter::repeat_n('\\', slashes));
        line.push('"');
    }
    line
}

/// 実行するものの標準入力。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Stdin<'a> {
    /// NUL (何も読めない装置)。
    #[default]
    Nul,
    /// この中身を書き終えて、書く側を閉じたパイプ。
    Pipe(&'a [u8]),
    /// 書く側が開いたままのパイプ。[`crate::session::Session::feed_stdin`] で後から書き、
    /// [`crate::session::Session::close_stdin`] で閉じる。区切って進められない実行 ([`crate::run::run_program`]) では
    /// 誰も書かないので、読むと終わらない。
    Fed,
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
    /// 標準入力。
    pub stdin: Stdin<'a>,
}

impl<'a> From<&'a [u8]> for Program<'a> {
    fn from(exe: &'a [u8]) -> Program<'a> {
        Program::exe(exe)
    }
}

impl<'a> From<&'a Vec<u8>> for Program<'a> {
    fn from(exe: &'a Vec<u8>) -> Program<'a> {
        Program::exe(exe)
    }
}

impl<'a> Program<'a> {
    /// DLL を伴わない実行ファイル。
    ///
    /// # 契約
    /// - 後: DLL を伴わず、既定の名前で引数の無い、標準入力が NUL の実行ファイル @test(the_command_line_quotes_the_path_and_appends_the_arguments)
    #[must_use]
    pub const fn exe(exe: &'a [u8]) -> Program<'a> {
        Program { exe, libraries: &[], name: DEFAULT_NAME, arguments: Arguments::NONE, fonts: &[], font_list: FontList::Supplied, stdin: Stdin::Nul }
    }

    /// 同じ所の DLL を伴う。
    ///
    /// # 契約
    /// - 後: 同じ所の DLL を `libraries` にした実行するもの @test(exports_are_read_by_name_ordinal_and_forward)
    #[must_use]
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
    pub const fn with_fonts(self, fonts: &'a [MachineFont<'a>]) -> Program<'a> {
        Program { fonts, ..self }
    }

    /// 書体の列挙が一覧に出す書体を選ぶ。
    ///
    /// # 契約
    /// - 後: 一覧に出す書体を `font_list` にした実行するもの @test(the_supplied_list_shows_only_faces_with_files)
    #[must_use]
    pub const fn listing(self, font_list: FontList) -> Program<'a> {
        Program { font_list, ..self }
    }

    /// 標準入力を与える。
    ///
    /// # 契約
    /// - 後: 標準入力を `stdin` にした実行するもの @test(sake::guests stdinpipe::the_default_host_matches_windows)
    #[must_use]
    pub const fn with_stdin(self, stdin: Stdin<'a>) -> Program<'a> {
        Program { stdin, ..self }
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
