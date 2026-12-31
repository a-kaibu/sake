//! IGraphBuilder の RenderFile: ファイルを開いて読む頼みと、読み終えた中身から音楽にする計算。規則は Windows 実機
//! (guest/graphmidi.golden)。

use kome::Duration;
use sake_save::Save;
use sake_winapi::args::ComObject;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use crate::cases::QuartzCase;
use crate::controls::{S_OK, View, graph};
use crate::playback::Playback;
use crate::score::{self, Gap, Unread};

#[cfg(test)]
mod tests;

/// E_POINTER。
const E_POINTER: u32 = 0x8000_4003;
/// VFW_E_NOT_FOUND。
pub const VFW_E_NOT_FOUND: u32 = 0x8004_0216;
/// 空のファイルの答え (実機で測った値)。
const UNKNOWN_FILE: u32 = 0x8004_0265;
/// MIDI の見出しで始まる壊れたファイルの答え (Windows 11 で測った値)。
const BROKEN_FILE: u32 = 0x8004_0266;

/// ゲストの名前 `name` のファイルを開いて、全体の読み込みを出す頼み。読み込みを出せれば呼んだスレッドは止まり、続きは
/// [`loaded`]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Open {
    /// フィルタグラフのポインタ。
    pub graph: ComObject,
    /// 名前 (ワイド文字)。
    pub name: Va,
}

/// 読み込みを出さずに済んだ理由。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opened {
    /// 名前から道筋が作れない。
    Unnamed(WinError),
    /// ファイルが無い。
    Missing,
    /// 途中のディレクトリが無い。
    NoDirectory,
    /// 空のファイル。
    Empty,
    /// 他の理由で開けない。
    Unopenable,
}

impl Ask for Open {
    type Reply = Opened;
}

/// 開く頼みの後に覚えておくもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Loading;

/// IGraphBuilder::RenderFile。
///
/// # 契約
/// - 拒む: フィルタグラフでないポインタ、NULL でない再生の並び、音楽を読み込んだ後の二度目、無いの他の理由で開けないファイルは `Halt` @test(a_file_is_opened_or_refused)
/// - 後: 名前が NULL なら E_POINTER (最後のエラーは変えない)、無いファイルは ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND で VFW_E_NOT_FOUND、空のファイルは 0x80040265。他はファイルの読み込みを出してスレッドを止める @test(a_file_is_opened_or_refused) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub struct RenderFile;

impl Operation for RenderFile {
    type Args = (ComObject, Va, Va);
    type State<'a> = View<'a>;
    type Ask = Open;
    type Next = Loading;

    fn start(view: View<'_>, (this, name, list): Self::Args) -> Result<Step<Open, Loading>, Halt> {
        let rendered = graph(view.graphs, this)?.song.is_some();
        if list.get() != 0 {
            return Err(Halt::Refused(QuartzCase::PlayList.into()));
        }
        if name.get() == 0 {
            return Ok(Step::Done(Answer::new(E_POINTER)));
        }
        if rendered {
            return Err(Halt::Refused(QuartzCase::SecondRender.into()));
        }
        Ok(Step::Ask(Open { graph: this, name }, Loading))
    }

    fn resume(_: View<'_>, _: Loading, opened: Opened) -> Result<Step<Open, Loading>, Halt> {
        Ok(Step::Done(match opened {
            Opened::Unnamed(error) => Answer::fail(error, VFW_E_NOT_FOUND),
            Opened::Missing => Answer::fail(WinError::FILE_NOT_FOUND, VFW_E_NOT_FOUND),
            Opened::NoDirectory => Answer::fail(WinError::PATH_NOT_FOUND, VFW_E_NOT_FOUND),
            Opened::Empty => Answer::fail(WinError::SUCCESS, UNKNOWN_FILE),
            Opened::Unopenable => return Err(Halt::Refused(QuartzCase::UnopenableFile.into())),
        }))
    }
}

/// 読み終えた中身 `bytes` をフィルタグラフ `this` の音楽にして、RenderFile の答えを返す。
///
/// # Errors
///
/// 解放したフィルタグラフ、MIDI でない中身と測っていない形は拒む。流れの番号を使い切れば `Exhausted`。
///
/// # 契約
/// - 後: 読める MIDI ならフィルタグラフの頭で止まった音楽にして S_OK、壊れた MIDI なら何も読み込まずに 0x80040266 @test(contents_become_a_song_or_an_answer) @test(sake::guests graphmidi::the_default_host_matches_windows)
pub fn loaded(view: View<'_>, this: ComObject, bytes: &[u8]) -> Result<u32, Halt> {
    match score::length(bytes) {
        Ok(length) => {
            let stream = view.songs.insert(bytes).ok_or(Halt::Exhausted(kome::Resource::Objects))?;
            graph(view.graphs, this)?.song = Some((stream, Playback::new(Duration::from_nanos(length))));
            Ok(S_OK)
        }
        Err(Unread::Empty) => Ok(UNKNOWN_FILE),
        Err(Unread::Broken) => Ok(BROKEN_FILE),
        Err(Unread::Unmeasured(gap)) => {
            let case = match gap {
                Gap::Division => QuartzCase::MidiDivision,
                Gap::TooLong => QuartzCase::MidiTooLong,
                Gap::NotMidi => QuartzCase::NotMidi,
            };
            Err(Halt::Refused(case.into()))
        }
    }
}
