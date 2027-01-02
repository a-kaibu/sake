//! 写像を開く・見え方を置く・外す・書き出す・閉じる処理。
//!
//! 写像の実体と見え方の置き方は呼んだ側 ([`Sections`]) が持つ。名前とハンドルの表は [`Namespace`] のもの。

#[cfg(test)]
pub(crate) mod tests;

use crate::memory::regions::Region;
use kome::Resource;
use sake_core::end::Broken;
use sake_geom::Span as Range;
use sake_winapi::args::{AccessMask, Bool32, DataLength, Handle, Number};
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::portable::ByteSize;
use sake_winapi::step::{Answer, Halt};

use super::rules::{Allowed, MAPPED_ALIGNMENT, VIEW_ALIGN, allowed, open_rights, view_kind};
use super::span::{Span, Window, span};
use super::{FALSE, Sections, TRUE, real, refused};
use crate::cases::Kernel32Case;
use crate::handles::{Object, SectionRights};
use crate::memory::space::View;
use crate::sync::named::{NameAt, read_name};
use crate::sync::{Closed, SectionKey, Shared, ViewKind};

/// 見え方を置く引数。
#[derive(Clone, Copy, Debug)]
pub struct Mapped {
    /// 写像のハンドル。
    pub mapping: Handle,
    /// FILE_MAP_* のアクセス。
    pub access: u32,
    /// 位置の上位。
    pub high: u32,
    /// 位置の下位。
    pub low: u32,
    /// 長さ (0 は終わりまで)。
    pub size: u32,
    /// 置きたい先頭 (0 は空きを探す)。
    pub base: u32,
}

/// 写像 `key` の新しいハンドルを権利 `rights` で作り、名前空間のハンドルの数を一つ増やす。呼んだプロセスは実体の参照を持つ。
///
/// # Errors
/// 写像が登録されていない、参照かハンドルが取れない。
pub fn section_handle(space: &mut dyn Sections, key: SectionKey, rights: SectionRights) -> Result<Handle, Halt> {
    space.hold(key)?;
    let handle = space.handles().insert(Object::Section(key, rights)).ok_or(Halt::Exhausted(Resource::HostMemory))?;
    space.objects().opened(Shared::Section(key)).map_err(broken)?;
    Ok(handle)
}

/// 名前の表の不整合。
const fn broken(what: &'static str) -> Halt {
    Halt::Broken(Broken::State(what))
}

/// 同じ名前のオブジェクト `shared` がもうあるときの写像の作成の答え: 写像なら新しいハンドルと ERROR_ALREADY_EXISTS、他は 0 と
/// ERROR_INVALID_HANDLE。
///
/// # Errors
/// ハンドルが取れない。
pub fn existing_name(space: &mut dyn Sections, shared: Shared) -> Result<Answer, Halt> {
    match shared {
        Shared::Section(key) => Ok(Answer::fail(WinError::ALREADY_EXISTS, section_handle(space, key, SectionRights::All)?.0)),
        Shared::Event(_) | Shared::Mutex(_) | Shared::Semaphore(_) | Shared::Timer(_) | Shared::Resource(_) => Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
    }
}

fn open(space: &mut dyn Sections, (access, inherit): (AccessMask, Bool32), name: NameAt) -> Result<Answer, Halt> {
    let code_page = space.code_page();
    let name = read_name(space.guest(), name, code_page)?;
    let Some(rights) = open_rights(access.0) else { return Err(refused(Kernel32Case::UnmeasuredRights)) };
    if inherit.0 != 0 {
        return Err(refused(Kernel32Case::InheritedMapping));
    }
    let name = match name.into_opening() {
        Ok(name) => name,
        Err(error) => return Ok(Answer::fail(error, 0)),
    };
    match space.objects().find(&name) {
        None => Ok(Answer::fail(WinError::FILE_NOT_FOUND, 0)),
        Some(Shared::Event(_) | Shared::Mutex(_) | Shared::Semaphore(_) | Shared::Timer(_) | Shared::Resource(_)) => Ok(Answer::fail(WinError::INVALID_HANDLE, 0)),
        Some(Shared::Section(key)) => Ok(Answer::new(section_handle(space, key, rights)?.0)),
    }
}

/// `OpenFileMappingA`。名前が NULL なら ERROR_INVALID_PARAMETER、無ければ ERROR_FILE_NOT_FOUND、空の名前と写像でない名前は
/// ERROR_INVALID_HANDLE で NULL。写像なら権利の新しいハンドルを返し、最後のエラーは変えない。
///
/// # Errors
/// 読めない名前、測っていない権利と継承の印。
pub fn open_file_mapping_a(space: &mut dyn Sections, (access, inherit, name): (AccessMask, Bool32, Va)) -> Result<Answer, Halt> {
    open(space, (access, inherit), NameAt::Ansi(name))
}

/// `OpenFileMappingW` ([`open_file_mapping_a`] の UTF-16 版)。
///
/// # Errors
/// 読めない名前、測っていない権利と継承の印。
pub fn open_file_mapping_w(space: &mut dyn Sections, (access, inherit, name): (AccessMask, Bool32, Va)) -> Result<Answer, Halt> {
    open(space, (access, inherit), NameAt::Wide(name))
}

/// 写像 `key` の、`low` から `size` バイト (0 は終わりまで) の見え方を置く (`base` が 0 なら空きを探す)。
///
/// 見え方の先頭か、[`allowed`]・[`span`]・先頭の揃い・空きで断る Windows のエラー。最後のエラーは変えない。
///
/// # Errors
/// 測っていない組と範囲、見え方の置き方の失敗。
pub fn viewed(space: &mut dyn Sections, (key, rights, kind): (SectionKey, SectionRights, ViewKind), range: Range<u32>, base: Va) -> Result<Result<u32, WinError>, Halt> {
    let facts = space.facts(key).ok_or(broken("ハンドルの写像が無い"))?;
    match allowed(facts.protect, rights, kind) {
        Allowed::Yes => {}
        Allowed::Denied => return Ok(Err(WinError::ACCESS_DENIED)),
        Allowed::Unmeasured => return Err(refused(Kernel32Case::UnmeasuredViewAccess)),
    }
    let (offset, len) = match span(Window { len: facts.len, range, exact: facts.backed }) {
        Span::Valid(offset, len) => (offset, len),
        Span::Refused(error) => return Ok(Err(error)),
        Span::Unmeasured => return Err(refused(Kernel32Case::UnmeasuredViewSpan)),
    };
    if !base.get().is_multiple_of(VIEW_ALIGN) {
        return Ok(Err(MAPPED_ALIGNMENT));
    }
    space.place(View { section: key, offset, kind }, Region { base: base.get(), len })
}

fn map(space: &mut dyn Sections, asked: Mapped) -> Result<Answer, Halt> {
    real(asked.mapping)?;
    if asked.mapping.0 == 0 {
        return Ok(Answer::fail(WinError::INVALID_HANDLE, 0));
    }
    let Some(Object::Section(key, rights)) = space.handles().get(asked.mapping) else { return Err(refused(Kernel32Case::MapViewOfOtherHandle)) };
    let Some(kind) = view_kind(asked.access) else { return Err(refused(Kernel32Case::UnmeasuredViewAccess)) };
    if asked.high != 0 {
        let facts = space.facts(key).ok_or(broken("ハンドルの写像が無い"))?;
        if allowed(facts.protect, rights, kind) == Allowed::Yes {
            return Err(refused(Kernel32Case::MappingOver4GiB));
        }
    }
    match viewed(space, (key, rights, kind), Range { start: asked.low, len: asked.size }, Va::new(asked.base))? {
        Ok(at) => Ok(Answer::new(at)),
        Err(error) => Ok(Answer::fail(error, 0)),
    }
}

/// `MapViewOfFile`。
///
/// # Errors
/// 疑似ハンドル、写像でないハンドル、測っていないアクセスと範囲、見え方の置き方の失敗。
pub fn map_view_of_file(space: &mut dyn Sections, (mapping, access, high, low, size): (Handle, AccessMask, Number, Number, ByteSize)) -> Result<Answer, Halt> {
    map(space, Mapped { mapping, access: access.0, high: high.0, low: low.0, size: size.0, base: 0 })
}

/// `MapViewOfFileEx`。
///
/// # Errors
/// [`map_view_of_file`] と同じ。
pub fn map_view_of_file_ex(space: &mut dyn Sections, (mapping, access, high, low, size, base): (Handle, AccessMask, Number, Number, DataLength, Va)) -> Result<Answer, Halt> {
    map(space, Mapped { mapping, access: access.0, high: high.0, low: low.0, size: size.0, base: base.get() })
}

/// ハンドル `mapping` の写像の、64 KiB の倍数の位置からの読むだけの見え方。windowscodecs の WICCreateBitmapFromSection が使う。
///
/// 写像でないハンドルは INVALID_HANDLE、2 GiB 以上は INVALID_PARAMETER、写像の終わりから後は ACCESS_DENIED で断る。
///
/// # Errors
/// 測っていない組と範囲、見え方の置き方の失敗。
pub fn read_view(space: &mut dyn Sections, mapping: Handle, range: Range<u32>) -> Result<Result<u32, WinError>, Halt> {
    let Some(Object::Section(key, rights)) = space.handles().get(mapping) else { return Ok(Err(WinError::INVALID_HANDLE)) };
    if range.len > i32::MAX.unsigned_abs() {
        return Ok(Err(WinError::INVALID_PARAMETER));
    }
    if range.start >= space.facts(key).ok_or(broken("ハンドルの写像が無い"))?.len {
        return Ok(Err(WinError::ACCESS_DENIED));
    }
    viewed(space, (key, rights, ViewKind::Read), range, Va::new(0))
}

/// `UnmapViewOfFile`。見え方の中のアドレスなら見え方を全て外して TRUE、他は ERROR_INVALID_ADDRESS で FALSE。
///
/// # Errors
/// 見え方でない確保の中のアドレス、外す途中の失敗。
pub fn unmap_view_of_file(space: &mut dyn Sections, (base,): (Va,)) -> Result<Answer, Halt> {
    match space.unmap(base.get())? {
        Ok(()) => Ok(Answer::new(TRUE)),
        Err(error) => Ok(Answer::fail(error, FALSE)),
    }
}

/// `FlushViewOfFile`。見え方かイメージの中の、終わりを越えない範囲なら TRUE、他は ERROR_INVALID_ADDRESS で FALSE。
///
/// # Errors
/// 範囲を調べる失敗。
pub fn flush_view_of_file(space: &mut dyn Sections, (base, size): (Va, DataLength)) -> Result<Answer, Halt> {
    if space.flushes(Region { base: base.get(), len: size.0 }) { Ok(Answer::new(TRUE)) } else { Ok(Answer::fail(WinError::INVALID_ADDRESS, FALSE)) }
}

/// 写像のハンドルを閉じた (CloseHandle) ことを数え、最後のハンドルなら名前を消し、見え方も無ければ実体を放す。
///
/// # Errors
/// 登録が無いか、実体を放せない。
pub fn close(space: &mut dyn Sections, key: SectionKey) -> Result<(), Halt> {
    match space.objects().closed(Shared::Section(key)).map_err(broken)? {
        Closed::Open => Ok(()),
        Closed::Last => space.handles_closed(key),
    }
}
