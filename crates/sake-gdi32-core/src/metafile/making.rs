//! メタファイルの DC を作って閉じ、できたメタファイルを消す (guest/gdimeta.golden)。
//!
//! 名前を渡すと、作る時にファイルを作り直して共有なしで開き、閉じる時に中身を書いて、メタファイルを消すまで読むだけで開いたまま持つ
//! (guest/gdimetafile.golden)。ファイルを開く・書く・閉じるのは、頼み ([`Wanted`]) を運ぶ側。

#[cfg(test)]
mod tests;
mod creating;
mod rows;

use sake_winapi::encoding::Encoding;
use sake_geom::Size;
use sake_kernel32_core::codepage::CodePage;
use sake_kernel32_core::handles::FileKey;
use sake_ordered::BTreeSet;
use sake_save::Save;
use sake_winapi::error::WinError;
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Ask, Halt, Step};

pub use self::rows::{Close, CreateEnhMetaFile, CreateMetaFile, Delete, Enhanced, Windows};
use super::{Format, Metafile, Recording};
use crate::cases::Gdi32Case;
use crate::dc::Hgdi;
use crate::state::Surface;

/// TRUE。
const TRUE: u32 = 1;

/// ファイルを扱う頼み。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// 番地 `name` の名前のファイルを作り直して共有なしで開く。最後のエラーは CreateFile の CREATE_ALWAYS と同じに書く。
    Open {
        /// 名前の番地。
        name: Va,
        /// 名前の文字種。
        encoding: Encoding,
        /// 作るメタファイルの形。
        format: Format,
    },
    /// ファイル `file` に `bytes` を書いて、読むだけで開き直す。
    Write {
        /// ファイル。
        file: FileKey,
        /// 中身。
        bytes: Vec<u8>,
    },
    /// メタファイルが持っていたファイルを閉じる。
    Release(FileKey),
}

/// [`Wanted`] の済み方。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Got {
    /// 開いた。
    Opened(FileKey),
    /// 作れなかった。最後のエラーは書いてある。
    Failed,
    /// 書き終えて、読むだけで開き直した。
    Written(FileKey),
    /// 閉じた。
    Released,
}

impl Ask for Wanted {
    type Reply = Got;
}

/// 頼みが済んだ後の続き。
#[derive(Clone, Debug, PartialEq, Eq, Save)]
pub enum Next {
    /// ファイルを開いたので、この中身の DC を作る。
    Record(Recording),
    /// 書き終えたファイルをメタファイル `0` が持つ。
    Keep(Hgdi),
    /// ファイルを閉じたので TRUE を返す。
    Deleted,
}

/// メタファイルの関数の読み書きする表。
pub trait Files {
    /// `handle` が表のオブジェクトか。
    fn is_object(&self, handle: Hgdi) -> bool;

    /// DC の描く先。DC でなければ `None`。
    fn surface(&self, handle: Hgdi) -> Option<Surface>;

    /// メタファイルの DC を足す。ハンドルが尽きれば `None`。
    fn add_dc(&mut self, recording: Recording) -> Option<Hgdi>;

    /// 形 `format` のメタファイルの DC `dc` の中身を取って DC を消す。そういう DC でなければ `None`。
    fn take_dc(&mut self, dc: Hgdi, format: Format) -> Option<Vec<u8>>;

    /// メタファイルを足す。ハンドルが尽きれば `None`。
    fn add_metafile(&mut self, metafile: Metafile) -> Option<Hgdi>;

    /// 形 `format` のメタファイル `handle` を消す。そういうメタファイルでなければ偽。
    fn remove_metafile(&mut self, handle: Hgdi, format: Format) -> bool;

    /// `owner` (メタファイルかその DC) の持つファイルを覚える。
    fn hold(&mut self, owner: Hgdi, file: FileKey);

    /// `owner` の持つファイルを渡す。
    fn release(&mut self, owner: Hgdi) -> Option<FileKey>;
}

/// 借りるもの。
pub struct Making<'a> {
    /// 表。
    pub files: &'a mut dyn Files,
    /// 描く関数が断るメタファイルの DC。
    pub recording: &'a mut BTreeSet<u32>,
    /// 画面の画素の数。
    pub screen: Size<i32>,
    /// 既定の ANSI コードページ。
    pub code_page: CodePage,
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

/// 扱わない理由で止まる。
fn refused(case: Gdi32Case) -> Halt {
    Halt::Refused(case.into())
}

/// ハンドルが尽きた。
const fn exhausted() -> Halt {
    Halt::Exhausted(kome::Resource::Objects)
}

/// `recording` を DC にして、ファイルへ書くなら `file` を覚える。
fn open_dc(state: &mut Making<'_>, recording: Recording, file: Option<FileKey>) -> Result<Step<Wanted, Next>, Halt> {
    let handle = state.files.add_dc(recording).ok_or(exhausted())?;
    state.recording.insert(handle.0);
    if let Some(file) = file {
        state.files.hold(handle, file);
    }
    Ok(Step::Done(Answer::new(handle.0)))
}

/// 形 `format` のメタファイルの DC `dc` を閉じて、メタファイルにする。
fn close(state: &mut Making<'_>, dc: Hgdi, format: Format) -> Result<Step<Wanted, Next>, Halt> {
    let Some(bytes) = state.files.take_dc(dc, format) else {
        return Ok(Step::Done(Answer::fail(WinError::INVALID_HANDLE, 0)));
    };
    let file = state.files.release(dc);
    state.recording.remove(&dc.0);
    let written = file.map(|file| (file, bytes.clone()));
    let handle = state.files.add_metafile(Metafile { format, bytes }).ok_or(exhausted())?;
    Ok(match written {
        None => Step::Done(Answer::new(handle.0)),
        Some((file, bytes)) => Step::Ask(Wanted::Write { file, bytes }, Next::Keep(handle)),
    })
}

/// 形 `format` のメタファイル `handle` を消す。持つファイルがあれば閉じる。
fn delete(state: &mut Making<'_>, handle: Hgdi, format: Format) -> Step<Wanted, Next> {
    let file = state.files.release(handle);
    if !state.files.remove_metafile(handle, format) {
        if let Some(file) = file {
            state.files.hold(handle, file);
        }
        return Step::Done(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    match file {
        Some(file) => Step::Ask(Wanted::Release(file), Next::Deleted),
        None => Step::Done(Answer::new(TRUE)),
    }
}

/// 頼みが済んだ後の一手。
fn settled(mut state: Making<'_>, next: Next, got: Got) -> Result<Step<Wanted, Next>, Halt> {
    Ok(match (next, got) {
        (Next::Record(recording), Got::Opened(file)) => return open_dc(&mut state, recording, Some(file)),
        (Next::Record(_), Got::Failed) => Step::Done(Answer::new(0)),
        (Next::Keep(handle), Got::Written(file)) => {
            state.files.hold(handle, file);
            Step::Done(Answer::fail(WinError::SUCCESS, handle.0))
        }
        (Next::Deleted, Got::Released) => Step::Done(Answer::new(TRUE)),
        (Next::Record(_) | Next::Keep(_) | Next::Deleted, _) => return Err(Halt::Broken(sake_core::end::Broken::State("メタファイルの続きに、違う済み方が届いた"))),
    })
}
