//! MCI の文字列の命令 (mciSendStringA・mciSendStringW) の読み方。
//!
//! 命令は空白で区切った語の並びで、`"` で囲んだ名前は空白を含められる。動詞と旗の語は大文字と小文字を区別しない。
//! 調べる順は Windows 実機 (guest/mciwave.golden) と同じで、動詞、装置の名前、その装置があるか、旗の語の順。
//! だから旗の語の誤りは [`Line::parts`] の中の答えとして返し、装置を引いた後で使う。

use sake_save::Save;
use super::mcicode::Code;
use super::mciwave::clip::Unit;

/// 命令の動詞。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Verb {
    /// open。
    Open,
    /// close。
    Close,
    /// play。
    Play,
    /// stop。
    Stop,
    /// pause。
    Pause,
    /// resume。
    Resume,
    /// seek。
    Seek,
    /// set。
    Set,
    /// status。
    Status,
    /// capability。
    Capability,
    /// info。
    Info,
}

/// 動詞の表。
const VERBS: [(&str, Verb); 11] = [
    ("open", Verb::Open),
    ("close", Verb::Close),
    ("play", Verb::Play),
    ("stop", Verb::Stop),
    ("pause", Verb::Pause),
    ("resume", Verb::Resume),
    ("seek", Verb::Seek),
    ("set", Verb::Set),
    ("status", Verb::Status),
    ("capability", Verb::Capability),
    ("info", Verb::Info),
];

/// 再生の範囲と待ち方の旗。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Reach {
    /// from の値。
    #[save(1)]
    pub from: Option<u32>,
    /// to の値。
    #[save(2)]
    pub to: Option<u32>,
}

/// seek の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Goal {
    /// 始まり。
    #[save(1)]
    Start,
    /// 終わり。
    #[save(2)]
    End,
    /// 今の単位の位置。
    #[save(3)]
    At(#[save(1)] u32),
}

/// open の旗。
#[derive(Clone, Debug, Default, PartialEq, Eq, Save)]
pub(super) struct Opening {
    /// type の後の装置の種類。
    #[save(1)]
    pub kind: Option<String>,
    /// alias の後の別名。
    #[save(2)]
    pub alias: Option<String>,
}

/// 動詞ごとの、旗の語を読んだもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub(super) enum Order {
    /// open。
    #[save(1)]
    Open(#[save(1)] Opening),
    /// close。
    #[save(2)]
    Close,
    /// play。
    #[save(3)]
    Play(#[save(1)] Reach),
    /// stop。
    #[save(4)]
    Stop,
    /// pause。
    #[save(5)]
    Pause,
    /// resume。
    #[save(6)]
    Resume,
    /// seek。
    #[save(7)]
    Seek(#[save(1)] Goal),
    /// set time format。
    #[save(8)]
    SetUnit(#[save(1)] Unit),
    /// status の項目の番号と、トラック。
    #[save(9)]
    Status(#[save(1)] u32, #[save(2)] Track),
    /// capability の項目の番号。
    #[save(10)]
    Capability(#[save(1)] u32),
    /// info product。
    #[save(11)]
    Product,
    /// info file。
    #[save(12)]
    File,
}

/// status の対象。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub(super) enum Track {
    /// 装置の全体。
    #[save(1)]
    Whole,
    /// 番号のトラック (track)。
    #[save(2)]
    Number(#[save(1)] u32),
    /// 始まり (start)。
    #[save(3)]
    Start,
}

/// 旗の語を読めなかった理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Wrong {
    /// Windows が返す答え。
    Code(Code),
    /// 測っていない語。
    Unmeasured,
}

/// 命令の終わり方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Ending {
    /// wait: 終わるまで戻らない。
    pub wait: bool,
    /// notify: 終わったらウィンドウへ知らせる。
    pub notify: bool,
}

/// 読んだ命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Line {
    /// 装置の名前。
    pub name: String,
    /// 旗の語を読んだもの。
    pub order: Result<Order, Wrong>,
    /// 終わり方。
    pub ending: Ending,
}

/// 命令 `text` を語に分ける。
///
/// # 契約
/// - 拒む: 閉じていない `"` (測っていない) なら `None`
/// - 後: 空白で区切った空でない語と、`"` で囲んだ中身を順に並べたもの @test(quoted_names_keep_their_spaces)
///
/// 篩型で絞らない: 文字列はどの長さでも (順に読むだけ)
fn split(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut rest = text.trim_start_matches(' ');
    while !rest.is_empty() {
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => rest.split_once(' ').unwrap_or((rest, "")),
        };
        words.push(word.to_owned());
        rest = after.trim_start_matches(' ');
    }
    Some(words)
}

impl Line {
    /// 命令 `text` を読む。
    ///
    /// # 契約
    /// - 拒む: 空の命令は MCIERR_MISSING_COMMAND_STRING、知らない動詞は MCIERR_UNRECOGNIZED_COMMAND、装置の名前の無い命令は MCIERR_MISSING_DEVICE_NAME。閉じていない `"` は測っていない
    /// - 後: 装置の名前と、旗の語を読んだもの (誤りもその中) と、終わり方 @test(the_words_of_a_command_are_read) @test(sake::guests mciwave::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 文字列はどの長さでも (順に読むだけ)
    pub(super) fn read(text: &str) -> Result<Line, Wrong> {
        let words = split(text).ok_or(Wrong::Unmeasured)?;
        let (verb, rest) = words.split_first().ok_or(Wrong::Code(Code::MissingCommand))?;
        let (_, verb) = VERBS.iter().find(|(known, _)| verb.eq_ignore_ascii_case(known)).ok_or(Wrong::Code(Code::UnrecognizedCommand))?;
        let (name, rest) = rest.split_first().ok_or(Wrong::Code(Code::MissingDeviceName))?;
        let lower: Vec<String> = rest.iter().map(|word| word.to_ascii_lowercase()).collect();
        let mut flags: Vec<&str> = lower.iter().map(String::as_str).collect();
        let mut ending = Ending::default();
        // 名前の値になる語 (open の type と alias の後) は旗ではないので、終わり方の旗は並びの終わりからだけ取る。
        while let Some((&last, before)) = flags.split_last() {
            match last {
                "wait" => ending.wait = true,
                "notify" => ending.notify = true,
                _ => break,
            }
            flags = before.to_vec();
        }
        Ok(Line { name: name.clone(), order: order(*verb, &flags, rest), ending })
    }
}

/// 動詞 `verb` の旗の語 `flags` (小文字) を読む。`words` は元の大文字と小文字のままの同じ並び。
///
/// # 契約
/// - 拒む: 知らない旗は MCIERR_BAD_CONSTANT か MCIERR_UNRECOGNIZED_KEYWORD、測っていない語は `Unmeasured`
/// - 後: 読んだ命令 @test(the_words_of_a_command_are_read) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの並びでも (比べるだけ)
fn order(verb: Verb, flags: &[&str], words: &[String]) -> Result<Order, Wrong> {
    let plain = |order: Order| if flags.is_empty() { Ok(order) } else { Err(Wrong::Code(Code::UnrecognizedKeyword)) };
    match verb {
        Verb::Open => opening(flags, words).map(Order::Open),
        Verb::Close => plain(Order::Close),
        Verb::Stop => plain(Order::Stop),
        Verb::Pause => plain(Order::Pause),
        Verb::Resume => plain(Order::Resume),
        Verb::Play => reach(flags).map(Order::Play),
        Verb::Seek => match flags {
            ["to", "start"] => Ok(Order::Seek(Goal::Start)),
            ["to", "end"] => Ok(Order::Seek(Goal::End)),
            ["to", at] => number(at).map(|at| Order::Seek(Goal::At(at))),
            _ => Err(Wrong::Unmeasured),
        },
        Verb::Set => match flags {
            ["time", "format", "ms" | "milliseconds"] => Ok(Order::SetUnit(Unit::Millis)),
            ["time", "format", "bytes"] => Ok(Order::SetUnit(Unit::Bytes)),
            ["time", "format", "samples"] => Ok(Order::SetUnit(Unit::Samples)),
            ["time", "format", "frames" | "tmsf"] => Err(Wrong::Code(Code::BadConstant)),
            _ => Err(Wrong::Unmeasured),
        },
        Verb::Status => status(flags),
        Verb::Capability => {
            let text = flags.join(" ");
            CAPABILITIES.iter().find(|(known, _)| *known == text).map(|(_, item)| Order::Capability(*item)).ok_or(Wrong::Unmeasured)
        }
        Verb::Info => match flags {
            ["product"] => Ok(Order::Product),
            ["file"] => Ok(Order::File),
            _ => Err(Wrong::Unmeasured),
        },
    }
}

/// 測った capability の項目。
const CAPABILITIES: [(&str, u32); 7] = [
    ("can record", 1),
    ("has audio", 2),
    ("has video", 3),
    ("device type", 4),
    ("uses files", 5),
    ("compound device", 6),
    ("can play", 8),
];

/// 測った status の項目。
const STATUSES: [(&str, u32); 11] = [
    ("length", 1),
    ("position", 2),
    ("number of tracks", 3),
    ("mode", 4),
    ("media present", 5),
    ("time format", 6),
    ("ready", 7),
    ("current track", 8),
    ("channels", 0x4002),
    ("samplespersec", 0x4003),
    ("bitspersample", 0x4006),
];

/// Windows が知らない語として答えた status の項目 (測ったもの)。
const NOT_STATUSES: [&str; 2] = ["volume", "bogus"];

/// status の旗の語を読む。
///
/// # 契約
/// - 拒む: Windows が知らない項目は MCIERR_BAD_CONSTANT、測っていない語は `Unmeasured`
/// - 後: 項目の番号と対象 @test(the_words_of_a_command_are_read) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// 篩型で絞らない: 語はどの並びでも (比べるだけ)
fn status(flags: &[&str]) -> Result<Order, Wrong> {
    let before = flags.len().saturating_sub(2);
    let mut item = flags;
    let mut track = Track::Whole;
    if flags.first() == Some(&"start") {
        item = flags.get(1..).unwrap_or_default();
        track = Track::Start;
    } else if before > 0 && flags.get(before) == Some(&"track") {
        let at = number(flags.last().copied().unwrap_or_default())?;
        item = flags.get(..before).unwrap_or_default();
        track = Track::Number(at);
    }
    let text = item.join(" ");
    if let Some((_, item)) = STATUSES.iter().find(|(known, _)| *known == text) {
        return Ok(Order::Status(*item, track));
    }
    Err(if NOT_STATUSES.contains(&text.as_str()) { Wrong::Code(Code::BadConstant) } else { Wrong::Unmeasured })
}

/// play の旗の語を読む。
///
/// # 契約
/// - 拒む: 知らない旗は MCIERR_UNRECOGNIZED_KEYWORD、数でない値は `Unmeasured`
/// - 後: from と to の値 @test(the_words_of_a_command_are_read)
///
/// 篩型で絞らない: 語はどの並びでも (比べるだけ)
fn reach(flags: &[&str]) -> Result<Reach, Wrong> {
    let mut reach = Reach::default();
    for pair in flags.chunks(2) {
        match pair {
            ["from", at] => reach.from = Some(number(at)?),
            ["to", at] => reach.to = Some(number(at)?),
            _ => return Err(Wrong::Code(Code::UnrecognizedKeyword)),
        }
    }
    Ok(reach)
}

/// open の旗の語を読む。
///
/// # 契約
/// - 拒む: type と alias の他の語は `Unmeasured`
/// - 後: 装置の種類と別名 (元の大文字と小文字のまま) @test(the_words_of_a_command_are_read)
///
/// 篩型で絞らない: 語はどの並びでも (比べるだけ)
fn opening(flags: &[&str], words: &[String]) -> Result<Opening, Wrong> {
    let mut opening = Opening::default();
    for (pair, value) in flags.chunks(2).zip(words.chunks(2)) {
        match (pair, value) {
            (["type", _], [_, kind]) => opening.kind = Some(kind.clone()),
            (["alias", _], [_, alias]) => opening.alias = Some(alias.clone()),
            _ => return Err(Wrong::Unmeasured),
        }
    }
    Ok(opening)
}

/// 十進の数の語を読む。
///
/// # 契約
/// - 拒む: 32 ビットの符号無しの十進の数でなければ `Unmeasured`
/// - 後: 数 @test(the_words_of_a_command_are_read)
///
/// 篩型で絞らない: 語はどの長さでも (数として読むだけ)
fn number(word: &str) -> Result<u32, Wrong> {
    word.parse().map_err(|_| Wrong::Unmeasured)
}

#[cfg(test)]
mod tests {
    use super::{Code, Ending, Goal, Line, Opening, Order, Reach, Track, Unit, Wrong, split};

    fn read(text: &str) -> (String, Result<Order, Wrong>, Ending) {
        let line = Line::read(text).unwrap();
        (line.name, line.order, line.ending)
    }

    const NOW: Ending = Ending { wait: false, notify: false };

    /// 引用符の中の空白は名前の一部で、続く空白は一つの区切り。
    #[test]
    fn quoted_names_keep_their_spaces() {
        assert_eq!(split("  open  \"a b.wav\" alias \"x y\" "), Some(["open", "a b.wav", "alias", "x y"].map(str::to_owned).to_vec()));
        assert_eq!(split("open \"a b"), None);
        assert_eq!(split(""), Some(Vec::new()));
    }

    /// 動詞・名前・旗・終わり方を読む。
    #[test]
    fn the_words_of_a_command_are_read() {
        let opening = Opening { kind: Some("WaveAudio".to_owned()), alias: Some("Se".to_owned()) };
        assert_eq!(read("OPEN A.wav TYPE WaveAudio Alias Se Wait"), ("A.wav".to_owned(), Ok(Order::Open(opening)), Ending { wait: true, notify: false }));
        assert_eq!(read("play se from 50 to 100 notify"), ("se".to_owned(), Ok(Order::Play(Reach { from: Some(50), to: Some(100) })), Ending { wait: false, notify: true }));
        assert_eq!(read("play se repeat").1, Err(Wrong::Code(Code::UnrecognizedKeyword)));
        assert_eq!(read("seek se to end"), ("se".to_owned(), Ok(Order::Seek(Goal::End)), NOW));
        assert_eq!(read("set se time format ms").1, Ok(Order::SetUnit(Unit::Millis)));
        assert_eq!(read("set se time format tmsf").1, Err(Wrong::Code(Code::BadConstant)));
        assert_eq!(read("status se length track 1").1, Ok(Order::Status(1, Track::Number(1))));
        assert_eq!(read("status se start position").1, Ok(Order::Status(2, Track::Start)));
        assert_eq!(read("status se bogus").1, Err(Wrong::Code(Code::BadConstant)));
        assert_eq!(Line::read(""), Err(Wrong::Code(Code::MissingCommand)));
        assert_eq!(Line::read("bogus se"), Err(Wrong::Code(Code::UnrecognizedCommand)));
        assert_eq!(Line::read("play"), Err(Wrong::Code(Code::MissingDeviceName)));
    }
}
