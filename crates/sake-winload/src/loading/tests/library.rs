//! 読み込む DLL と、そのファイル。

use sake_host::HostPath;
use sake_winfiles::whole::Unread;

use super::name;
use crate::spelling::shown;

/// DLL のファイルの置き場。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Home {
    /// 実行ファイルのディレクトリ。
    Root,
    /// 現在のディレクトリ。
    Current,
    /// `PATH` のディレクトリ。
    Path,
    /// 起動のときに読んだ、実行ファイルと同じ所の DLL。
    Beside,
}

/// 置き場のディレクトリ。
pub(super) const fn home_dir(home: Home) -> &'static str {
    match home {
        Home::Root | Home::Beside => "C:\\",
        Home::Current => "C:\\here\\",
        Home::Path => "C:\\path\\",
    }
}

/// ファイルの中身。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Content {
    Image,
    Absent,
    Damaged,
    Empty,
}

/// DLL 一つ。
#[derive(Clone, Debug)]
pub(super) struct Library {
    pub(super) home: Home,
    pub(super) content: Content,
    pub(super) needs: Vec<usize>,
    /// 初期化の関数がある。
    pub(super) entry: bool,
    /// 初めの知らせに TRUE を返す。
    pub(super) agrees: bool,
}

/// 番号 `index` の DLL の、ゲストから見えるパス。
pub(super) fn file(libraries: &[Library], index: usize) -> String {
    format!("{}{}", home_dir(libraries[index].home), name(index))
}

/// 番号 `needs` の DLL を import する PE32 の DLL。
pub(super) fn image(needs: &[usize]) -> Vec<u8> {
    // COFF: i386、節 1 つ、オプションのヘッダ 0xE0 バイト、実行できる 32 ビットの DLL。
    let mut words = vec![(0x44, 0x14C), (0x46, 1), (0x54, 0xE0), (0x56, 0x2102), (0x58, 0x10B), (0x80, 5), (0x88, 5), (0x9C, 2)];
    // オプションのヘッダ: 基底、揃え、像とヘッダの大きさ、ディレクトリの数。
    words.extend([(0x76, 0x1000), (0x79, 0x10), (0x7D, 2), (0x91, 0x20), (0x95, 2), (0xB4, 16)]);
    // 節: 仮の大きさ、番地、ファイルの大きさ、ファイルの位置、読み書きできる。
    words.extend([(0x140, 0x400), (0x144, 0x1000), (0x148, 0x400), (0x14C, 0x200), (0x15E, 0xC000)]);
    if !needs.is_empty() {
        words.extend([(0xC0, 0x1000), (0xC4, 0x100)]);
    }
    // import: 記述子 (名前の表・名前・番地の表) と、序数 1 だけの表。節の先頭は 0x1000 番地で、ファイルの 0x200。
    let mut texts = vec![(0, "MZ".to_owned()), (0x3C, "@".to_owned()), (0x40, "PE".to_owned())];
    for ((row, thunks), need) in (0x200u16..).step_by(20).zip((0x300u16..).step_by(16)).zip(needs) {
        let (slots, text) = (thunks.saturating_add(8), thunks.saturating_add(0x80));
        for (at, to) in [(row, thunks), (row.saturating_add(12), text), (row.saturating_add(16), slots)] {
            words.push((at, to.saturating_add(0xE00)));
        }
        for thunk in [thunks, slots] {
            words.extend([(thunk, 1), (thunk.saturating_add(2), 0x8000)]);
        }
        texts.push((text, name(*need)));
    }
    let mut bytes = vec![0; 0x600];
    for (at, value) in words.into_iter().map(|(at, word)| (at, word.to_le_bytes().to_vec())).chain(texts.into_iter().map(|(at, text)| (at, text.into_bytes()))) {
        for (to, byte) in bytes[usize::from(at)..].iter_mut().zip(value) {
            *to = byte;
        }
    }
    bytes
}

/// 記憶域の道筋 `path` のファイルを読む。
pub(super) fn read_file(libraries: &[Library], path: &HostPath) -> Result<Vec<u8>, Unread> {
    let shown = shown(path).unwrap();
    if shown.starts_with("C:\\nowhere") {
        return Err(Unread::NoDirectory);
    }
    let Some(library) = (0..libraries.len()).find(|index| file(libraries, *index) == shown).map(|index| &libraries[index]) else { return Err(Unread::Missing) };
    match library.content {
        Content::Image => Ok(image(&library.needs)),
        Content::Absent => Err(Unread::Missing),
        Content::Damaged => Ok(b"MZ".to_vec()),
        Content::Empty => Err(Unread::Empty),
    }
}
