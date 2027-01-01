//! 写像を作る処理。ページファイルの写像はここで作り終え、ファイルを裏にする写像は中身の読み込みを呼んだ側に頼む。

use kome::Resource;
use sake_num::Clamped as _;
use sake_core::end::Broken;
use sake_winapi::args::{Handle, Number, Protection};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::SecurityIn;
use sake_winapi::step::{Answer, Halt};

use super::calls::existing_name;
use super::rules::{SectionSpec, section_spec};
use super::span::{Backing, Extent, extent};
use super::{FileFacts, New, Sections, real, refused};
use crate::cases::Kernel32Case;
use crate::counts::Halves32;
use crate::handles::{Object, SectionRights};
use crate::memory::pages::PAGE;
use crate::memory::spot::Spot;
use crate::sync::named::Name;
use crate::sync::{ObjectName, SectionKey, SectionProtect, Shared};

/// INVALID_HANDLE_VALUE (ページファイルの写像)。
const INVALID_HANDLE_VALUE: u32 = u32::MAX;

/// PAGE_READONLY | SEC_IMAGE。
const IMAGE_READONLY: u32 = 0x100_0002;

/// `CreateFileMapping` の引数。
#[derive(Clone, Copy, Debug)]
pub struct Asked {
    /// ファイルのハンドル (INVALID_HANDLE_VALUE か 0 はページファイル)。
    pub file: Handle,
    /// セキュリティ属性の番地。
    pub security: u32,
    /// 保護の指定。
    pub protect: u32,
    /// 大きさの上位。
    pub high: u32,
    /// 大きさの下位。
    pub low: u32,
}

/// ファイルを裏にする写像を作るために読む中身。
#[derive(Debug)]
pub struct Load {
    /// 写像の大きさ。
    pub len: u32,
    /// ファイルの先頭から読むバイト数 (最後のページの写像の後ろも見せるため、ページへ切り上げる)。
    pub asked: u32,
    /// 写像の権限。
    pub protect: SectionProtect,
    /// 写像の名前。
    pub name: Option<ObjectName>,
    /// 中身を像 (SEC_IMAGE) として置くか。
    pub image: bool,
}

/// 作る関数の結果。
#[derive(Debug)]
pub enum Made {
    /// 作り終えた (か断った)。
    Done(Answer),
    /// 中身を読み終えてから [`backed`] で作る。
    Load(Load),
}

/// `CreateFileMappingA` の引数の組。
pub type Args = (Handle, SecurityIn, Protection, Number, Number, Va);

/// 新しい写像を表と名前空間に入れ、全ての権利のハンドルを返す。`name` の名前のオブジェクトは無い。
///
/// # Errors
/// 鍵かハンドルが尽きた。
pub fn publish(space: &mut dyn Sections, new: New, name: Option<ObjectName>) -> Result<(Handle, SectionKey), Halt> {
    let key = space.record(new)?;
    let handle = space.handles().insert(Object::Section(key, SectionRights::All)).ok_or(Halt::Exhausted(Resource::HostMemory))?;
    space.objects().insert(Shared::Section(key), name).map_err(|what| Halt::Broken(Broken::State(what)))?;
    Ok((handle, key))
}

/// 写像を作る。`name` は読んだ名前の引数。
///
/// 拒む保護の指定は最後のエラーを付けて NULL。ページファイルの大きさ 0 は ERROR_INVALID_PARAMETER、同じ名前の写像があれば
/// (大きさと保護は見ずに) その新しいハンドルと ERROR_ALREADY_EXISTS、同じ名前の写像でないオブジェクトは ERROR_INVALID_HANDLE。
/// 無ければ 0 で埋めた写像を作る (guest/filemap.golden の create.*・named.*)。資源が尽きれば ERROR_NOT_ENOUGH_MEMORY。
///
/// # Errors
/// セキュリティ属性の指定、4 GiB 以上の大きさ、測っていない指定。
pub fn create_mapping(space: &mut dyn Sections, asked: Asked, name: Name) -> Result<Made, Halt> {
    if asked.security != 0 {
        return Err(refused(Kernel32Case::SecurityAttributesGiven));
    }
    let name = match name.into_creation() {
        Ok(name) => name,
        Err(error) => return Ok(Made::Done(Answer::fail(error, 0))),
    };
    if asked.protect == IMAGE_READONLY && asked.file.0 != INVALID_HANDLE_VALUE && asked.file.0 != 0 {
        return image_file(space, asked, name.as_ref());
    }
    let existing = name.as_ref().and_then(|name| space.objects().find(name));
    let (protect, reserve) = match section_spec(asked.protect) {
        SectionSpec::Unsupported(case) => return Err(refused(case)),
        SectionSpec::Refused(_) if existing.is_some() => return Err(refused(Kernel32Case::RefusedSpecForExistingName)),
        SectionSpec::Refused(error) => return Ok(Made::Done(Answer::fail(error, 0))),
        SectionSpec::Valid(page, reserve) => (page, reserve),
    };
    if asked.file.0 != INVALID_HANDLE_VALUE && asked.file.0 != 0 {
        // ファイルを裏にする写像では SEC_RESERVE は効かない (guest/filemapro.golden の reserve)。
        return backing_file(space, asked, protect, name);
    }
    if asked.high != 0 {
        return Err(refused(Kernel32Case::MappingOver4GiB));
    }
    if asked.low == 0 {
        if existing.is_some() {
            return Err(refused(Kernel32Case::RefusedSpecForExistingName));
        }
        return Ok(Made::Done(Answer::fail(WinError::INVALID_PARAMETER, 0)));
    }
    if let Some(shared) = existing {
        return Ok(Made::Done(existing_name(space, shared)?));
    }
    let Some(whole) = sake_mem::guest::align_up(asked.low, sake_mem::guest::To(PAGE)) else { return Err(refused(Kernel32Case::MappingOver4GiB)) };
    let Some(backing) = space.allot(whole)? else { return Ok(Made::Done(Answer::fail(WinError::NOT_ENOUGH_MEMORY, 0))) };
    let (handle, _) = publish(space, New { backing, len: asked.low, protect, reserve }, name)?;
    Ok(Made::Done(Answer::fail(WinError::SUCCESS, handle.0)))
}

/// 写像の裏にするファイルのハンドルの事実。閉じたハンドルとファイルでないオブジェクトは断る答え。
fn opened(space: &mut dyn Sections, file: Handle) -> Result<Result<FileFacts, Answer>, Halt> {
    real(file)?;
    let open = match space.handles().get(file) {
        Some(Object::File(_)) => space.file(file).ok_or(Halt::Broken(Broken::State("ハンドルの指すファイルが無い")))?,
        None | Some(Object::Event(_)) => return Ok(Err(Answer::fail(WinError::INVALID_HANDLE, 0))),
        Some(Object::Null | Object::ConsoleOutput(_) | Object::Pipe(_) | Object::Change(_) | Object::Port(_) | Object::ChildProcess(_) | Object::ChildThread(_) | Object::Token(..) | Object::Thread(_) | Object::Mutex(_) | Object::Semaphore(_) | Object::Key(..) | Object::Desktop | Object::Station | Object::Socket(_) | Object::Process(_) | Object::Timer(_) | Object::Section(..) | Object::Snapshot(_) | Object::Directory(_) | Object::Shared(_)) => {
            return Err(refused(Kernel32Case::MappingOfOtherHandle));
        }
    };
    Ok(Ok(open))
}

/// ファイルを像 (SEC_IMAGE) として写像する。読めるハンドルのファイル全体を読んでから像にする。名前と大きさを指定した像は測っていない。
fn image_file(space: &mut dyn Sections, asked: Asked, name: Option<&ObjectName>) -> Result<Made, Halt> {
    let FileFacts { readable, busy, length, writable: _ } = match opened(space, asked.file)? {
        Ok(open) => open,
        Err(answer) => return Ok(Made::Done(answer)),
    };
    if name.is_some() || asked.high != 0 || asked.low != 0 {
        return Err(refused(Kernel32Case::UnmeasuredSectionProtect));
    }
    if !readable {
        return Ok(Made::Done(Answer::fail(WinError::ACCESS_DENIED, 0)));
    }
    if busy {
        return Err(refused(Kernel32Case::ConcurrentSyncReadWrite));
    }
    let len = u32::try_from(length).map_err(|_| refused(Kernel32Case::MappingOver4GiB))?;
    Ok(Made::Load(Load { len, asked: len, protect: SectionProtect::ReadOnly, name: None, image: true }))
}

/// ファイルのハンドルを裏にする写像。書ける写像と実行する写像は作れないか扱わない。
fn backing_file(space: &mut dyn Sections, asked: Asked, protect: SectionProtect, name: Option<ObjectName>) -> Result<Made, Halt> {
    let open = match opened(space, asked.file)? {
        Ok(open) => open,
        Err(answer) => return Ok(Made::Done(answer)),
    };
    let FileFacts { readable, writable, busy, length } = open;
    // 開いたハンドルは実行の権利 (GENERIC_EXECUTE) を持たないので、実行する写像は作れない (whole の後の execute_read・reader.execute)。
    let granted = match protect {
        SectionProtect::ReadOnly | SectionProtect::WriteCopy => readable,
        SectionProtect::ReadWrite => readable && writable,
        SectionProtect::ExecuteRead => false,
        SectionProtect::ExecuteReadWrite => return Err(refused(Kernel32Case::UnmeasuredSectionProtect)),
    };
    if !granted {
        return Ok(Made::Done(Answer::fail(WinError::ACCESS_DENIED, 0)));
    }
    if matches!(protect, SectionProtect::ReadWrite) {
        return Err(refused(Kernel32Case::FileBackedMapping));
    }
    if busy {
        return Err(refused(Kernel32Case::ConcurrentSyncReadWrite));
    }
    let len = match extent(Backing { file: length, asked: Halves32 { low: asked.low, high: asked.high }.quad() }) {
        Extent::Valid(len) => len,
        Extent::Refused(error) => return Ok(Made::Done(Answer::fail(error, 0))),
        Extent::Unsupported(case) => return Err(refused(case)),
    };
    if let Some(shared) = name.as_ref().and_then(|name| space.objects().find(name)) {
        return Ok(Made::Done(existing_name(space, shared)?));
    }
    // 最後のページの、写像の大きさの後ろもファイルの中身を見せる。
    let whole = sake_mem::guest::align_up(len, sake_mem::guest::To(PAGE)).ok_or(refused(Kernel32Case::MappingOver4GiB))?;
    let asked = u32::clamped(length).min(whole);
    Ok(Made::Load(Load { len, asked, protect, name, image: false }))
}

/// 読み終えた中身 `chunks` (位置と中身) を持つ、ファイルを裏にする写像を作る。読む間に同じ名前のオブジェクトができていればその答え。
/// 作った写像の鍵は呼んだ側が裏のファイルを付けるためのもの。
///
/// # Errors
/// 実体を作れない、書けない、鍵かハンドルが尽きた。
pub fn backed<'a>(space: &mut dyn Sections, load: Load, chunks: impl Iterator<Item = (u64, &'a [u8])>) -> Result<(Answer, Option<SectionKey>), Halt> {
    if let Some(shared) = load.name.as_ref().and_then(|name| space.objects().find(name)) {
        return Ok((existing_name(space, shared)?, None));
    }
    let whole = sake_mem::guest::align_up(load.len, sake_mem::guest::To(PAGE)).ok_or(Halt::Broken(Broken::State("写像の大きさ")))?;
    let Some(backing) = space.allot(whole)? else { return Err(refused(Kernel32Case::FileMappingOutOfResources)) };
    for (offset, bytes) in chunks {
        if let Some(bytes) = (Spot { whole: u64::from(whole), offset }).inside(bytes)
            && !space.fill(backing, offset, bytes)
        {
            return Err(Halt::Broken(Broken::State("写像の実体へ書けない")));
        }
    }
    let new = New { backing, len: load.len, protect: load.protect, reserve: false };
    let (handle, key) = publish(space, new, load.name)?;
    Ok((Answer::fail(WinError::SUCCESS, handle.0), Some(key)))
}
