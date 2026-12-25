//! kikizake の Windows の記録のうち、sake と照らすケース。

/// 一つのスイート。
pub struct Suite {
    /// 名前 (`cases/<名前>.txt` と `golden/<名前>-32`)。
    pub name: &'static str,
    /// 動かす runner のモジュール。
    pub modules: &'static [&'static str],
    /// 照らすケースの名前か。
    named: fn(&str) -> bool,
    /// ケースの入力に、sake の答えない物があるか。
    beyond: fn(&str) -> bool,
    /// 照らすケースの数。
    pub count: usize,
}

/// 一つのケース。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Case<'a> {
    /// 名前。
    pub name: &'a str,
    /// 名前の行 (`case 名前`) からの全ての行。
    pub text: &'a str,
}

/// 一つの実行ファイルに入れるケースの数。ケースは互いに独立なので、分けて並べて動かす。
pub const TOGETHER: usize = 64;

const fn every(_: &str) -> bool {
    true
}

const fn none(_: &str) -> bool {
    false
}

fn starts(name: &str, starts: &[&str]) -> bool {
    starts.iter().any(|start| name.starts_with(start))
}

/// 世界の変換の下か、x を 3/2 倍以上に伸ばす写像の下で、ペンの線か枠を引くケース。sake が拒む描画 (Gdi32Case の MappedDrawing) は全てこの中にある。
fn pens_through_a_mapping(case: &str) -> bool {
    let has = |names: &[&str]| case.lines().any(|line| line.split(' ').next().is_some_and(|word| names.contains(&word)));
    let across = |name: &str| case.lines().rev().find_map(|line| line.strip_prefix(name)?.split_whitespace().nth(1)?.parse::<i64>().ok()).unwrap_or(1).saturating_abs();
    let stretched = across("vpext ").saturating_mul(2) >= across("winext ").saturating_mul(3);
    has(&["lineto", "rectangle"]) && (has(&["setxform"]) || stretched)
}

/// 16/24/32 ビットと 8 ビットの間の変換は、色表の環境差があるので除く。
fn pixel(name: &str) -> bool {
    let deep = |depth: &str| ["16", "16565", "24", "32"].contains(&depth);
    let through_palette = |(from, to): (&str, &str)| from == "8" && deep(to) || deep(from) && to == "8";
    name.starts_with("pixel-") || name.strip_prefix("dibits-").and_then(|depths| depths.split_once('-')).is_some_and(|depths| !through_palette(depths))
}

/// 破線の太いペンは sake が拒む (Gdi32Case の DashedWidePen)。
fn lines(name: &str) -> bool {
    !name.starts_with("geodash-")
}

/// 除くのは、テクスチャ・リスト・配列・評価器・選択・字形の API を使うものと、書いていない面の値や、決まりの無い `GL_NEVER` の画素が記録に出るもの
/// (accum-undefined・gap-copy-0・edge-blend-alpha-buffer・depth-0)。
fn opengl(name: &str) -> bool {
    let gaps = ["gap-select", "gap-list", "gap-array", "gap-wgl", "gap-eval", "gap-forms", "gap-copy"];
    let others = ["tex-", "array-more", "wgl-dib-font", "selection", "feedback", "list-more", "attrib-more-current", "attrib-more-list", "raster-more-offset-line-cut", "raster-more-offset-wide-cut", "accum-undefined", "edge-blend-alpha-buffer"];
    !(starts(name, &gaps) || starts(name, &others) || name == "depth-0")
}

/// wdecode はファイルを読む。
fn reads_a_file(case: &str) -> bool {
    case.split_whitespace().any(|word| word == "wdecode")
}

/// 16 ビットの成分の面積の平均は、sake が単精度の形式で答える。
fn averages_wide_channels(case: &str) -> bool {
    case.lines().zip(case.lines().skip(1)).any(|(bits, scale)| {
        starts(bits, &["wbits gray16 ", "wbits rgba64 "]) && scale.starts_with("wscale ") && scale.split(' ').nth(3).is_some_and(|kind| kind == "fant")
    })
}

/// Direct3D 7 のソフトウェアの装置 (RGB と MMX) のほかを作る。
fn beyond_software_7(case: &str) -> bool {
    let mut devices = case.lines().filter_map(|line| line.strip_prefix("d3ddev ")?.split_whitespace().next()).peekable();
    devices.peek().is_none() || !devices.all(|device| ["rgb", "mmx"].contains(&device)) || !case.lines().any(|line| line == "d3d 7")
}

const fn software_7(name: &'static str, count: usize) -> Suite {
    Suite { name, modules: &["d3d7"], named: every, beyond: beyond_software_7, count }
}

const fn suite(name: &'static str, modules: &'static [&'static str], named: fn(&str) -> bool, count: usize) -> Suite {
    Suite { name, modules, named, beyond: none, count }
}

/// wicdecode の場合のうち照らすもの。外すのは TIFF・ICO・DDS の絵 (sake は読まず、呼び出しを止める) と、長さの足りない小さい塊の
/// データが長い GIF (cuta-gif-1084〜1303)。後の記録の画素はファイルに無い値 (Windows の記憶に残っていた値) を含む。
fn decoded_pictures(name: &str) -> bool {
    let kinds = ["tiff", "ico", "dds", "cut-dds", "cut-ico", "cut-tiff", "cuta-tiff", "broken-short-tiff", "broken-tiff", "broken-big-tiff"];
    let remains = name.strip_prefix("cuta-gif-").and_then(|cut| cut.parse::<u32>().ok()).is_some_and(|cut| (1084..=1303).contains(&cut));
    !remains && !kinds.iter().any(|kind| name.starts_with(kind))
}

/// 照らすスイート。
pub const SUITES: [Suite; 30] = [
    suite("pixel", &["gdi"], pixel, 48),
    suite("lines", &["gdi", "gdiline"], lines, 689),
    Suite { name: "xform", modules: &["gdi", "gdiline", "gdixform"], named: every, beyond: pens_through_a_mapping, count: 611 },
    suite("path", &["gdi", "gdiline", "gdirgn", "gdixform", "gdipath"], every, 1035),
    suite("region", &["gdi", "gdirgn"], every, 658),
    suite("stretch", &["gdi"], |name| ["scale-x", "scale-y"].contains(&name), 2),
    suite("ddraw", &["ddraw"], every, 354),
    suite("ddclip", &["ddraw"], every, 251),
    suite("ddpal", &["ddraw"], every, 98),
    suite("dddc", &["ddraw"], every, 48),
    suite("ddlock", &["ddraw"], every, 101),
    suite("ddflip", &["ddraw"], every, 68),
    suite("dd8", &["ddraw"], every, 67),
    // Direct3D 7 の三角形・線・点・辺・陰影・深度・はみ出し。
    software_7("d3d7", 193),
    software_7("d3d7dev", 160),
    software_7("d3d7edge", 52),
    software_7("d3d7rast", 105),
    software_7("d3d7rowspill", 14),
    software_7("d3d7shade", 46),
    software_7("d3d7spill0", 1),
    software_7("d3d7spill1", 1),
    software_7("d3d7spill2", 1),
    software_7("d3d7wide", 257),
    suite("d3d8draw", &["gdi", "d3d9", "d3d9draw", "d3d8draw"], every, 2257),
    suite("opengl", &["gdi", "opengl"], opengl, 1146),
    suite("wic", &["gdi", "wic"], every, 864),
    Suite { name: "wictransform", modules: &["gdi", "wicimage"], named: every, beyond: reads_a_file, count: 411 },
    // 全ての画素を一度に書く bigread-whole は、書き出しだけで 180 億命令かかるので、crates/sake-image の large_pictures_match_the_records が同じ
    // 画素を確かめる。
    Suite { name: "wicscale", modules: &["gdi", "wicimage"], named: |name| !name.starts_with("bigread-whole-"), beyond: averages_wide_channels, count: 2833 },
    suite("wicpalette", &["gdi", "wicimage"], every, 38),
    suite("wicdecode", &["gdi", "wicimage"], decoded_pictures, 976),
];

/// `text` のケース。
fn cases(text: &str) -> Vec<Case<'_>> {
    let starts: Vec<usize> = text.match_indices("case ").map(|(at, _)| at).filter(|at| text.get(..*at).is_some_and(|before| before.is_empty() || before.ends_with('\n'))).collect();
    let ends = starts.iter().skip(1).copied().chain([text.len()]);
    let case = |(start, end)| {
        let text = text.get(start..end)?;
        Some(Case { name: text.lines().next()?.strip_prefix("case ")?, text })
    };
    starts.iter().copied().zip(ends).filter_map(case).collect()
}

impl Suite {
    /// 入力 `input` と記録 `answer` から、照らすケースの (入力, 記録)。どちらも改行は LF。
    ///
    /// # Errors
    ///
    /// ケースの数が決めた数でないか、入力と記録のケースが違う。
    pub fn chosen<'a>(&self, input: &'a str, answer: &'a str) -> Result<Vec<(Case<'a>, Case<'a>)>, String> {
        let answers = cases(answer);
        let mut left = answers.iter();
        let mut chosen: Vec<(Case<'a>, Case<'a>)> = Vec::new();
        for case in cases(input).into_iter().filter(|case| (self.named)(case.name) && !(self.beyond)(case.text)) {
            let answer = left.find(|answer| answer.name == case.name).ok_or_else(|| format!("{}: {} の記録が無い", self.name, case.name))?;
            chosen.push((case, *answer));
        }
        let mut names: Vec<&str> = chosen.iter().map(|(case, _)| case.name).collect();
        names.sort_unstable();
        names.dedup();
        if chosen.len() != self.count || names.len() != self.count {
            return Err(format!("{}: ケースの欠落または重複 ({} / {})", self.name, names.len(), self.count));
        }
        Ok(chosen)
    }
}

/// 16 進の `width` 桁の数。
fn hex(text: &str, width: usize) -> Option<u32> {
    if text.len() == width { u32::from_str_radix(text, 16).ok() } else { None }
}

/// ビデオメモリの面の記述の行 (`desc <旗> <幅> <高さ> <行の幅> <能力> ...`) の、行の幅だけを除いたもの。
fn video(line: &str) -> Option<String> {
    let mut fields: Vec<&str> = line.split(' ').collect();
    let caps = fields.get(5).and_then(|caps| hex(caps, 8))?;
    let shaped = fields.len() > 6 && fields.first() == Some(&"desc") && fields.get(1).is_some_and(|flags| hex(flags, 8).is_some());
    let pitch = fields.get_mut(4).filter(|pitch| pitch.parse::<u32>().is_ok())?;
    *pitch = "driver";
    // DDSCAPS_VIDEOMEMORY。
    (shaped && caps & 0x4000 != 0).then(|| fields.join(" "))
}

/// 表示のドライバーとケースの分け方で変わる欄を除いた出力。
///
/// 読めない行の `bad line <番号>` の番号は、一つの実行ファイルに入れた入力の中の行の番号なので比べない。
///
/// ビデオメモリの面の行の幅は表示のドライバーが決める (kikizake の DDRAW.VID: 計測機は 4 か 8 の倍数、RTX 2080 Ti の Windows は 128 の倍数)。sake は
/// 128 の倍数の方 (guest/ddver.golden) に合わせるので、記述とその直後の Lock のこの欄だけを比べない。
#[must_use]
pub fn comparable(output: &str) -> String {
    let mut kept = String::new();
    let mut described = false;
    for line in output.split_inclusive('\n') {
        let locked = line.strip_prefix("lock ").filter(|_| described).map(|rest| rest.trim_start_matches(|c: char| c.is_ascii_digit()));
        let free = video(line);
        described = free.is_some();
        let refused = line.starts_with("bad line ").then(|| "bad line\n".to_owned());
        kept.push_str(&free.or(refused).or_else(|| locked.map(|rest| format!("lock driver{rest}"))).unwrap_or_else(|| line.to_owned()));
    }
    kept
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_chosen_case_has_its_own_answer() {
        let suite = |count| Suite { name: "s", modules: &[], named: |name| name != "skip", beyond: reads_a_file, count };
        let input = "head\ncase b\n1\ncase skip\n0\ncase file\nwdecode a\ncase a\n2 case\n";
        let answer = "s\ncase b\nB\ncase skip\n0\ncase file\n9\ncase a\nA\n";
        let shown = |count| suite(count).chosen(input, answer).map(|chosen| chosen.iter().map(|(case, answer)| (case.text, answer.text)).collect::<Vec<_>>());
        assert_eq!(shown(2), Ok(vec![("case b\n1\n", "case b\nB\n"), ("case a\n2 case\n", "case a\nA\n")]));
        assert!(shown(3).is_err());
        assert!(suite(2).chosen(input, "s\ncase b\nB\n").is_err());
        assert!(suite(2).chosen("case a\ncase a\n", "case a\ncase a\n").is_err());
    }

    #[test]
    fn only_what_sake_answers_is_compared() {
        let named = |suite: &str, names: [&str; 3]| names.map(|name| SUITES.iter().find(|one| one.name == suite).is_some_and(|suite| (suite.named)(name)));
        assert_eq!(named("pixel", ["pixel-3", "dibits-8-24", "dibits-24-16"]), [true, false, true]);
        assert_eq!(named("pixel", ["dibits-8-8", "dibits-16565-8", "other"]), [true, false, false]);
        assert_eq!(named("lines", ["dash-rect-after-line", "dash-bezierto-cont", "dash-line"]), [true, true, true]);
        assert_eq!(named("lines", ["broad-7", "broad-70", "geodash-1"]), [true, true, false]);
        assert_eq!(named("opengl", ["depth-0", "depth-01", "gap-copy-0"]), [false, true, false]);
        assert_eq!(named("path", ["widen-0", "ellipsebig-3", "arcfix-7-1"]), [true, true, true]);
        assert!(averages_wide_channels("case a\nwbits gray16 1 2\nwscale 3 4 fant\n"));
        assert!(!averages_wide_channels("case a\nwbits gray16 1 2\nwscale 3 4 cubic\nwbits gray8 1\nwscale 3 4 fant\n"));
    }

    #[test]
    fn only_software_devices_of_version_7_are_compared() {
        let case = |version: u32, devices: &str| beyond_software_7(&format!("case a\nd3d {version}\n{devices}d3ddump\n"));
        assert!(!case(7, "d3ddev rgb 32 2 1\n") && !case(7, "d3ddev mmx 32 2 1\n"));
        assert!(case(7, "d3ddev hal 32 2 1\n") && case(3, "d3ddev rgb 32 2 1\n") && case(7, "d3ddev rgb 32 2 1\nd3ddev tnl\n") && case(7, ""));
    }

    #[test]
    fn only_the_driver_pitch_is_free() {
        const VIDEO: &str = "10004040";
        const SYSTEM: &str = "00000840";
        let row = |caps: &str, pitch: u32, first: u32, second: u32| comparable(&format!("desc 0000100f 17 3 {pitch} {caps} 00000040 16 0000f800\nlock {first} 0\nlock {second} 0\n"));
        assert_eq!(row(VIDEO, 36, 36, 1), row(VIDEO, 128, 128, 1));
        assert_ne!(row(VIDEO, 36, 36, 1), row(VIDEO, 36, 36, 2));
        assert_ne!(row(SYSTEM, 36, 36, 1), row(SYSTEM, 128, 36, 1));
        assert_ne!(row(SYSTEM, 36, 36, 1), row(SYSTEM, 36, 128, 1));
        assert_ne!(row(VIDEO, 36, 36, 1), row(VIDEO, 36, 36, 1).replace("17 3", "17 4"));
        assert_eq!(comparable("bad line 7780\nret 1\n"), comparable("bad line 768\nret 1\n"));
        assert_ne!(comparable("bad line 7780\nret 1\n"), comparable("ret 1\n"));
    }
}
