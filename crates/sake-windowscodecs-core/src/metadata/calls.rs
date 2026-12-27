//! 読み手の居場所と種類を答える方法と、名前の列挙を先頭に戻す方法。

use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use crate::answering::{Stop, foreign, given, settled, told_guid};
use crate::cases::WindowscodecsCase;
use crate::refusal::Refusal;
use crate::seek::skipped;

#[cfg(test)]
mod tests;

/// 読み手の、方法が答えるもの。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Located {
    /// 全体なら入れ物の、塊なら塊の種類の GUID。
    pub format: [u8; 16],
    /// 居場所の UTF-16 の単位 (終わりの 0 を含まない)。全体なら空。
    pub path: Vec<u16>,
}

/// 列挙の Skip が見るもの。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Position {
    /// 次に返す名前の番目。
    pub at: usize,
    /// 名前の並びの長さ。
    pub len: usize,
    /// 並びが読んだところ。
    pub read: Read,
}

/// 名前の並びの、これまでに読んだところ。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Read {
    /// 全体の並びで、初めから読んだ数。
    Reached(usize),
    /// 塊の中の並びで、塊を開いたか。
    Opened(bool),
}

/// 読み手と列挙の物を番地で引く。
pub trait Listings {
    /// 番地 `at` の読み手。読み手でなければ `None`。
    fn located(&self, at: u32) -> Option<Located>;
    /// 番地 `at` の列挙を先頭に戻す。列挙でなければ偽。
    fn rewind(&mut self, at: u32) -> bool;
    /// 番地 `at` の列挙の位置。列挙でなければ `None`。
    fn position(&self, at: u32) -> Option<Position>;
    /// 番地 `at` の列挙を `to` 番目に進める。
    fn advance(&mut self, at: u32, to: usize);
}

/// 読み手と列挙の方法の借りる状態。
pub struct State<'a> {
    /// 読み手と列挙の物。
    pub listings: &'a mut dyn Listings,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// `this` の読み手。
    fn at(&self, this: ComObject) -> Result<Located, Halt> {
        self.listings.located(this.0).ok_or_else(foreign)
    }

    /// 居場所と、終わりの 0 を含む単位の数を書く。
    fn told(&mut self, mut path: Vec<u16>, room: u32, text: Va, count: Va) -> Result<(), Stop> {
        given(count.get())?;
        if path.is_empty() {
            path.push(u16::from(b'/'));
        }
        path.push(0);
        let len = u32::try_from(path.len()).map_err(|_| Refusal::ValueOverflow)?;
        if text.get() != 0 {
            if room < len {
                return Err(Stop::Refused(Refusal::InsufficientBuffer));
            }
            let bytes: Vec<u8> = path.iter().flat_map(|unit| unit.to_le_bytes()).collect();
            self.guest.write(text, &bytes)?;
        }
        Ok(self.guest.write(count, &len.to_le_bytes())?)
    }
}

/// IWICMetadataQueryReader::GetContainerFormat。
///
/// # 契約
/// - 拒む: 読み手でなければ `NotWicObject` で止まる。書けなければ access violation
/// - 後: 出力先の NULL は E_INVALIDARG。他は読み手の種類の GUID を書いて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::calls::tests::the_reader_tells_its_place)
pub fn get_container_format(state: State<'_>, (this, out): (ComObject, Va)) -> Result<Answer, Halt> {
    told_guid(state.at(this).map(|located| located.format), state.guest, out)
}

/// IWICMetadataQueryReader::GetLocation。
///
/// # 契約
/// - 拒む: 読み手でなければ `NotWicObject` で止まる。書けなければ access violation
/// - 後: 数の出力先の NULL は E_INVALIDARG。書く所の NULL は、終わりの 0 を含む数だけを書いて S_OK。足りない所は何も書かずに INSUFFICIENTBUFFER。足りれば居場所と数を書いて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::calls::tests::the_reader_tells_its_place)
pub fn get_location(mut state: State<'_>, (this, room, text, count): (ComObject, DataLength, Va, Va)) -> Result<Answer, Halt> {
    let located = state.at(this)?;
    settled(state.told(located.path, room.0, text, count))
}

/// IEnumString::Reset。
///
/// # 契約
/// - 拒む: 列挙でなければ `NotWicObject` で止まる
/// - 後: 列挙は先頭に戻り S_OK @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::calls::tests::reset_rewinds_only_a_listing)
pub fn reset(state: State<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    if state.listings.rewind(this.0) { settled(Ok(())) } else { Err(foreign()) }
}

/// IEnumString::Skip。
///
/// # 契約
/// - 拒む: 列挙でなければ `NotWicObject`、並びの終わりを越えれば `SkippedPast`、まだ読んでいない所へ進めば `Metadata` で止まる
/// - 後: `count` 個進めて S_OK @test(sake::guests wicmeta::the_default_host_matches_windows) @test(sake_windowscodecs_core::metadata::calls::tests::skip_moves_only_over_what_was_read)
pub fn skip(state: State<'_>, (this, count): (ComObject, DataLength)) -> Result<Answer, Halt> {
    let position = state.listings.position(this.0).ok_or_else(foreign)?;
    let past = || Halt::Refused(WindowscodecsCase::SkippedPast.into());
    let to = skipped(position.at, count.0).ok_or_else(past)?;
    if to > position.len {
        return Err(past());
    }
    let read = match position.read {
        Read::Reached(reached) => reached >= to,
        Read::Opened(opened) => opened,
    };
    if count.0 != 0 && !read {
        return Err(Halt::Refused(WindowscodecsCase::Metadata.into()));
    }
    state.listings.advance(this.0, to);
    settled(Ok(()))
}
