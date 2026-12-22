//! sake の試験基盤。guest/ の C のゲストをビルドした実行ファイルと、ゲストが読むデータを渡す。
//!
//! 同じ実行ファイルを Windows 実機でも動かし、`guest/*.golden` (Windows 実機の標準出力) と
//! 比べる。CI の `windows` ジョブが実機の側を確かめる。

pub mod exports;
pub mod linux;
pub mod mac;
pub mod synth;
mod fonts;

pub use self::fonts::{MACHINE_FONTS, machine_fonts};

/// 縦断シナリオのゲストが C:\data.txt として読む内容。
pub const HEADLESS_DATA: &[u8] = include_bytes!("../../../guest/data.txt");

/// 日本語版 Windows 実機 (既定の ANSI コードページ 932) で測ったゲストの標準出力 (guest/*.ja-golden)。CI の
/// Windows 実機は 1252 なので CI では出し直さず、sake も 932 で動かして比べる (型で 1252 の比べ方と分ける)。
#[derive(Clone, Copy, Debug)]
pub struct JapaneseGolden(pub &'static [u8]);

/// Shift_JIS の名前の縦断シナリオのゲストが日本語版 Windows 実機で書く標準出力。
pub const SJISPATH_GOLDEN: JapaneseGolden = JapaneseGolden(include_bytes!("../../../guest/sjispath.ja-golden"));

/// システムのメッセージの文を問うゲストが日本語版 Windows 実機 (808) で書く標準出力 (guest/formatmsg.c)。
pub const FORMATMSG_JA_GOLDEN: JapaneseGolden = JapaneseGolden(include_bytes!("../../../guest/formatmsg.ja-golden"));

/// 地域を列挙するゲストが日本語版 Windows 実機 (808) で書く標準出力 (guest/locales.c)。地域にコードページの無い名前
/// (Māori) だけが 1252 の出力と違う。
pub const LOCALES_JA_GOLDEN: JapaneseGolden = JapaneseGolden(include_bytes!("../../../guest/locales.ja-golden"));
/// 日本語版 Windows 実機で測った、golden のあるゲスト (guest/guests.toml の名前) の標準出力。CI の golden と同じ実行ファイルを
/// 932 で動かして比べる。
pub const JAPANESE_GOLDENS: &[(&str, JapaneseGolden)] = &[
    ("bigfont", JapaneseGolden(include_bytes!("../../../guest/bigfont.ja-golden"))),
    ("charlower", JapaneseGolden(include_bytes!("../../../guest/charlower.ja-golden"))),
    ("charprev", JapaneseGolden(include_bytes!("../../../guest/charprev.ja-golden"))),
    ("charupper", JapaneseGolden(include_bytes!("../../../guest/charupper.ja-golden"))),
    ("childnest", JapaneseGolden(include_bytes!("../../../guest/childnest.ja-golden"))),
    ("cursorinfo", JapaneseGolden(include_bytes!("../../../guest/cursorinfo.ja-golden"))),
    ("ddenuma", JapaneseGolden(include_bytes!("../../../guest/ddenuma.ja-golden"))),
    ("dlgfocus", JapaneseGolden(include_bytes!("../../../guest/dlgfocus.ja-golden"))),
    ("dlgheld", JapaneseGolden(include_bytes!("../../../guest/dlgheld.ja-golden"))),
    ("dlgpitch", JapaneseGolden(include_bytes!("../../../guest/dlgpitch.ja-golden"))),
    ("dxfont", JapaneseGolden(include_bytes!("../../../guest/dxfont.ja-golden"))),
    ("enumfonts", JapaneseGolden(include_bytes!("../../../guest/enumfonts.ja-golden"))),
    ("exename", JapaneseGolden(include_bytes!("../../../guest/exename.ja-golden"))),
    ("expandenv", JapaneseGolden(include_bytes!("../../../guest/expandenv.ja-golden"))),
    ("facefall", JapaneseGolden(include_bytes!("../../../guest/facefall.ja-golden"))),
    ("fontfam", JapaneseGolden(include_bytes!("../../../guest/fontfam.ja-golden"))),
    ("fontfilew", JapaneseGolden(include_bytes!("../../../guest/fontfilew.ja-golden"))),
    ("fontsa", JapaneseGolden(include_bytes!("../../../guest/fontsa.ja-golden"))),
    ("fontsubst", JapaneseGolden(include_bytes!("../../../guest/fontsubst.ja-golden"))),
    ("fontw", JapaneseGolden(include_bytes!("../../../guest/fontw.ja-golden"))),
    ("glyphbold", JapaneseGolden(include_bytes!("../../../guest/glyphbold.ja-golden"))),
    ("glyphchar", JapaneseGolden(include_bytes!("../../../guest/glyphchar.ja-golden"))),
    ("glyphdense", JapaneseGolden(include_bytes!("../../../guest/glyphdense.ja-golden"))),
    ("glyphsizes", JapaneseGolden(include_bytes!("../../../guest/glyphsizes.ja-golden"))),
    ("hidfocus", JapaneseGolden(include_bytes!("../../../guest/hidfocus.ja-golden"))),
    ("imestatus", JapaneseGolden(include_bytes!("../../../guest/imestatus.ja-golden"))),
    ("kanawidth", JapaneseGolden(include_bytes!("../../../guest/kanawidth.ja-golden"))),
    ("loadstr", JapaneseGolden(include_bytes!("../../../guest/loadstr.ja-golden"))),
    ("lonebyte", JapaneseGolden(include_bytes!("../../../guest/lonebyte.ja-golden"))),
    ("mbcs", JapaneseGolden(include_bytes!("../../../guest/mbcs.ja-golden"))),
    ("meiryow", JapaneseGolden(include_bytes!("../../../guest/meiryow.ja-golden"))),
    ("menu", JapaneseGolden(include_bytes!("../../../guest/menu.ja-golden"))),
    ("menuchars", JapaneseGolden(include_bytes!("../../../guest/menuchars.ja-golden"))),
    ("menupairs", JapaneseGolden(include_bytes!("../../../guest/menupairs.ja-golden"))),
    ("nls", JapaneseGolden(include_bytes!("../../../guest/nls.ja-golden"))),
    ("oemchar", JapaneseGolden(include_bytes!("../../../guest/oemchar.ja-golden"))),
    ("outlinetm", JapaneseGolden(include_bytes!("../../../guest/outlinetm.ja-golden"))),
    ("pathgrid", JapaneseGolden(include_bytes!("../../../guest/pathgrid.ja-golden"))),
    ("printfset", JapaneseGolden(include_bytes!("../../../guest/printfset.ja-golden"))),
    ("sfxrich", JapaneseGolden(include_bytes!("../../../guest/sfxrich.ja-golden"))),
    ("shlmisc", JapaneseGolden(include_bytes!("../../../guest/shlmisc.ja-golden"))),
    ("sortkeyja", JapaneseGolden(include_bytes!("../../../guest/sortkeyja.ja-golden"))),
    ("stringsort", JapaneseGolden(include_bytes!("../../../guest/stringsort.ja-golden"))),
    ("stringtail", JapaneseGolden(include_bytes!("../../../guest/stringtail.ja-golden"))),
    ("strfirsta", JapaneseGolden(include_bytes!("../../../guest/strfirsta.ja-golden"))),
    ("strfirste", JapaneseGolden(include_bytes!("../../../guest/strfirste.ja-golden"))),
    ("strfirsti", JapaneseGolden(include_bytes!("../../../guest/strfirsti.ja-golden"))),
    ("strfirstl", JapaneseGolden(include_bytes!("../../../guest/strfirstl.ja-golden"))),
    ("strfirstm", JapaneseGolden(include_bytes!("../../../guest/strfirstm.ja-golden"))),
    ("strfirstp", JapaneseGolden(include_bytes!("../../../guest/strfirstp.ja-golden"))),
    ("strfirstr", JapaneseGolden(include_bytes!("../../../guest/strfirstr.ja-golden"))),
    ("strfirsts", JapaneseGolden(include_bytes!("../../../guest/strfirsts.ja-golden"))),
    ("strfirstt", JapaneseGolden(include_bytes!("../../../guest/strfirstt.ja-golden"))),
    ("strfirstv", JapaneseGolden(include_bytes!("../../../guest/strfirstv.ja-golden"))),
    ("strfirstw", JapaneseGolden(include_bytes!("../../../guest/strfirstw.ja-golden"))),
    ("strfirstx", JapaneseGolden(include_bytes!("../../../guest/strfirstx.ja-golden"))),
    ("strgrid", JapaneseGolden(include_bytes!("../../../guest/strgrid.ja-golden"))),
    ("strgridw", JapaneseGolden(include_bytes!("../../../guest/strgridw.ja-golden"))),
    ("uilang", JapaneseGolden(include_bytes!("../../../guest/uilang.ja-golden"))),
    ("urlchars", JapaneseGolden(include_bytes!("../../../guest/urlchars.ja-golden"))),
    ("urlgrid", JapaneseGolden(include_bytes!("../../../guest/urlgrid.ja-golden"))),
    ("widefont", JapaneseGolden(include_bytes!("../../../guest/widefont.ja-golden"))),
    ("winnls", JapaneseGolden(include_bytes!("../../../guest/winnls.ja-golden"))),
];

/// DLL の縦断シナリオの下の DLL (`guest/dllbase.c`、dllbase.dll)。
pub const DLLBASE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dllbase.dll"));

/// DLL の縦断シナリオの上の DLL (`guest/dllmod.c`、dllmod.dll)。
pub const DLLMOD: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/dllmod.dll"));

/// モジュールのアドレスを調べるゲストが読む DLL。
pub const CAPTURE_OWNER_IMAGE: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/capture_owner_image.dll"));

/// ゲストの一覧 (guest/guests.toml) の一つ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Guest {
    /// guest/<name>.c の名前。
    pub name: &'static str,
    /// 実機と sake で動かすときの実行ファイルの名前。
    pub file: &'static str,
    /// 実行ファイル。
    pub exe: &'static [u8],
    /// Windows 実機の標準出力 (guest/<name>.golden)。CI の Windows 実機と比べるゲストだけが持つ。
    pub golden: Option<&'static [u8]>,
    /// Windows 実機の標準エラー (guest/<name>.stderr)。
    pub stderr: Option<&'static [u8]>,
    /// Windows 実機の終了コード。
    pub exit: u32,
    /// golden と比べるとき sake を動かす ANSI コードページ (guests.toml に無ければ、golden を出した CI の Windows の 1252)。
    pub codepage: u16,
    /// CI の Windows のジョブで sake (実ホスト) も動かして golden と比べるか (false は実機で測った表だけのゲスト)。
    pub sake: bool,
}

/// user32 の名前 (ゲストが link しても LoadLibrary で読んでも、実行ファイルにこの名前が入る)。
const USER32: &[u8] = b"user32";

impl Guest {
    /// 窓か入力を扱えるゲストか。前のゲストの窓と入力は、後のゲストが前面を取れるかを決める。
    fn uses_the_desktop(&self) -> bool {
        self.exe.windows(USER32.len()).any(|bytes| bytes.eq_ignore_ascii_case(USER32))
    }
}

/// 一覧で初めて入力を送るゲスト。Windows は、最後の入力を受けたプロセスでなければ前面を取らせない。
const FIRST_INPUT: &str = "input";

/// 選んだ窓か入力を扱うゲストの前に、何を動かすか。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Before {
    /// 初めて入力を送るゲスト ([`FIRST_INPUT`]) だけ。ほとんどのゲストはこれで記録と同じ状態になる。
    Input,
    /// 一覧で前にある窓か入力を扱うゲストの全て。記録を測ったときと同じ状態になる。
    All,
}

/// `chosen` を確かめるために Windows 実機で動かすゲスト (`guests` の golden のあるもの、一覧の順)。窓か入力を扱うゲストを選べば、
/// 一覧でその前にある窓か入力を扱うゲストのうち `before` のものも選ぶ。
#[must_use]
pub fn native_run<'a>(guests: &'a [Guest], chosen: &[&str], before: Before) -> Vec<&'a Guest> {
    let compared: Vec<(&Guest, bool, bool)> = guests
        .iter()
        .filter(|guest| guest.golden.is_some())
        .map(|guest| (guest, chosen.contains(&guest.name), guest.uses_the_desktop()))
        .collect();
    let last = compared.iter().rposition(|(_, chosen, desktop)| *chosen && *desktop).unwrap_or(0);
    let prepares = |guest: &Guest| match before {
        Before::Input => guest.name == FIRST_INPUT,
        Before::All => true,
    };
    let run = compared.iter().enumerate().filter(|(at, (guest, chosen, desktop))| *chosen || (*desktop && *at < last && prepares(guest)));
    run.map(|(_, (guest, ..))| *guest).collect()
}

include!(concat!(env!("OUT_DIR"), "/guests.rs"));

/// 一つの DLL の export の名前の golden (guest/exports.c の書き方) の、DLL の行と名前の数。
///
/// # Errors
/// UTF-8 でないか、DLL の行がちょうど一つでなければ、その理由。
pub fn listed_names(golden: &[u8]) -> Result<(&str, usize), String> {
    let text = std::str::from_utf8(golden).map_err(|error| format!("golden が UTF-8 でない: {error}"))?;
    let mut dlls = Vec::new();
    let mut names = 0usize;
    for line in text.split("\r\n") {
        if line.starts_with(' ') {
            names = names.saturating_add(1);
        } else if line.contains(".dll ") {
            dlls.push(line);
        }
    }
    match *dlls.as_slice() {
        [dll] => Ok((dll, names)),
        _ => Err(format!("DLL の行が一つでない: {dlls:?}")),
    }
}

#[cfg(test)]
mod tests {
    use super::{Before, FIRST_INPUT, GUESTS, Guest, native_run};

    const fn guest(name: &'static str, exe: &'static [u8], golden: Option<&'static [u8]>) -> Guest {
        Guest { name, file: name, exe, golden, stderr: None, exit: 42, codepage: 1252, sake: true }
    }

    const LIST: [Guest; 6] = [
        guest("input", b"..USER32.dll..", Some(b"")),
        guest("files", b"..KERNEL32.dll..", Some(b"")),
        guest("loaded", b"..user32.dll..", Some(b"")),
        guest("unmeasured", b"..USER32.dll..", None),
        guest("shown", b"..USER32.dll..", Some(b"")),
        guest("after", b"..USER32.dll..", Some(b"")),
    ];

    fn names(chosen: &[&str], before: Before) -> Vec<&'static str> {
        native_run(&LIST, chosen, before).iter().map(|guest| guest.name).collect()
    }

    #[test]
    fn a_window_guest_runs_after_every_earlier_window_guest() {
        assert_eq!(names(&["shown"], Before::All), ["input", "loaded", "shown"]);
        assert_eq!(names(&["shown", "files"], Before::All), ["input", "files", "loaded", "shown"]);
        assert_eq!(names(&["input"], Before::All), ["input"]);
    }

    #[test]
    fn a_window_guest_first_runs_after_the_first_input_alone() {
        assert_eq!(names(&["shown"], Before::Input), ["input", "shown"]);
        assert_eq!(names(&["loaded", "after"], Before::Input), ["input", "loaded", "after"]);
        assert_eq!(names(&["input"], Before::Input), ["input"]);
    }

    #[test]
    fn the_first_input_is_a_compared_window_guest() {
        assert_eq!(native_run(&GUESTS, &[FIRST_INPUT], Before::Input).len(), 1);
        assert!(GUESTS.iter().any(|guest| guest.name == FIRST_INPUT && guest.uses_the_desktop()));
    }

    #[test]
    fn a_guest_without_windows_runs_alone() {
        for before in [Before::Input, Before::All] {
            assert_eq!(names(&["files"], before), ["files"]);
            assert_eq!(names(&[], before), [""; 0]);
        }
    }
}
