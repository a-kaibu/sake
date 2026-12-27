//! 名前の付いた共有メモリ (kernel32 の CreateFileMappingA・OpenFileMappingA・MapViewOfFile・MapViewOfFileEx・
//! UnmapViewOfFile)。
//!
//! 写像 (セクション) はページファイルを裏にする kome の一つの実体で、見え方 (view) はその実体を利用者の範囲へ
//! 置いたマッピング。同じ写像の見え方は同じ内容を共有し、FILE_MAP_COPY の見え方は kome の書き込み時の複製の
//! 権限で置くので、書いたページだけがそのプロセスの新しい実体へ写る (guest/filemap.golden の view.copy.*)。
//! 名前は [`crate::win::kernel32::objects`] の名前空間にあり、最後のハンドルが閉じると消える。写像そのものは
//! 見え方が残る間は生きる (guest/filemap2.golden の views_only.*)。見え方の置き方・外し方・VirtualQuery の
//! 見え方は [`crate::win::kernel32::vm`] の見え方の部分にある。
//!
//! 規則は全て Windows 実機で測った (guest/filemap.golden・guest/filemap2.golden・guest/sharemap.golden)。ファイルを裏にする
//! 写像は [`backed`] にある。

use sake_save::Save;
use kome::{BackingId, Prot};

use crate::end::{End, or_limit};
pub use crate::guest::{PAGE, align_up};
use crate::host::FoldedPath;
use crate::win::Answered;
use crate::win::ctx::Ctx;
use crate::win::error::WinError;
use crate::win::handles::{Handle, Object};
use crate::win::kernel32::Kernel32;
use crate::win::kernel32::objects::{Closed, ObjectName, Shared};
use crate::win::state;

/// 写像の鍵 (プロセスの中で写像を一つに決める番号)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Save)]
#[save(transparent)]
pub struct SectionKey(u32);

#[cfg(kani)]
impl SectionKey {
    /// 証明で使う番号 `number` の写像の鍵。
    pub const fn proof(number: u32) -> SectionKey {
        SectionKey(number)
    }
}

/// 写像の権限 (CreateFileMappingA の保護の指定の PAGE_*)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum SectionProtect {
    /// PAGE_READONLY
    #[save(1)]
    ReadOnly,
    /// PAGE_READWRITE
    #[save(2)]
    ReadWrite,
    /// PAGE_WRITECOPY
    #[save(3)]
    WriteCopy,
    /// PAGE_EXECUTE_READ
    #[save(4)]
    ExecuteRead,
    /// PAGE_EXECUTE_READWRITE
    #[save(5)]
    ExecuteReadWrite,
}

/// 見え方の権限 (MapViewOfFile のアクセスから決まる、VirtualQuery の AllocationProtect)。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum ViewKind {
    /// アクセス 0 (PAGE_NOACCESS)。
    #[save(1)]
    NoAccess,
    /// 読むだけ (PAGE_READONLY)。
    #[save(2)]
    Read,
    /// 読み書き (PAGE_READWRITE)。
    #[save(3)]
    Write,
    /// 読んで実行 (PAGE_EXECUTE_READ)。
    #[save(4)]
    ExecuteRead,
    /// 読み書きと実行 (PAGE_EXECUTE_READWRITE)。
    #[save(5)]
    ExecuteWrite,
    /// 書くまで共有 (PAGE_WRITECOPY)。
    #[save(6)]
    Copy,
    /// 書くまで共有して実行 (PAGE_EXECUTE_WRITECOPY)。
    #[save(7)]
    ExecuteCopy,
}

impl ViewKind {
    /// VirtualQuery の見え方の `PAGE_*`。
    ///
    /// # 契約
    /// - 後: NOACCESS 1、READONLY 2、READWRITE 4、WRITECOPY 8、EXECUTE_READ 0x20、EXECUTE_READWRITE 0x40、EXECUTE_WRITECOPY 0x80 (guest/filemap2.golden の rw.*・xrw.*) @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap2::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
    #[must_use]
    pub const fn value(self) -> u32 {
        match self {
            ViewKind::NoAccess => 0x01,
            ViewKind::Read => 0x02,
            ViewKind::Write => 0x04,
            ViewKind::Copy => 0x08,
            ViewKind::ExecuteRead => 0x20,
            ViewKind::ExecuteWrite => 0x40,
            ViewKind::ExecuteCopy => 0x80,
        }
    }

    /// 見え方を置く kome の権限 (書くまで共有する見え方は書き込み時の複製)。
    ///
    /// # 契約
    /// - 後: NOACCESS は無し、読むだけは読み、読み書きは読み書き、実行はそれに実行を足し、書くまで共有は読み (と実行) の書き込み時の複製 @kani(view_accesses_follow_the_measured_table) @test(sake::guests filemap::the_default_host_matches_windows)
    #[must_use]
    pub const fn prot(self) -> Prot {
        match self {
            ViewKind::NoAccess => Prot::NONE,
            ViewKind::Read => Prot::READ,
            ViewKind::Write => Prot::READ_WRITE,
            ViewKind::ExecuteRead => Prot::READ_EXECUTE,
            ViewKind::ExecuteWrite => Prot::READ_WRITE_EXECUTE,
            ViewKind::Copy => Prot::READ.copy_on_write(),
            ViewKind::ExecuteCopy => Prot::READ_EXECUTE.copy_on_write(),
        }
    }
}

/// ハンドルが許す見え方。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum SectionRights {
    /// 作ったハンドルか FILE_MAP_ALL_ACCESS で開いたハンドル: どの見え方も。
    #[save(1)]
    All,
    /// FILE_MAP_READ か FILE_MAP_COPY で開いたハンドル (kernel32 は FILE_MAP_COPY を FILE_MAP_READ で開く。
    /// guest/filemap2.golden の open.copy.view_read)。
    #[save(2)]
    Read,
    /// FILE_MAP_WRITE で開いたハンドル。
    #[save(3)]
    Write,
    /// FILE_MAP_READ | FILE_MAP_WRITE で開いたハンドル。
    #[save(4)]
    ReadWrite,
}

/// 同じ名前のオブジェクト `shared` がもうあるときの写像の作成の答え。
///
/// # 契約
/// - 拒む: ハンドルが尽きれば `Limit`、登録が無ければ `state` の失敗
/// - 後: 写像ならその新しいハンドルと ERROR_ALREADY_EXISTS、他は 0 と ERROR_INVALID_HANDLE (guest/filemap.golden の named.*) @test(sake::guests filemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ハンドルを入れた後で登録が無いと分かれば止まる
pub fn existing_name(ctx: &mut Ctx<'_, '_, Kernel32>, shared: Shared) -> Result<Answered, End> {
    match shared {
        Shared::Section(key) => Ok(Answered { value: section_handle(ctx, key, SectionRights::All)?.0, error: WinError::ALREADY_EXISTS }),
        Shared::Event(_) | Shared::Mutex(_) | Shared::Semaphore(_) | Shared::Timer(_) => Ok(Answered { value: 0, error: WinError::INVALID_HANDLE }),
    }
}

/// 中身の入った実体 `backing` を、大きさ `len` の新しい写像として表と名前空間に入れ、そのハンドルを返す。
///
/// # 契約
/// - 前: `backing` は呼び出し元のプロセスが参照を持つ、`len` をページへ切り上げた大きさの実体。`name` の名前のオブジェクトは無い @caller
/// - 拒む: 鍵かハンドルが尽きれば `End`
/// - 後: 新しい写像とそのハンドル @test(sake::guests filemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 写像を入れた後でハンドルが尽きれば止まる
///
/// 篩型で絞らない: 大きさはどの値でも (写像の大きさを覚えるだけ)
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, BackingId, u32, (SectionProtect, bool), Option<ObjectName>, Option<FoldedPath>) -> Result<Handle, End>)]
pub fn publish(ctx: &mut Ctx<'_, '_, Kernel32>, backing: BackingId, len: u32, (protect, reserve): (SectionProtect, bool), name: Option<ObjectName>, file: Option<FoldedPath>) -> Result<Handle, End> {
    let process = ctx.process();
    let key = ctx.dll_mut().mappings.insert(backing, process, len, protect, reserve, file)?;
    let handle = ctx.parts().1.handles.insert(Object::Section(key, SectionRights::All)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.dll_mut().objects.insert(Shared::Section(key), name)?;
    Ok(handle)
}

/// 写像 `key` の新しいハンドルを権利 `rights` で作り、名前空間のハンドルの数を一つ増やす。
///
/// # 契約
/// - 前: `key` は名前空間に登録した写像 @caller
/// - 拒む: 実体の参照かハンドルが尽きれば `Limit`、登録が無ければ `state` の失敗
/// - 後: 新しいハンドル。呼び出し元のプロセスは写像の実体の参照を持つ (初めて開いたプロセスなら一つ得る) @test(sake::guests filemap::the_default_host_matches_windows) @test(sake::guests sharemap::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 参照かハンドルを得た後で止まる
pub fn section_handle(ctx: &mut Ctx<'_, '_, Kernel32>, key: SectionKey, rights: SectionRights) -> Result<Handle, End> {
    let process = ctx.process();
    let section = ctx.dll().mappings.get(key).ok_or(state("開く写像が無い"))?;
    if !section.holders.contains(&process) {
        let backing = section.backing;
        or_limit(ctx.env().kernel.retain_backing(process, backing))?.map_err(End::Limit)?;
        ctx.dll_mut().mappings.get_mut(key).ok_or(state("開く写像が無い"))?.holders.insert(process);
    }
    let handle = ctx.parts().1.handles.insert(Object::Section(key, rights)).ok_or(End::Limit(kome::Resource::HostMemory))?;
    ctx.dll_mut().objects.opened(Shared::Section(key))?;
    Ok(handle)
}

/// 写像のハンドルを閉じた (CloseHandle) ことを数え、最後のハンドルなら名前を消す。見え方も無ければ写像の実体を放す。
///
/// # 契約
/// - 前: ハンドルは表から外した @caller
/// - 拒む: 登録が無いか、実体を放せなければ `End`
/// - 後: 名前空間のハンドルの数が一つ減る。最後のハンドルなら名前が消え、見え方も無ければ写像を表から外して実体の参照を放した (guest/filemap2.golden の views_only.*) @test(sake::guests filemap2::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 数えた後で実体を放す途中で止まる
pub(in crate::win) fn close(ctx: &mut Ctx<'_, '_, Kernel32>, key: SectionKey) -> Result<(), End> {
    match ctx.dll_mut().objects.closed(Shared::Section(key))? {
        Closed::Open => Ok(()),
        Closed::Last => {
            if let Some(unused) = ctx.dll_mut().mappings.handles_closed(key)? {
                release(ctx.env(), unused)?;
            }
            Ok(())
        }
    }
}

mod table;
pub(in crate::win) use self::table::{Mappings, release};

pub mod backed;
pub(in crate::win) use self::backed::{SectionReads, settled, written};
pub use self::backed::{follow_move, held};
