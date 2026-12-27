//! MCI の文字列の命令 (mciSendStringA・mciSendStringW) の読み方。
//!
//! 命令は空白で区切った語の並びで、`"` で囲んだ名前は空白を含められる。動詞と旗の語は大文字と小文字を区別しない。
//! 調べる順は Windows 実機 (guest/mciwave.golden) と同じで、動詞、装置の名前、その装置があるか、旗の語の順。
//! だから旗の語の誤りは [`Line::parts`] の中の答えとして返し、装置を引いた後で使う。

mod options;
use self::options::{CAPABILITIES, status, reach, opening, number};
use sake_num::{Absent, OrAbsent};
use sake_save::Save;
use crate::code::Code;
use crate::unit::Unit;

/// 命令の動詞。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verb {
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
pub struct Reach {
    /// from の値。
    #[save(1)]
    pub from: Option<u32>,
    /// to の値。
    #[save(2)]
    pub to: Option<u32>,
}

/// seek の行き先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Goal {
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
pub struct Opening {
    /// type の後の装置の種類。
    #[save(1)]
    pub kind: Option<String>,
    /// alias の後の別名。
    #[save(2)]
    pub alias: Option<String>,
}

/// 動詞ごとの、旗の語を読んだもの。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Order {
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
pub enum Track {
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
pub enum Wrong {
    /// Windows が返す答え。
    Code(Code),
    /// 測っていない語。
    Unmeasured,
}

/// 命令の終わり方。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ending {
    /// wait: 終わるまで戻らない。
    pub wait: bool,
    /// notify: 終わったらウィンドウへ知らせる。
    pub notify: bool,
}

/// 読んだ命令。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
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
fn split(text: &str) -> Option<Vec<String>> {
    let mut words = Vec::new();
    let mut rest = text.trim_start_matches(' ');
    while !rest.is_empty() {
        let (word, after) = match rest.strip_prefix('"') {
            Some(quoted) => quoted.split_once('"')?,
            None => rest.split_once(' ').absent(Absent::NotFound, (rest, "")),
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
    pub fn read(text: &str) -> Result<Line, Wrong> {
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

#[cfg(test)]
mod tests;
