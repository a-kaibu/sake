//! MCI の状態の表と、装置の番号と名前の判断。
//!
//! 装置は WAVE と動画。番号は両方で分け合い、最も小さい空いている数を使う。

use kome::{IoId, ObjectId, ThreadId};
use sake_host::FoldedPath;
use sake_ordered::BTreeMap;
use sake_save::Save;
use sake_winapi::guest::Va;
use sake_winapi::step::Halt;

use crate::code::Code;
use crate::effect::Effects;
use crate::mci::{DeviceNames, MciCase, WAVEAUDIO, is_wave_name, known_type};
use crate::movie::device::Device;

#[cfg(test)]
mod tests;

/// プロセスの MCI の状態。
#[derive(Debug, Default, Save)]
pub struct Mci {
    /// 動画の装置を一度でも開こうとした (初めて開けたときだけ最後のエラーが違う)。
    pub used: bool,
    /// 開いていない別名への文字列の命令があった (初めてのものだけが最後のエラーを 0 にする)。
    pub missed: bool,
}

/// 読み込み中の動画のファイル。
#[derive(Clone, Debug, Save)]
pub struct MovieRead {
    /// 開けたときの装置の番号。
    pub id: u32,
    /// ファイルの道筋。
    pub path: FoldedPath,
    /// 装置の番号を書く所。
    pub answer: Va,
}

/// 動画の装置の状態。
#[derive(Debug, Default, Save)]
pub struct Movies {
    /// 開いている装置。
    pub player: Option<Device>,
    /// 最後に閉じた装置の番号。
    pub closed: Option<u32>,
    /// 映像のスレッドと、それを起こす資源。
    pub service: Option<(ThreadId, ObjectId)>,
    /// 読み込み中のファイル (要求の番号ごと)。
    pub reads: BTreeMap<IoId, MovieRead>,
}

impl Movies {
    /// 番号 `id` の動画の装置を開いているか、開くために読んでいるか。
    ///
    /// # 契約
    /// - 後: 番号を使っていれば真 @test(prop_numbers_in_use_are_not_given_again) @test(sake::guests mcistop::the_default_host_matches_windows)
    #[must_use]
    pub fn open(&self, id: u32) -> bool {
        self.player.as_ref().is_some_and(|player| player.id == id) || self.reads.values().any(|read| read.id == id)
    }

    /// 動画の装置を開いているか、開くために読んでいるか。
    ///
    /// # 契約
    /// - 後: 一つでもあれば真 @test(prop_numbers_in_use_are_not_given_again) @test(sake::guests mcistop::the_default_host_matches_windows)
    #[must_use]
    pub const fn any_open(&self) -> bool {
        self.player.is_some() || !self.reads.is_empty()
    }

    /// 番号 `id` が、開いているか最後に閉じた動画の装置の番号か。
    ///
    /// # 契約
    /// - 後: そうなら真 @test(prop_numbers_in_use_are_not_given_again) @test(sake::guests mcistop::the_default_host_matches_windows)
    #[must_use]
    pub fn knows(&self, id: u32) -> bool {
        self.closed == Some(id) || self.player.as_ref().is_some_and(|player| player.id == id)
    }

    /// `thread` が映像のスレッドか。
    ///
    /// # 契約
    /// - 後: 映像のスレッドなら真 @test(sake::guests mcistop::the_default_host_matches_windows)
    #[must_use]
    pub fn serves(&self, thread: ThreadId) -> bool {
        self.service.is_some_and(|(service, _)| service == thread)
    }

    /// プロセスの終わりに、覚えている読み込みを捨てて、開いている音の流れを閉じる。
    ///
    /// # 契約
    /// - 後: 読み込みの覚えが無く、音の流れを開いていれば `effects` に閉じる知らせを一度だけ足す @test(sake::guests mcistop::the_default_host_matches_windows)
    pub fn release(&mut self, effects: &mut Effects) {
        self.reads.clear();
        if let Some(player) = &mut self.player {
            player.silence(effects);
        }
    }
}

/// 新しい装置の番号。`wave_open` は WAVE の装置が番号を使っているか。
///
/// # 契約
/// - 後: WAVE の装置にも動画の装置にも使っていない、1 から数えて最も小さい数 @test(prop_numbers_in_use_are_not_given_again) @test(sake::guests mciwave::the_default_host_matches_windows)
#[must_use]
pub fn lowest_free(wave_open: impl Fn(u32) -> bool, movies: &Movies) -> Option<u32> {
    (1..u32::MAX).find(|id| !wave_open(*id) && !movies.open(*id))
}

/// 名前 `name` を今使えない訳。`alias` は別名として使う。
///
/// # 契約
/// - 後: 使っていない名前なら `None`、使っている名前なら、別名は MCIERR_DUPLICATE_ALIAS、ファイルの名前は MCIERR_DEVICE_OPEN @test(prop_a_used_name_is_taken) @test(sake::guests mciwave::the_default_host_matches_windows)
#[must_use]
pub fn taken(waves: &dyn DeviceNames, name: &str, alias: bool) -> Option<Code> {
    waves.device_named(name).map(|_| if alias { Code::DuplicateAlias } else { Code::DeviceOpen })
}

/// 種類の名前 `kind` (無ければファイル `file` の拡張子) が WAVE の装置か。
///
/// # 契約
/// - 拒む: 他の装置の種類か、種類の無い他の拡張子 (測っていない)
/// - 後: WAVE なら成功、知らない種類なら MCIERR_INVALID_DEVICE_NAME @test(prop_the_kind_decides_the_device) @test(sake::guests mciwave::the_default_host_matches_windows)
///
/// # Errors
///
/// 扱わない種類。
pub fn wave_kind(kind: Option<&str>, file: &str) -> Result<Result<(), Code>, Halt> {
    match kind {
        Some(kind) if kind.eq_ignore_ascii_case(WAVEAUDIO) => Ok(Ok(())),
        Some(kind) if !known_type(kind) => Ok(Err(Code::InvalidDeviceName)),
        None if is_wave_name(file) => Ok(Ok(())),
        Some(_) | None => Err(Halt::Refused(MciCase::DeviceTypeOrEmptyName.into())),
    }
}
