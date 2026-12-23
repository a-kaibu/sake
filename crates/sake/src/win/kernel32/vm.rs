//! `VirtualAlloc`・`VirtualFree`・`VirtualQuery` の領域の規則と、利用者の範囲の確保の記録。
//!
//! 利用者の範囲に置くもの (VirtualAlloc の領域、イメージ、スタック、ヒープ、環境の写しなど) は全て
//! ここの [`Windows::allocate`] か `reserve_region` か [`Windows::record_image`] を通り、確保の先頭・
//! 長さ・確保の時の権限・出どころを `allocations` に記録する。`VirtualQuery` はこの記録とマッピングから
//! 答える。kome のマッピングを直に置く・外す `Env` の口は [`Recording`] を求め、それを作れるのはこの
//! モジュールだけなので、他の所は記録せずに範囲を取れない (システムの範囲のページもここが取る)。
//!
//! 領域は `VirtualAlloc` が予約した範囲で、先頭は確保の粒度 (64 KiB) に、長さはページに揃う。
//! 領域の中の各ページは、予約だけか、内容を持つ (確定した) かのどちらかである。どちらであるかは
//! kome のマッピング (予約だけのマッピングか、実体のあるマッピングか) が唯一の記録で、ここでは
//! 写しを持たない。

use crate::win::cases::Kernel32Case;
use kome::{BackingOffset, GuestRange, MapSource, PageSize, Prot, Resource};

use crate::win::{Env, GATE_FIRST, GATE_LAST, GATE_SLOT, SHARED_FIRST, SYSTEM_FIRST, SYSTEM_LAST, Windows, state};
use crate::end::{End, Unsupported, or_limit};
use crate::guest::{GRANULE, PAGE, PageLen, Va, align_down, align_up};
use crate::win::USER_FIRST;
use crate::win::USER_LAST;
use crate::win::error::WinError;
use crate::copies::{Shown, copy_protect};
use crate::load::Placed;
use crate::pe::{Image, Import, Width};
use kome::{ProcessId, ProcessPhase};

/// 両端を含む範囲 `first..=last` のバイト数 (`u64::from` は定数の中では呼べないので u32 で数え、使う所で広げる)。
/// 前提の下では回り込まないので、回り込む演算は厳密な引き算と足し算に一致する。
///
/// # 契約
/// - 前: `first <= last` で、`last - first` は `u32::MAX` より小さい @flux
/// - 後: `last - first + 1` @test(spans_count_both_ends)
#[flux_rs::spec(fn(first: u32, last: u32{first <= last && last - first < 4294967295}) -> u32)]
const fn span(first: u32, last: u32) -> u32 {
    last.wrapping_sub(first).wrapping_add(1)
}

/// 利用者の範囲の大きさ。
const USER_SPAN: u32 = span(USER_FIRST, USER_LAST);
/// システムの範囲の大きさ。
const SYSTEM_SPAN: u32 = span(SYSTEM_FIRST, SYSTEM_LAST);

/// 範囲を記録する所 (このモジュール) の証。kome のマッピングを直に置く・外す `Env` の口 (`commit`・
/// `reserve`・`map`・`unmap`) はこれを求める。欄が非公開なので、作れるのはこのモジュールだけ。
pub(crate) struct Recording(());

/// このモジュールが `Env` の口へ渡す証。
const RECORDING: Recording = Recording(());

/// 利用者が使えない範囲 (0 から利用者の範囲の前までと、共有のページから上) を、内容の無い予約で塞ぐ。
///
/// # 契約
/// - 拒む: 資源が尽きるか kome の失敗なら `End`
/// - 後: 二つの範囲を内容の無い予約にする @test(sake::guests vquery::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 塞ぐ途中で止まる (後片付けは実行統括がプロセスごと行う)
pub(in crate::win) fn block_unusable(env: &mut Env<'_>, process: ProcessId) -> Result<(), End> {
    let blocked = [
        (0, u64::from(USER_FIRST)),
        (SHARED_FIRST, u64::from(SHARED_FIRST.wrapping_neg())),
    ];
    for (first, len) in blocked {
        env.reserve(&RECORDING, process, Va::new(first), len)?.map_err(End::Limit)?;
    }
    Ok(())
}

/// 表の関数の入口 (枠) ごとの、ゲストが読むバイト: 他の関数へ移すだけの kernel32 の関数の入口と同じ
/// `mov edi,edi`・`push ebp`・`mov ebp,esp`・`pop ebp`・`jmp [番地]` と 4 つの `int3` (Windows 実機 guest/apistub.golden)。
/// 番地は読める [`GATE_FIRST`]。ゲストがここへ来ると実行統括が表の関数を呼ぶので、このバイトは実行しない。
///
/// 椎名里緒 (体験版 0b71) は入口の 8 バイトにブレークポイント (0xCC) が無いことを確かめる。
const GATE_CODE: [u8; 16] = {
    let [a, b, c, d] = GATE_FIRST.to_le_bytes();
    [0x8B, 0xFF, 0x55, 0x8B, 0xEC, 0x5D, 0xFF, 0x25, a, b, c, d, 0xCC, 0xCC, 0xCC, 0xCC]
};
const _: () = assert!(GATE_SLOT == 16, "入口のバイトは枠の大きさ");

/// 境界の入口の番地か。
///
/// # 契約
/// - 後: GATE_FIRST から GATE_LAST までなら真 @test(the_entries_are_found_at_both_ends)
///
/// 篩型で絞らない: 番地はどの値でも (比べるだけ)
#[flux_rs::spec(fn(kome::GuestAddr) -> bool)]
pub(in crate::win) fn is_gate(addr: kome::GuestAddr) -> bool {
    let first = u64::from(GATE_FIRST);
    let last = u64::from(GATE_LAST);
    first <= addr.get() && addr.get() <= last
}

/// `addr` を含む境界の入口のページに、読んで実行できる [`GATE_CODE`] を置く。入口のバイトを読むゲストは少ないので、
/// 初めて触れたページだけを置く ([`Env::repair`])。
///
/// # 契約
/// - 前: `addr` は境界の入口の範囲で、そのページはまだ置いていない @caller
/// - 拒む: 資源が尽きるか kome の失敗なら `End`
/// - 後: そのページは読んで実行できる、枠ごとの [`GATE_CODE`] @test(sake::guests apistub::the_default_host_matches_windows)
/// - 変える: env
/// - 失敗: 変えうる env — 置く途中で止まる (後片付けは実行統括がプロセスごと行う)
pub(in crate::win) fn place_gate(env: &mut Env<'_>, process: ProcessId, addr: kome::GuestAddr) -> Result<(), End> {
    let len = u64::from(PAGE);
    let contents: Vec<u8> = GATE_CODE.iter().copied().cycle().take(crate::guest::host_len(PAGE)).collect();
    let backing = or_limit(env.kernel.create_backing(process, len))?.map_err(End::Limit)?;
    if !matches!(env.fill(backing, len, &contents), Ok(true)) {
        env.kernel.release_backing(process, backing)?;
        return Err(End::Limit(Resource::HostMemory));
    }
    let page = kome::GuestAddr::new(addr.get() & !u64::from(PAGE - 1));
    let range = GuestRange::new(page, len).ok_or(state("境界の入口のページの範囲"))?;
    or_limit(env.map(&RECORDING, process, range, MapSource::Backing { backing, offset: BackingOffset::new(0) }, Prot::READ_EXECUTE))?.map_err(End::Limit)?;
    env.kernel.release_backing(process, backing)?;
    Ok(())
}

/// MEM_COMMIT
pub const MEM_COMMIT: u32 = 0x1000;
/// MEM_RESERVE
pub const MEM_RESERVE: u32 = 0x2000;
/// MEM_DECOMMIT
pub const MEM_DECOMMIT: u32 = 0x4000;
/// MEM_RELEASE
pub const MEM_RELEASE: u32 = 0x8000;
/// MEM_RESET
pub const MEM_RESET: u32 = 0x8_0000;
/// MEM_TOP_DOWN
pub const MEM_TOP_DOWN: u32 = 0x10_0000;
/// MEM_WRITE_WATCH
pub const MEM_WRITE_WATCH: u32 = 0x20_0000;
/// MEM_PHYSICAL
pub const MEM_PHYSICAL: u32 = 0x40_0000;
/// MEM_RESET_UNDO
pub const MEM_RESET_UNDO: u32 = 0x100_0000;
/// MEM_LARGE_PAGES
pub const MEM_LARGE_PAGES: u32 = 0x2000_0000;

/// MEM_FREE (VirtualQuery の状態)
pub const MEM_FREE: u32 = 0x1_0000;
/// MEM_PRIVATE (VirtualQuery の種類)
pub const MEM_PRIVATE: u32 = 0x2_0000;
/// MEM_IMAGE (VirtualQuery の種類)
pub const MEM_IMAGE: u32 = 0x100_0000;
/// MEM_MAPPED (VirtualQuery の種類)
pub const MEM_MAPPED: u32 = 0x4_0000;
/// PAGE_EXECUTE_WRITECOPY (イメージの確保の時の権限)
const PAGE_EXECUTE_WRITECOPY: u32 = 0x80;
/// PAGE_GUARD (見張りの修飾)
const PAGE_GUARD: u32 = 0x100;
/// PAGE_NOCACHE
const PAGE_NOCACHE: u32 = 0x200;
/// 32 ビットのプロセス (大きなアドレスを使わない実行ファイル) の利用者の範囲の最後のアドレス。
/// その上の 64 KiB は VirtualQuery が ERROR_INVALID_PARAMETER で断る (guest/vquery.golden の outside.top)。
pub(super) const USER_LIMIT: u32 = 0x7FFE_FFFF;
/// 64 ビットの Windows (WOW64) が大きなアドレスを使わない 32 ビットのプロセスのために予約する上の半分の
/// 確保の先頭。VirtualQuery は [`HIGH_FIRST`] から [`HIGH_END`] の前までを、この先頭の予約だけの確保
/// (確保の時の権限 PAGE_READONLY、MEM_PRIVATE) と答える (guest/vquery.golden の outside.kernel)。
const HIGH_RESERVE: u32 = 0x7FFF_0000;
/// 上の半分の予約の終わり (含まない)。ここからは ERROR_INVALID_PARAMETER (guest/vquery.golden の outside.last)。
const HIGH_END: u32 = 0xFFFF_0000;
/// 上の半分の予約のうち、VirtualQuery が答える最初のアドレス (予約の最初のページは
/// ERROR_INVALID_PARAMETER。guest/vquery.golden の outside.top と outside.top_second_page)。
const HIGH_FIRST: u32 = 0x7FFF_1000;

const API_ALLOC: &str = "VirtualAlloc";
const API_FREE: &str = "VirtualFree";
const API_QUERY: &str = "VirtualQuery";

/// ページの保護の指定 (`PAGE_*`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PageProtect {
    /// PAGE_NOACCESS
    NoAccess,
    /// PAGE_READONLY
    ReadOnly,
    /// PAGE_READWRITE
    ReadWrite,
    /// PAGE_EXECUTE (kome の権限は PAGE_EXECUTE_READ と同じで、違いは [`pagemarks::Marks`] が覚える)
    Execute,
    /// PAGE_EXECUTE_READ
    ExecuteRead,
    /// PAGE_EXECUTE_READWRITE
    ExecuteReadWrite,
}

impl PageProtect {
    /// kome の権限が互いに違う五つの指定。
    const ALL: [PageProtect; 5] = [PageProtect::NoAccess, PageProtect::ReadOnly, PageProtect::ReadWrite, PageProtect::ExecuteRead, PageProtect::ExecuteReadWrite];

    /// `PAGE_*` の値。
    ///
    /// # 契約
    /// - 後: `PAGE_*` の値 ([`protect`] の逆) @test(every_protect_value_has_one_meaning)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (ゲストとの間で移すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    pub const fn value(self) -> u32 {
        match self {
            PageProtect::NoAccess => 0x01,
            PageProtect::ReadOnly => 0x02,
            PageProtect::ReadWrite => 0x04,
            PageProtect::Execute => 0x10,
            PageProtect::ExecuteRead => 0x20,
            PageProtect::ExecuteReadWrite => 0x40,
        }
    }

    /// kome の権限から。
    ///
    /// # 契約
    /// - 拒む: 五つの指定のどれの権限でもなければ `None`
    /// - 後: 権限が `prot` の指定 ([`PageProtect::prot`] の逆。PAGE_EXECUTE は PAGE_EXECUTE_READ と答える) @test(every_protect_value_has_one_meaning)
    #[must_use]
    pub fn from_prot(prot: Prot) -> Option<PageProtect> {
        PageProtect::ALL.into_iter().find(|candidate| candidate.prot() == prot)
    }

    /// kome の権限。
    ///
    /// # 契約
    /// - 後: kome の権限 @test(sake::headless the_default_host_matches_windows)
    #[must_use]
    pub const fn prot(self) -> Prot {
        match self {
            PageProtect::NoAccess => Prot::NONE,
            PageProtect::ReadOnly => Prot::READ,
            PageProtect::ReadWrite => Prot::READ_WRITE,
            PageProtect::Execute | PageProtect::ExecuteRead => Prot::READ_EXECUTE,
            PageProtect::ExecuteReadWrite => Prot::READ_WRITE_EXECUTE,
        }
    }
}

/// 五つの権限の一つと、見張りの修飾 (PAGE_GUARD) の有無。Windows は PAGE_NOACCESS に見張りを付けさせない
/// (guest/guard.golden の alloc.noaccess_guard・protect.noaccess_guard) ので、作る口 [`protect`] は
/// その組を作らない。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Protection {
    /// 見張りの下の権限。
    page: PageProtect,
    /// 見張りがあるか。
    guard: bool,
}

impl Protection {
    /// 見張りの無い権限。
    ///
    /// # 契約
    /// - 後: 権限 `page` で見張りの無い指定 @test(every_protect_value_has_one_meaning)
    #[must_use]
    pub const fn plain(page: PageProtect) -> Protection {
        Protection { page, guard: false }
    }

    /// `PAGE_*` の値 (見張りがあれば PAGE_GUARD を足す)。
    ///
    /// # 契約
    /// - 後: 権限の `PAGE_*` に、見張りがあれば PAGE_GUARD を足した値 ([`protect`] の逆) @test(every_protect_value_has_one_meaning)
    ///
    /// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
    #[must_use]
    #[flux_rs::spec(fn(Protection) -> u32)]
    pub const fn value(self) -> u32 {
        self.page.value() | if self.guard { PAGE_GUARD } else { 0 }
    }

    /// kome の権限 (見張りがあれば kome の見張りの印を付ける)。
    ///
    /// # 契約
    /// - 後: 権限の kome の権限に、見張りがあれば見張りの印を付けた権限 @test(every_protect_value_has_one_meaning) @test(sake::guests guard::the_default_host_matches_windows)
    #[must_use]
    pub const fn prot(self) -> Prot {
        let prot = self.page.prot();
        if self.guard { prot.guarded() } else { prot }
    }

    /// kome の権限から。
    ///
    /// # 契約
    /// - 拒む: 見張りの下が五つの権限のどれでもないか、見張りのある PAGE_NOACCESS なら `None`
    /// - 後: 権限が `prot` の指定 ([`Protection::prot`] の逆。PAGE_EXECUTE は PAGE_EXECUTE_READ と答える) @test(every_protect_value_has_one_meaning)
    #[must_use]
    pub fn from_prot(prot: Prot) -> Option<Protection> {
        let page = PageProtect::from_prot(prot.unguarded())?;
        let guard = prot.is_guarded();
        (!guard || page != PageProtect::NoAccess).then_some(Protection { page, guard })
    }
}

/// 保護の指定を解釈した結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protect {
    /// 扱える指定。
    Valid(Protection),
    /// Windows が `ERROR_INVALID_PARAMETER` で拒む指定。
    Invalid,
    /// 書くまでの写しの指定 (PAGE_WRITECOPY・PAGE_EXECUTE_WRITECOPY)。写像とイメージのページだけに付き、書いた後の権限を持つ。
    WriteCopy(Protection),
    /// 対応範囲に無い指定。
    Unsupported(Kernel32Case),
}

/// 確定したページの `VirtualQuery` の見え方の `PAGE_*`。イメージのまだ書いていないページは、書ける権限なら
/// 書くまでの写し (PAGE_WRITECOPY・PAGE_EXECUTE_WRITECOPY)、書けない権限ならその権限 (guest/vprotimg.golden の
/// header.rw・header.back・data.ro)。
///
/// # 契約
/// - 拒む: 五つの指定のどれの権限でもなければ内部の状態の誤り
/// - 後: 書くまでの写しで書ける権限なら [`copy_protect`]、そうでなければ権限の `PAGE_*` @test(sake::guests vprotimg::the_default_host_matches_windows) @test(sake::guests imgwrite::the_default_host_matches_windows)
///
/// 篩型で絞らない: `PAGE_*` は値の集まりで、範囲で述べる数ではない
#[flux_rs::sig(fn(Shown) -> Result<u32, End>)]
fn shown_protect(shown: Shown) -> Result<u32, End> {
    let open = shown.prot.unguarded();
    // kome の書き込み時の複製 (FILE_MAP_COPY の見え方の、まだ書いていないページ。guest/filemap.golden の view.copy.query)。
    if open.is_copy_on_write() {
        return Ok(copy_protect(open) | if shown.prot.is_guarded() { PAGE_GUARD } else { 0 });
    }
    if shown.copy && open.allows(kome::Access::Write) {
        return Ok(copy_protect(open) | if shown.prot.is_guarded() { PAGE_GUARD } else { 0 });
    }
    Ok(Protection::from_prot(shown.prot).ok_or(state("PAGE_* に無い権限"))?.value())
}

/// `PAGE_*` の値を解釈する。
///
/// # 契約
/// - 後: `PAGE_*` の値の解釈。六つの権限はそのまま、PAGE_NOACCESS の他の五つには PAGE_GUARD を付けられる。PAGE_GUARD だけ・PAGE_NOACCESS|PAGE_GUARD・PAGE_GUARD|PAGE_NOCACHE は無効 (guest/guard.golden の alloc.* と protect.*)。書くまでの写しは書いた後の権限の [`Protect::WriteCopy`]。他の修飾は扱わない。他は無効 @kani(protect_values_round_trip) @test(every_protect_value_has_one_meaning) @test(sake::guests guard::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32) -> Protect)]
pub const fn protect(value: u32) -> Protect {
    let guard = value & PAGE_GUARD != 0;
    if guard && value & PAGE_NOCACHE != 0 {
        return Protect::Invalid;
    }
    // PAGE_NOCACHE・PAGE_WRITECOMBINE は扱わない。
    if value & 0x600 != 0 {
        return Protect::Unsupported(Kernel32Case::PageCache);
    }
    let page = match value & !PAGE_GUARD {
        0x01 if !guard => PageProtect::NoAccess,
        0x02 => PageProtect::ReadOnly,
        0x04 => PageProtect::ReadWrite,
        0x20 => PageProtect::ExecuteRead,
        0x40 => PageProtect::ExecuteReadWrite,
        0x08 => return Protect::WriteCopy(Protection { page: PageProtect::ReadWrite, guard }),
        0x80 => return Protect::WriteCopy(Protection { page: PageProtect::ExecuteReadWrite, guard }),
        0x10 => PageProtect::Execute,
        _ => return Protect::Invalid,
    };
    Protect::Valid(Protection { page, guard })
}

/// `VirtualAlloc` の確保の種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AllocKind {
    /// 予約だけ。
    Reserve,
    /// 予約済みの範囲を確定する。アドレスが NULL なら、予約して確定する。
    Commit,
    /// 予約して確定する。
    ReserveCommit,
}

/// 場所を任された確保を、利用者の範囲のどちらの端に近い空きへ置くか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// 最も低い空き。
    Low,
    /// 最も高い空き (MEM_TOP_DOWN)。
    High,
}

/// 利用者の範囲の確保の出どころ。`VirtualQuery` が Windows と同じ形で答えられるか、`VirtualFree` が
/// 外してよいかを決める。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `VirtualAlloc` の領域。
    Virtual,
    /// 実行ファイルか DLL のイメージ。
    Image,
    /// スレッドのスタック。
    Stack,
    /// プロセスのヒープと、伸びるヒープが後から足した区画 (Windows と形が違う)。
    Heap,
    /// `HeapCreate` のヒープの初めの区画 (予約して、確定は初めの大きさから使う分だけ伸ばす。Windows と同じ形)。
    CreatedHeap,
    /// `GetEnvironmentStringsA` の写し。
    Environment,
    /// スレッドの TLS の区画。
    ThreadTls,
    /// COM の物の区画。
    Com,
    /// DIB セクションの画素。
    DibBits,
    /// DirectDraw の面の画素。
    Surface,
    /// usp10 の文字の種類の表と SCRIPT_CACHE。
    ScriptTables,
    /// opengl32 の文字列 (glGetString。Windows では DLL のイメージの中)。
    GlTexts,
    /// DirectSound が所有する二次バッファの PCM。
    SoundBuffer,
    /// 写像の見え方 (MapViewOfFile)。
    View(View),
}

impl Allocation {
    /// 写像の見え方なら、その見え方。
    ///
    /// # 契約
    /// - 拒む: 写像の見え方でなければ `None`
    /// - 後: [`Origin::View`] の中身 @test(sake::guests filemap::the_default_host_matches_windows)
    pub(in crate::win) const fn mapped_view(self) -> Option<View> {
        match self.origin {
            Origin::View(view) => Some(view),
            Origin::Virtual | Origin::Image | Origin::Stack | Origin::Heap | Origin::CreatedHeap | Origin::Environment | Origin::ThreadTls | Origin::Com | Origin::DibBits | Origin::Surface | Origin::ScriptTables | Origin::GlTexts | Origin::SoundBuffer => None,
        }
    }
}

impl Origin {
    /// `VirtualQuery` の答える種類 (`Type`)。Windows で形の違う確保 (Windows はヒープから取るか、
    /// 区画を共有の写しにする) は、扱わない場合の名前。
    ///
    /// # 契約
    /// - 拒む: Windows と形の違う確保なら、扱わない場合の名前
    /// - 後: VirtualAlloc・音のバッファ・スタックと、ヒープ・環境の写し・TLS・COM の物・DIB の画素 (guest/vwalk.golden) は MEM_PRIVATE、イメージは MEM_IMAGE、写像の見え方は MEM_MAPPED (guest/filemap.golden の view.write.query) @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests vwalk::the_default_host_matches_windows)
    const fn query_type(self) -> Shape {
        match self {
            Origin::Virtual
            | Origin::SoundBuffer
            | Origin::Stack
            | Origin::Heap
            | Origin::CreatedHeap
            | Origin::Environment
            | Origin::ThreadTls
            | Origin::Com
            | Origin::DibBits => Shape::Same(MEM_PRIVATE),
            Origin::Image => Shape::Same(MEM_IMAGE),
            Origin::View(_) => Shape::Same(MEM_MAPPED),
            Origin::Surface => Shape::Unsupported(Kernel32Case::AddressInSurfacePixels),
            Origin::GlTexts => Shape::Unsupported(Kernel32Case::AddressInGlTexts),
            Origin::ScriptTables => Shape::Unsupported(Kernel32Case::AddressInScriptTables),
        }
    }
}

/// 確保を `VirtualQuery` が Windows と同じ形で答えられるか。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shape {
    /// 同じ形。種類 (`Type`) の値。
    Same(u32),
    /// Windows と形が違う。扱わない場合の名前。
    Unsupported(Kernel32Case),
}

/// 利用者の範囲の一つの確保。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Allocation {
    /// 長さ (ページの倍数)。
    len: u32,
    /// 確保の時の権限 (`PAGE_*` の値、VirtualQuery の `AllocationProtect`)。
    protect: u32,
    /// 出どころ。
    origin: Origin,
}

/// `VirtualQuery` の答え (`MEMORY_BASIC_INFORMATION`)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BasicInfo {
    /// 問うたアドレスのページ。
    pub base: u32,
    /// 確保の先頭。空きなら 0。
    pub allocation: u32,
    /// 確保の時の権限。空きなら 0。
    pub allocation_protect: u32,
    /// `base` から続く、状態と権限が同じページの長さ。
    pub size: u32,
    /// MEM_COMMIT・MEM_RESERVE・MEM_FREE。
    pub state: u32,
    /// 今の権限。予約だけなら 0、空きなら PAGE_NOACCESS。
    pub protect: u32,
    /// MEM_PRIVATE・MEM_IMAGE。空きなら 0。
    pub kind: u32,
}

impl BasicInfo {
    /// 構造体の大きさ。
    pub const LEN: u32 = 28;

    /// ゲストへ書くバイト列。
    ///
    /// # 契約
    /// - 後: 七つの 32 ビットの欄をこの順にリトルエンディアンで並べた 28 バイト @test(sake::guests vquery::the_default_host_matches_windows)
    #[must_use]
    ///
    /// 篩型で絞らない: 語はどの値でも (読み書きするか返すだけ)
    #[flux_rs::spec(fn(Self) -> [u8; 28])]
    pub fn bytes(self) -> [u8; 28] {
        let fields = [self.base, self.allocation, self.allocation_protect, self.size, self.state, self.protect, self.kind];
        let mut out = [0u8; 28];
        for (chunk, value) in out.as_chunks_mut::<4>().0.iter_mut().zip(fields) {
            *chunk = value.to_le_bytes();
        }
        out
    }
}

/// 確保の種類の解釈。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// 扱える指定と、場所を任されたときの探し方。
    Valid(AllocKind, Side),
    /// Windows が `ERROR_INVALID_PARAMETER` で拒む指定。
    Invalid,
    /// 対応範囲に無い指定。
    Unsupported(Kernel32Case),
}

/// `MEM_*` の値を解釈する。
///
/// # 契約
/// - 後: `MEM_*` の値の解釈 (予約、確定、両方は扱い、MEM_TOP_DOWN が付けば上から探す。他の特別な指定は扱わない、他は無効) @kani(alloc_kinds_keep_every_bit) @test(sake::guests valloctop::the_default_host_matches_windows)
#[must_use]
///
/// 篩型で絞らない: 収まりはビットごとの演算の性質で Flux は追えない (docs/flux.md)
#[flux_rs::spec(fn(u32) -> Kind)]
pub const fn alloc_kind(value: u32) -> Kind {
    let special = MEM_RESET | MEM_RESET_UNDO | MEM_WRITE_WATCH | MEM_PHYSICAL | MEM_LARGE_PAGES;
    if value & special != 0 && value & !(special | MEM_TOP_DOWN | MEM_COMMIT | MEM_RESERVE) == 0 {
        return Kind::Unsupported(Kernel32Case::OtherAllocationType);
    }
    let side = if value & MEM_TOP_DOWN == 0 { Side::Low } else { Side::High };
    match value & !MEM_TOP_DOWN {
        MEM_RESERVE => Kind::Valid(AllocKind::Reserve, side),
        MEM_COMMIT => Kind::Valid(AllocKind::Commit, side),
        0x3000 => Kind::Valid(AllocKind::ReserveCommit, side),
        _ => Kind::Invalid,
    }
}

/// 空き `[start, end)` の中で、`len` バイトが入る最も高い、確保の粒度に揃った先頭。入らなければ `None`。
///
/// # 契約
/// - 拒む: `先頭 + len <= end` を満たす `start` 以上の 64 KiB の倍数が無ければ `None`
/// - 後: それを満たす最も大きい先頭 @kani(top_of_gap_is_the_highest_fit)
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, u32, u32) -> Option<u32>)]
const fn top_of_gap(start: u32, end: u32, len: u32) -> Option<u32> {
    match end.checked_sub(len) {
        Some(room) => {
            let base = align_down(room, GRANULE);
            if base < start { None } else { Some(base) }
        }
        None => None,
    }
}

/// ページを並べた範囲。先頭と終わりはページに揃う。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Pages {
    first: u32,
    /// 終わりの次のアドレス。`first` より大きい。
    end: u32,
}

impl Pages {
    /// `addr` から `size` バイトにかかるページ。アドレス空間を越えるなら `None`。
    ///
    /// # 契約
    /// - 拒む: アドレス空間を越えるなら `None`
    /// - 後: `addr` から `size` バイトにかかるページ
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(u32, u32) -> Option<Pages>)]
    fn covering(addr: u32, size: u32) -> Option<Pages> {
        let first = align_down(addr, PAGE);
        let end = align_up(addr.checked_add(size)?, PAGE)?;
        (end > first).then_some(Pages { first, end })
    }

    /// # 契約
    /// - 後: ページの並びのバイト数
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(Self) -> u32)]
    const fn len(self) -> u32 {
        self.end.wrapping_sub(self.first)
    }

    /// # 契約
    /// - 後: ページの並びが `base` から `len` バイトの中にあるか
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self, u32, u32) -> bool)]
    fn within(self, base: u32, len: u32) -> bool {
        base <= self.first && base.checked_add(len).is_some_and(|end| self.end <= end)
    }
}

impl Windows {
    /// 利用者の範囲の確保の長さの和 (GlobalMemoryStatus の仮想の空き)。
    ///
    /// # 契約
    /// - 後: 記録した確保の長さの和 (32 ビットを超えれば u32::MAX) @test(the_krkrboot_scenario_translated_matches_windows)
    ///
    /// 篩型で絞らない: 個数はどの値でも (数えを返すだけ)
    #[flux_rs::spec(fn(&Self) -> u32)]
    pub(in crate::win) fn allocated_bytes(&self) -> u32 {
        self.kernel32.allocations.values().fold(0u32, |sum, allocation| sum.saturating_add(allocation.len))
    }

    /// `addr` を含む確保の先頭と確保。
    ///
    /// # 契約
    /// - 拒む: どの確保にも入らなければ `None`
    /// - 後: `addr` を含む確保の先頭と確保
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32) -> Option<(u32, Allocation)>)]
    fn allocation_of(&self, addr: u32) -> Option<(u32, Allocation)> {
        let (&base, &allocation) = self.kernel32.allocations.range(..=addr).next_back()?;
        (addr.wrapping_sub(base) < allocation.len).then_some((base, allocation))
    }

    /// `addr` を含む `VirtualAlloc` の領域の先頭と長さ。他の出どころの確保は扱わない。
    ///
    /// # 契約
    /// - 拒む: VirtualAlloc の領域でない確保の中なら `End`
    /// - 後: `addr` を含む VirtualAlloc の領域の先頭と長さ。どの確保にも入らなければ `None`
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &str, u32) -> Result<Option<(u32, u32)>, End>)]
    fn region_of(&self, api: &'static str, addr: u32) -> Result<Option<(u32, u32)>, End> {
        match self.allocation_of(addr) {
            None => Ok(None),
            Some((base, Allocation { len, protect: _, origin: Origin::Virtual })) => Ok(Some((base, len))),
            Some((_, Allocation { origin: Origin::Image | Origin::Stack | Origin::Heap | Origin::CreatedHeap | Origin::Environment | Origin::ThreadTls | Origin::Com | Origin::DibBits | Origin::Surface | Origin::ScriptTables | Origin::GlTexts | Origin::SoundBuffer | Origin::View(_), .. })) => {
                Err(End::Unsupported(Unsupported::Api { api, case: Kernel32Case::AddressInForeignAllocation.into() }))
            }
        }
    }

    /// `addr` を含む、`VirtualProtect` が権限を変えられる確保 (VirtualAlloc の領域と実行ファイル・DLL の
    /// イメージ) の先頭と長さ。
    ///
    /// # 契約
    /// - 拒む: VirtualAlloc の領域でもイメージでもない確保の中なら `End`
    /// - 後: `addr` を含む VirtualAlloc の領域かイメージの先頭と長さ。どの確保にも入らなければ `None` @test(sake::guests vprotimg::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: アドレスはゲストの値で、u32 の全ての値をとる
    #[flux_rs::sig(fn(&Self, &str, u32) -> Result<Option<(u32, u32)>, End>)]
    fn protectable_region(&self, api: &'static str, addr: u32) -> Result<Option<(u32, u32)>, End> {
        match self.allocation_of(addr) {
            None => Ok(None),
            Some((base, Allocation { len, protect: _, origin: Origin::Virtual | Origin::Image })) => Ok(Some((base, len))),
            Some((_, Allocation { origin: Origin::Stack | Origin::Heap | Origin::CreatedHeap | Origin::Environment | Origin::ThreadTls | Origin::Com | Origin::DibBits | Origin::Surface | Origin::ScriptTables | Origin::GlTexts | Origin::SoundBuffer | Origin::View(_), .. })) => {
                Err(End::Unsupported(Unsupported::Api { api, case: Kernel32Case::AddressInForeignAllocation.into() }))
            }
        }
    }

    /// 利用者の領域のうち、`len` バイトが入る最も低い空きを探す。
    ///
    /// # 契約
    /// - 拒む: アドレスが 32 ビットを超えれば内部の不変条件の違反。kome の失敗なら `End`
    /// - 後: 利用者の範囲で `len` バイトが入る、確保の粒度に揃った最も低い空き。無ければ `None`
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, u32) -> Result<Option<Va>, End>)]
    fn find_user(&self, env: &Env<'_>, len: u32) -> Result<Option<Va>, End> {
        let within = Va::new(USER_FIRST).range(u64::from(USER_SPAN)).ok_or(state("利用者の範囲"))?;
        let granule = PageSize::new(u64::from(GRANULE)).ok_or(state("確保の粒度"))?;
        let found = env.kernel.find_free(self.core.process, u64::from(len), granule, within)?;
        found.map(|addr| Va::from_kome(addr).ok_or(state("32 ビットに収まらないアドレス"))).transpose()
    }

    /// 利用者の領域のうち、`len` バイトが入る最も高い空きを探す (MEM_TOP_DOWN)。手数はマッピングの数に比例する。
    ///
    /// # 契約
    /// - 拒む: アドレスが 32 ビットを超えれば内部の不変条件の違反。kome の失敗なら `End`
    /// - 後: 利用者の範囲で `len` バイトが入る、確保の粒度に揃った最も高い空き。無ければ `None` @test(sake::guests valloctop::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, u32) -> Result<Option<Va>, End>)]
    fn find_user_top(&self, env: &Env<'_>, len: u32) -> Result<Option<Va>, End> {
        const USER_END: u32 = USER_FIRST.wrapping_add(USER_SPAN);
        let narrow = |addr: kome::GuestAddr| u32::try_from(addr.get()).map_err(|_| state("32 ビットに収まらないマッピング"));
        let mut highest = None;
        let mut at = USER_FIRST;
        while at < USER_END {
            let (gap_end, next) = match env.kernel.next_mapping(self.core.process, Va::new(at).kome())? {
                Some(mapping) => (narrow(mapping.range().start())?, narrow(mapping.range().last())?.saturating_add(1)),
                None => (USER_END, USER_END),
            };
            highest = top_of_gap(at, gap_end.min(USER_END), len).or(highest);
            at = next;
        }
        Ok(highest.map(Va::new))
    }

    /// 利用者の範囲に `len` の読み書きできる確保を取り、`origin` として記録する。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(Err(資源))` (何も記録しない)
    /// - 後: 利用者の範囲の最も低い空きに読み書きできる確保を置き、記録してその先頭を返す @test(sake::guests vquery::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env — 確定の途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, PageLen, Origin) -> Result<Result<Va, Resource>, End>)]
    pub(in crate::win) fn allocate(&mut self, env: &mut Env<'_>, len: PageLen, origin: Origin) -> Result<Result<Va, Resource>, End> {
        self.allocate_as(env, len, origin, PageProtect::ReadWrite)
    }

    /// [`Windows::allocate`] と同じ確保を、ページの権利 `protect` で取る。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(Err(資源))` (何も記録しない)
    /// - 後: 利用者の範囲の最も低い空きに権利 `protect` の確保を置き、記録してその先頭を返す
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env — 確定の途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, PageLen, Origin, PageProtect) -> Result<Result<Va, Resource>, End>)]
    pub(in crate::win) fn allocate_as(&mut self, env: &mut Env<'_>, len: PageLen, origin: Origin, protect: PageProtect) -> Result<Result<Va, Resource>, End> {
        let len = len.get();
        let Some(base) = self.find_user(env, len)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = env.commit(&RECORDING, self.core.process, base, len, protect.prot())? {
            return Ok(Err(resource));
        }
        self.kernel32.allocations.insert(base.get(), Allocation { len, protect: protect.value(), origin });
        Ok(Ok(base))
    }

    /// 利用者の範囲に、互換層が関数の表で作る DLL の頭のページ (0 で埋めた、読むだけの 1 ページのイメージ) を置き、記録する。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(Err(資源))` (何も記録しない)
    /// - 後: 利用者の範囲の最も低い空きに置いた頭のページの先頭 (VirtualQuery はイメージの頭と答える) @test(sake::guests vwalk::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env — 確定の途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env) -> Result<Result<Va, Resource>, End>)]
    pub(in crate::win) fn place_table_header(&mut self, env: &mut Env<'_>) -> Result<Result<Va, Resource>, End> {
        let Some(base) = self.find_user(env, PAGE)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = env.commit(&RECORDING, self.core.process, base, PAGE, Prot::READ)? {
            return Ok(Err(resource));
        }
        self.kernel32.allocations.insert(base.get(), Allocation { len: PAGE, protect: PAGE_EXECUTE_WRITECOPY, origin: Origin::Image });
        Ok(Ok(base))
    }

    /// 利用者の範囲に `len` バイト (ページの倍数) を予約し、先頭の `commit` バイト (ページの倍数、`len` 以下) を
    /// 読み書きできるように確定して、`origin` として記録する。
    ///
    /// # 契約
    /// - 前: `len` と `commit` はページの倍数で、`commit` は `len` 以下 @caller
    /// - 拒む: kome の失敗なら `End`。場所か資源が無ければ `Ok(Err(資源))` (何も記録しない)
    /// - 後: 利用者の範囲の最も低い空きを予約し、先頭の `commit` バイトを確定し、記録してその先頭を返す @test(sake::guests heapcommit::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env, self.kernel32 — 予約した後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, u32, Origin) -> Result<Result<Va, Resource>, End>)]
    pub(in crate::win) fn reserve_committing(&mut self, env: &mut Env<'_>, len: u32, commit: u32, origin: Origin) -> Result<Result<Va, Resource>, End> {
        let Some(base) = self.find_user(env, len)? else { return Ok(Err(Resource::Mappings)) };
        if let Err(resource) = env.reserve(&RECORDING, self.core.process, base, u64::from(len))? {
            return Ok(Err(resource));
        }
        self.kernel32.allocations.insert(base.get(), Allocation { len, protect: PageProtect::ReadWrite.value(), origin });
        if commit == 0 {
            return Ok(Ok(base));
        }
        match self.commit_pages(env, Pages { first: base.get(), end: base.get().wrapping_add(commit) }, Prot::READ_WRITE)? {
            Ok(()) => Ok(Ok(base)),
            Err(resource) => {
                self.release(env, base)?;
                Ok(Err(resource))
            }
        }
    }

    /// [`Windows::reserve_committing`] で予約した中の `[first, first + len)` (ページの倍数) を読み書きできるように確定する。
    ///
    /// # 契約
    /// - 前: 範囲は予約した確保の中の、まだ確定していないページ @caller
    /// - 拒む: 並びを読めない、または戻せなければ `End`。資源が足りなければ `Ok(Err(資源))` (確定しない)
    /// - 後: 範囲を確定して読み書きできるようにする @test(sake::guests heapcommit::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 確定したページを戻す途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, u32, u32) -> Result<Result<(), Resource>, End>)]
    pub(in crate::win) fn commit_reserved(&self, env: &mut Env<'_>, first: u32, len: u32) -> Result<Result<(), Resource>, End> {
        let end = first.checked_add(len).ok_or(state("確定の範囲の終わり"))?;
        self.commit_pages(env, Pages { first, end }, Prot::READ_WRITE)
    }

    /// [`Windows::allocate`] で取った確保を外し、記録を消す。
    ///
    /// # 契約
    /// - 拒む: 記録の無い先頭、または外せなければ `End`
    /// - 後: 記録を消し、プロセスが生きていればマッピングを外す
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env, self.kernel32 — 記録を消した後で外せずに止まる
    pub(in crate::win) fn release(&mut self, env: &mut Env<'_>, base: Va) -> Result<(), End> {
        let allocation = self.kernel32.allocations.remove(&base.get()).ok_or(state("記録の無い確保を外す"))?;
        self.kernel32.page_marks.forget(Pages { first: base.get(), end: base.get().saturating_add(allocation.len) });
        self.unmap(env, base, allocation.len)
    }

    /// プロセスとスレッドの環境のための一ページを確保する。
    ///
    /// # 契約
    /// - 拒む: `system_block` の拒むもの
    /// - 後: システムの範囲の読み書きできる一ページ。場所が無ければその資源
    /// - 変える: env
    /// - 失敗: 変えうる env — 確保の途中で止まる
    pub(in crate::win) fn system_page(&self, env: &mut Env<'_>) -> Result<Result<Va, Resource>, End> {
        self.system_block(env, PAGE)
    }

    /// システムの範囲に `len` バイト (ページの倍数) の読み書きできる領域を取る。
    ///
    /// # 契約
    /// - 拒む: アドレスが 32 ビットを超えれば内部の不変条件の違反。kome の失敗なら `End`
    /// - 後: システムの範囲の最も低い空きに `len` バイトの読み書きできる領域を置く。場所が無ければ `Mappings`
    /// - 変える: env
    /// - 失敗: 変えうる env — 確保の途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, u32) -> Result<Result<Va, Resource>, End>)]
    pub(in crate::win) fn system_block(&self, env: &mut Env<'_>, len: u32) -> Result<Result<Va, Resource>, End> {
        let within = Va::new(SYSTEM_FIRST).range(u64::from(SYSTEM_SPAN)).ok_or(state("環境の範囲"))?;
        let page = PageSize::new(u64::from(PAGE)).ok_or(state("ページの大きさ"))?;
        let Some(addr) = env.kernel.find_free(self.core.process, u64::from(len), page, within)? else {
            return Ok(Err(Resource::Mappings));
        };
        let addr = Va::from_kome(addr).ok_or(state("32 ビットに収まらないアドレス"))?;
        Ok(env.commit(&RECORDING, self.core.process, addr, len, Prot::READ_WRITE)?.map(|()| addr))
    }

    /// [`Windows::system_page`] で取ったシステムの範囲のページを外す。
    ///
    /// # 契約
    /// - 拒む: システムの範囲の外なら内部の不変条件の違反 (利用者の範囲は記録とともに [`Windows::release`] で外す)。kome の失敗なら `End`
    /// - 後: プロセスが生きていればそのページを外す @test(sake::guests threadexit::the_default_host_matches_windows)
    /// - 変える: env
    /// - 失敗: 変えうる env — 外す途中で止まる
    pub(in crate::win) fn release_system_page(&self, env: &mut Env<'_>, base: Va) -> Result<(), End> {
        if !(SYSTEM_FIRST..=SYSTEM_LAST).contains(&base.get()) {
            return Err(state("システムの範囲の外のページを記録なしに外す"));
        }
        self.unmap(env, base, PAGE)
    }

    /// マッピングを外す。プロセスが終了処理に入っていれば、kome が既に外している。
    ///
    /// # 契約
    /// - 拒む: kome の失敗なら `End`
    /// - 後: プロセスが生きていればマッピングを外す (終了処理に入っていれば kome が外している)
    /// - 変える: env
    /// - 失敗: 変えうる env — 外す途中で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &mut Env, Va, u32) -> Result<(), End>)]
    fn unmap(&self, env: &mut Env<'_>, base: Va, len: u32) -> Result<(), End> {
        if env.kernel.process_phase(self.core.process) == Ok(ProcessPhase::Alive)
            && let Some(range) = base.range(u64::from(len))
        {
            env.unmap(&RECORDING, self.core.process, range)?;
        }
        Ok(())
    }

    /// イメージを置き ([`crate::load::place`])、確保として記録する。
    ///
    /// # 契約
    /// - 前: `image` は読んだ PE のイメージ @caller
    /// - 拒む: `load::place` の拒むもの、長さ 0 のイメージなら `End`
    /// - 後: イメージを置いて確保として記録し、置いた結果を返す @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::dll dll::the_default_host_matches_windows)
    /// - 変える: env, self
    /// - 失敗: 変えうる env, self — 置く途中で止まりうる。止めた実行は再開しない @test(any_damaged_library_keeps_the_runtime_whole)
    ///
    /// 篩型で絞らない: 整数を受け取らない (イメージはファイルのまま)
    #[flux_rs::spec(fn(&mut Self, &mut Env, Image<A>, fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<Placed, End>)]
    pub(in crate::win) fn place_image<A: Width>(&mut self, env: &mut Env<'_>, image: Image<A>, bind: fn(&mut Windows, &Import) -> Result<u32, End>) -> Result<Placed, End> {
        let size = image.size();
        let process = self.core.process;
        let placed = crate::load::place(env, &RECORDING, process, image, |import| bind(self, import))?;
        self.record_image(&placed, size)?;
        Ok(placed)
    }

    /// 置いたイメージを確保として記録する (確保の時の権限は PAGE_EXECUTE_WRITECOPY)。置くときに書き換えた
    /// 書き込めるページも覚える。
    ///
    /// # 契約
    /// - 前: `placed` は `load::place` が `len` バイトのイメージを置いた結果 @caller
    /// - 拒む: 長さ 0 なら `End`
    /// - 後: イメージを確保として記録し、書き換えたページを覚える @test(sake::guests vquery::the_default_host_matches_windows)
    /// - 変える: self.kernel32, self.core
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &Placed, u32) -> Result<(), End>)]
    fn record_image(&mut self, placed: &Placed, len: u32) -> Result<(), End> {
        let len = align_up(len, PAGE).filter(|len| *len != 0).ok_or(state("長さ 0 のイメージ"))?;
        self.kernel32.allocations.insert(placed.base.get(), Allocation { len, protect: PAGE_EXECUTE_WRITECOPY, origin: Origin::Image });
        self.core.patched_pages.extend(placed.patched.iter().copied());
        Ok(())
    }

    /// `VirtualQuery`。`addr` のページから、状態と権限が同じページの並びを答える。
    ///
    /// # 契約
    /// - 拒む: Windows と形の違う確保 (DirectDraw の面の画素)、DYNAMIC_BASE の印の無いイメージを動かして書き換えた書き込めるページ、
    ///   または並びを読めなければ `End`
    /// - 後: 0x7FFF_1000 から 0xFFFE_FFFF は WOW64 の上の半分の予約 (確保の先頭 0x7FFF_0000)。利用者の範囲の外の他は INVALID_PARAMETER。確保の中なら、そのページからの状態 (確定・予約) と
    ///   権限が同じ並び。互換層の入口・スレッドとプロセスの環境・共有のページは [`fixed`] の答え。どの確保にも無ければ、次のマッピングまでの空き (MEM_FREE、PAGE_NOACCESS) @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests vwalk::the_default_host_matches_windows)
    /// - 失敗: 何も変えない @test(sake::guests vquery::any_working_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, u32) -> Result<Result<BasicInfo, WinError>, End>)]
    pub fn virtual_query(&self, env: &Env<'_>, addr: u32) -> Result<Result<BasicInfo, WinError>, End> {
        let unsupported = |case: Kernel32Case| End::Unsupported(Unsupported::Api { api: API_QUERY, case: case.into() });
        let page = align_down(addr, PAGE);
        if (HIGH_FIRST..HIGH_END).contains(&addr) {
            let protect = PageProtect::ReadOnly.value();
            return Ok(Ok(BasicInfo { base: page, allocation: HIGH_RESERVE, allocation_protect: protect, size: HIGH_END.wrapping_sub(page), state: MEM_RESERVE, protect: 0, kind: MEM_PRIVATE }));
        }
        if addr > USER_LIMIT {
            return Ok(Err(WinError::INVALID_PARAMETER));
        }
        if let Some(area) = Fixed::at(addr) {
            return self.fixed_query(env, page, area).map(Ok);
        }
        let Some((allocation_base, allocation)) = self.allocation_of(addr) else {
            let fixed = next_fixed(page);
            // 利用者の範囲より上の、決まった範囲の間には何も置かない (共有のページから上は予約で塞いである)。
            if page > USER_LAST {
                return Ok(Ok(free(page, fixed)));
            }
            // sake は 64 KiB より下を予約で塞ぐ。Windows ではそこも空きで、空きは上の最初の確保まで続く
            // (guest/vquery.golden の free.zero)。
            let next = env.kernel.next_mapping(self.core.process, Va::new(page.max(USER_FIRST)).kome())?;
            let start = next.map(|mapping| u32::try_from(mapping.range().start().get())).transpose().map_err(|_| state("32 ビットに収まらないマッピング"))?;
            let end = start.map_or(fixed, |start| start.min(fixed));
            if end <= page {
                return Err(state("利用者の範囲に記録の無いマッピングがある"));
            }
            return Ok(Ok(free(page, end)));
        };
        let kind = match allocation.origin.query_type() {
            Shape::Same(kind) => kind,
            Shape::Unsupported(case) => return Err(unsupported(case)),
        };
        let end = allocation_base.checked_add(allocation.len).ok_or(state("確保の終わり"))?;
        let (state_of, size) = self.same_run(env, Pages { first: page, end })?;
        let next = page.wrapping_add(size);
        if allocation.origin == Origin::Image && self.core.patched_pages.range(page..next).next().is_some() {
            // DYNAMIC_BASE の印の無いイメージを動かしたときの、書き換えた書き込めるページを Windows がどう答えるかは測っていない
            // (印のあるイメージは書くまでの写しのまま。guest/vwalk.golden の moved。import の表へ書いたページは書いたページと同じ
            // PAGE_READWRITE。guest/imgiat.golden)。
            return Err(unsupported(Kernel32Case::RelocatedWritablePage));
        }
        let (mem_state, protect) = match state_of {
            None => (MEM_RESERVE, 0),
            Some(protect) => (MEM_COMMIT, protect),
        };
        Ok(Ok(BasicInfo { base: page, allocation: allocation_base, allocation_protect: allocation.protect, size, state: mem_state, protect, kind }))
    }

    /// `pages` の先頭から、状態 (確定・予約) と見え方が先頭と同じページの並び。違うページに着いたら
    /// その先のマッピングは読まない (`VirtualQuery` は確保の終わりまで並びを集めない)。
    ///
    /// # 契約
    /// - 拒む: 先頭か並びの中に穴がある、またはマッピングが 32 ビットに収まらなければ `End`
    /// - 後: 先頭のページの状態 (確定ならその `PAGE_*`) と、同じ状態と見え方が続くバイト数 @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests imgwrite::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, Pages) -> Result<(Option<u32>, u32), End>)]
    fn same_run(&self, env: &Env<'_>, pages: Pages) -> Result<(Option<u32>, u32), End> {
        let (head, mut at) = self.mapping_run(env, pages.first, pages.end)?;
        while at < pages.end {
            let (committed, next) = self.mapping_run(env, at, pages.end)?;
            if committed != head {
                break;
            }
            at = next;
        }
        Ok((head, at.wrapping_sub(pages.first)))
    }

    /// `at` からのマッピングの状態と、同じ見え方の終わり (`end` で切る)。書くまでの写しのページと
    /// そうでないページは、同じマッピングの中でも分ける。
    ///
    /// # 契約
    /// - 拒む: `at` にマッピングが無い、またはマッピングが 32 ビットに収まらなければ `End`
    /// - 後: 確定していればその見え方の `PAGE_*` (予約だけなら `None`) と、マッピングの終わり・写しかどうかの変わり目・実行だけの印の変わり目・`end` の最も小さいもの @test(sake::guests imgwrite::the_default_host_matches_windows)
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, u32, u32) -> Result<(Option<u32>, u32), End>)]
    fn mapping_run(&self, env: &Env<'_>, at: u32, end: u32) -> Result<(Option<u32>, u32), End> {
        match self.mapping_span(env, at, end)? {
            (None, until) => Ok((None, until)),
            (Some(prot), until) => {
                let (copy, split) = env.copies().unwritten_run(self.core.process, at, until);
                let shown = shown_protect(Shown { prot, copy })?;
                let (execute, marked) = self.kernel32.page_marks.execute_run(at, split);
                let guard = shown & PAGE_GUARD;
                Ok((Some(if execute { PageProtect::Execute.value() | guard } else { shown }), marked))
            }
        }
    }

    /// `at` のマッピングの権限 (予約だけなら `None`) と、その終わり (`end` で切る)。
    ///
    /// # 契約
    /// - 拒む: `at` にマッピングが無い、またはマッピングが 32 ビットに収まらなければ `End`
    /// - 後: 確定していればその kome の権限 (予約だけなら `None`) と、マッピングの終わりと `end` の小さい方
    /// - 失敗: 何も変えない
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, &Env, u32, u32) -> Result<(Option<Prot>, u32), End>)]
    fn mapping_span(&self, env: &Env<'_>, at: u32, end: u32) -> Result<(Option<Prot>, u32), End> {
        let mapping = env.kernel.mapping_at(self.core.process, Va::new(at).kome())?.ok_or(state("領域の中に穴がある"))?;
        let last = u32::try_from(mapping.range().last().get()).map_err(|_| state("32 ビットに収まらないマッピング"))?;
        let committed = match mapping.source() {
            MapSource::Reserved => None,
            MapSource::Backing { .. } => Some(mapping.prot()),
        };
        Ok((committed, last.saturating_add(1).min(end)))
    }

    /// `pages` の中の、確定したページと予約だけのページの並び。
    ///
    /// # 契約
    /// - 拒む: 領域の中に穴がある、またはマッピングが 32 ビットに収まらなければ `End`
    /// - 後: `pages` の中の、確定したページ (その権限) と予約だけのページの並び
    /// - 失敗: 何も変えない
    fn runs(&self, env: &Env<'_>, pages: Pages) -> Result<Vec<(Pages, Option<Prot>)>, End> {
        let mut runs = Vec::new();
        let mut at = pages.first;
        while at < pages.end {
            let (committed, end) = self.mapping_span(env, at, pages.end)?;
            runs.push((Pages { first: at, end }, committed));
            at = end;
        }
        Ok(runs)
    }

    /// `pages` を確定し、`prot` にする。確定済みのページは内容を保ったまま権限だけ変える。
    /// 失敗したとき (資源の上限) は、このときに確定したページを予約へ戻す。
    ///
    /// # 契約
    /// - 前: `pages` は予約した領域の中 @caller
    /// - 拒む: 並びを読めない、または戻せなければ `End`。資源が足りなければ、このときに確定したページを予約へ戻して `Ok(Err(資源))`
    /// - 後: `pages` を確定して `prot` にする。確定済みのページは内容を保ったまま権限だけ変える
    /// - 変える: env
    /// - 失敗: 変えうる env — 確定したページを戻す途中で止まる
    fn commit_pages(&self, env: &mut Env<'_>, pages: Pages, prot: Prot) -> Result<Result<(), kome::Resource>, End> {
        let runs = self.runs(env, pages)?;
        let mut done: Vec<Pages> = Vec::new();
        for (run, committed) in runs {
            let range = Va::new(run.first).range(u64::from(run.len())).ok_or(state("長さ 0 の並び"))?;
            let outcome = match committed {
                Some(current) if current == prot => Ok(()),
                Some(_) => or_limit(env.protect(self.core.process, range, prot))?.map(|_| ()),
                None => {
                    env.unmap(&RECORDING, self.core.process, range)?;
                    match env.commit(&RECORDING, self.core.process, Va::new(run.first), run.len(), prot)? {
                        Ok(()) => {
                            done.push(run);
                            Ok(())
                        }
                        Err(resource) => {
                            env.reserve(&RECORDING, self.core.process, Va::new(run.first), u64::from(run.len()))?.map_err(End::Limit)?;
                            Err(resource)
                        }
                    }
                }
            };
            if let Err(resource) = outcome {
                for undo in done {
                    self.decommit_run(env, undo)?;
                }
                return Ok(Err(resource));
            }
        }
        Ok(Ok(()))
    }

    /// 確定したページを予約だけへ戻す。
    ///
    /// # 契約
    /// - 前: `run` は確定したページの並び @caller
    /// - 拒む: 外せない、または予約へ戻せなければ `End`
    /// - 後: 確定したページを予約だけへ戻す
    /// - 変える: env
    /// - 失敗: 変えうる env — 外した後で予約へ戻せずに止まる
    fn decommit_run(&self, env: &mut Env<'_>, run: Pages) -> Result<(), End> {
        let range = Va::new(run.first).range(u64::from(run.len())).ok_or(state("長さ 0 の並び"))?;
        env.unmap(&RECORDING, self.core.process, range)?;
        // 外した直後の同じ範囲なので、マッピングの数は増えない。
        env.reserve(&RECORDING, self.core.process, Va::new(run.first), u64::from(run.len()))?.map_err(End::Limit)
    }

    /// `VirtualAlloc`。成功すれば領域の中のアドレスを、失敗すれば `Err(エラー)` を返す。
    ///
    /// # 契約
    /// - 拒む: 扱わない種類か権限か範囲なら `End`
    /// - 後: 無効な種類・権限・大きさは INVALID_PARAMETER。新しい領域なら予約して (求めれば確定して) その先頭 (場所を任され MEM_TOP_DOWN なら最も高い空き)。予約した領域の中の確定ならそのページを確定してその先頭。範囲が違えば INVALID_ADDRESS、資源が足りなければ NOT_ENOUGH_MEMORY @test(sake::headless the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env, self.kernel32 — 予約した後や確定を戻す途中で止まる @test(any_calls_keep_the_runtime_whole)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, u32, u32, u32) -> Result<Result<u32, WinError>, End>)]
    pub fn virtual_alloc(
        &mut self,
        env: &mut Env<'_>,
        addr: u32,
        size: u32,
        kind: u32,
        protect_value: u32,
    ) -> Result<Result<u32, WinError>, End> {
        let unsupported = |case: Kernel32Case| End::Unsupported(Unsupported::Api { api: API_ALLOC, case: case.into() });
        let (kind, side) = match alloc_kind(kind) {
            Kind::Valid(kind, side) => (kind, side),
            Kind::Invalid => return Ok(Err(WinError::INVALID_PARAMETER)),
            Kind::Unsupported(case) => return Err(unsupported(case)),
        };
        if kind == AllocKind::Commit && addr != 0 && let Some(found) = self.view_at(addr) {
            return self.commit_view(env, found, addr, size, protect_value);
        }
        let page_protect = match protect(protect_value) {
            Protect::Valid(page_protect) => page_protect,
            Protect::Invalid | Protect::WriteCopy(_) => return Ok(Err(WinError::INVALID_PARAMETER)),
            Protect::Unsupported(case) => return Err(unsupported(case)),
        };
        // 初めの 64 KiB の中の番地は、種類によらず拒む (guest/othermem.golden の alloc committed の low)。
        if size == 0 || (1..USER_FIRST).contains(&addr) {
            return Ok(Err(WinError::INVALID_PARAMETER));
        }
        match (kind, addr) {
            (AllocKind::Commit, 0) | (AllocKind::Reserve | AllocKind::ReserveCommit, _) => {
                self.reserve_region(env, addr, size, page_protect, kind != AllocKind::Reserve, side)
            }
            (AllocKind::Commit, _) => {
                let Some(pages) = Pages::covering(addr, size) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
                let Some((base, len)) = self.region_of(API_ALLOC, pages.first)? else { return Ok(Err(WinError::INVALID_ADDRESS)) };
                if !pages.within(base, len) {
                    return Ok(Err(WinError::INVALID_ADDRESS));
                }
                if self.commit_pages(env, pages, page_protect.prot())?.is_err() {
                    return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
                }
                self.kernel32.page_marks.changed(pages, page_protect.prot(), page_protect.page == PageProtect::Execute);
                Ok(Ok(pages.first))
            }
        }
    }


    /// `VirtualProtect`。成功すれば、変える前の先頭のページの権限 (`PAGE_*`)。
    ///
    /// # 契約
    /// - 拒む: 扱わない権限か確保 (イメージでない確保への書くまでの写しの指定を含む) なら `End`
    /// - 後: 無効な権限か大きさ 0 は INVALID_PARAMETER。範囲の全てのページが VirtualAlloc の領域かイメージの中で確定していれば権限を変えて、先頭のページの前の見え方 (イメージのまだ書いていないページで書ける権限なら PAGE_WRITECOPY・PAGE_EXECUTE_WRITECOPY)。イメージへの PAGE_WRITECOPY・PAGE_EXECUTE_WRITECOPY は書いた後の権限で置き、まだ書いていないページは写しのまま。違えば INVALID_ADDRESS。写像の見え方の中は [`Windows::protect_view`] の答え。失敗には受け取り先へ書く値 (無効な指定は 0、確定していないページは PAGE_NOACCESS) を添える @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests vprotimg::the_default_host_matches_windows) @test(sake::guests filemap::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env — 権限を変える途中で止まる @test(sake::guests vquery::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, u32, u32) -> Result<Result<u32, (WinError, u32)>, End>)]
    pub fn virtual_protect(&mut self, env: &mut Env<'_>, addr: u32, size: u32, protect_value: u32) -> Result<Result<u32, (WinError, u32)>, End> {
        if let Some(found) = self.view_at(addr) {
            return self.protect_view(env, found, addr, size, protect_value);
        }
        // 実機は失敗でも受け取り先へ書く: 無効な指定は 0、確定していないページは PAGE_NOACCESS (guest/vquery.golden の protect.*)。
        Ok(self.protect_private(env, addr, size, protect_value)?.map_err(|error| (error, match error { WinError::INVALID_ADDRESS => PageProtect::NoAccess.value(), _ => 0 })))
    }

    /// 見え方でない確保の `VirtualProtect`。成功すれば、変える前の先頭のページの権限 (`PAGE_*`)。
    ///
    /// # 契約
    /// - 拒む: 扱わない権限か確保 (イメージでない確保への書くまでの写しの指定を含む) なら `End`
    /// - 後: [`Windows::virtual_protect`] の、見え方でない確保の答え @test(sake::guests vquery::the_default_host_matches_windows) @test(sake::guests vprotimg::the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env — 権限を変える途中で止まる @test(sake::guests vquery::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, u32, u32) -> Result<Result<u32, WinError>, End>)]
    fn protect_private(&mut self, env: &mut Env<'_>, addr: u32, size: u32, protect_value: u32) -> Result<Result<u32, WinError>, End> {
        const API: &str = "VirtualProtect";
        let image = self.allocation_of(addr).is_some_and(|(_, allocation)| allocation.origin == Origin::Image);
        let page_protect = match protect(protect_value) {
            Protect::Valid(page_protect) => page_protect,
            // イメージのページの書くまでの写しの指定は、書いた後の権限で置き、まだ書いていないページは写しのまま
            // 見せる (guest/vprotimg.golden の data.writecopy・data.after_write・text.exec_writecopy)。
            Protect::WriteCopy(written) if image && !written.guard => written,
            Protect::WriteCopy(_) if image => return Err(End::Unsupported(Unsupported::Api { api: API, case: Kernel32Case::PageWriteCopy.into() })),
            // 自分だけのメモリには付かない (guest/othermem.golden の page protection=0x00000008・0x00000080)。
            Protect::Invalid | Protect::WriteCopy(_) => return Ok(Err(WinError::INVALID_PARAMETER)),
            Protect::Unsupported(case) => return Err(End::Unsupported(Unsupported::Api { api: API, case: case.into() })),
        };
        if size == 0 {
            return Ok(Err(WinError::INVALID_PARAMETER));
        }
        let Some(pages) = Pages::covering(addr, size) else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        let Some((base, len)) = self.protectable_region(API, pages.first)? else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        if !pages.within(base, len) {
            return Ok(Err(WinError::INVALID_ADDRESS));
        }
        let runs = self.runs(env, pages)?;
        if runs.iter().any(|(_, committed)| committed.is_none()) {
            return Ok(Err(WinError::INVALID_ADDRESS));
        }
        // 前の権限は先頭のページの見え方 (書くまでの写しなら PAGE_WRITECOPY・PAGE_EXECUTE_WRITECOPY)。
        let (Some(old), _) = self.mapping_run(env, pages.first, pages.end)? else { return Ok(Err(WinError::INVALID_ADDRESS)) };
        for (run, committed) in runs {
            let Some(current) = committed else { return Ok(Err(WinError::INVALID_ADDRESS)) };
            if current != page_protect.prot() {
                let range = Va::new(run.first).range(u64::from(run.len())).ok_or(state("長さ 0 の並び"))?;
                or_limit(env.protect(self.core.process, range, page_protect.prot()))?.map_err(End::Limit).map(|_| ())?;
            }
        }
        self.kernel32.page_marks.changed(pages, page_protect.prot(), page_protect.page == PageProtect::Execute);
        Ok(Ok(old))
    }

    /// 新しい領域を予約する。`commit` なら全体を確定する。
    ///
    /// # 契約
    /// - 拒む: 利用者の範囲の外のアドレス、または予約や確定を戻せなければ `End`
    /// - 後: アドレスが 0 なら `side` の端に最も近い空きに、そうでなければ粒度の境から予約して覚え、`commit` なら全体を確定する。空きが無い・資源が足りなければ NOT_ENOUGH_MEMORY (予約も戻す)、重なれば INVALID_ADDRESS
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env, self.kernel32 — 予約した後で止まる
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, u32, Protection, bool, Side) -> Result<Result<u32, WinError>, End>)]
    fn reserve_region(&mut self, env: &mut Env<'_>, addr: u32, size: u32, page_protect: Protection, commit: bool, side: Side) -> Result<Result<u32, WinError>, End> {
        let (base, len) = if addr == 0 {
            let Some(len) = align_up(size, PAGE) else { return Ok(Err(WinError::NOT_ENOUGH_MEMORY)) };
            let found = match side {
                Side::Low => self.find_user(env, len)?,
                Side::High => self.find_user_top(env, len)?,
            };
            match found {
                Some(base) => (base.get(), len),
                None => return Ok(Err(WinError::NOT_ENOUGH_MEMORY)),
            }
        } else {
            let base = align_down(addr, GRANULE);
            let Some(end) = addr.checked_add(size).and_then(|end| align_up(end, PAGE)) else {
                return Ok(Err(WinError::INVALID_ADDRESS));
            };
            if end.wrapping_sub(1) > USER_LAST {
                return Err(End::Unsupported(Unsupported::Api { api: API_ALLOC, case: Kernel32Case::AddressOutsideUserRange.into() }));
            }
            let len = end.wrapping_sub(base);
            let range = Va::new(base).range(u64::from(len)).ok_or(state("長さ 0 の領域"))?;
            let occupied = env
                .kernel
                .next_mapping(self.core.process, range.start())?
                .is_some_and(|mapping| mapping.range().overlaps(range));
            if occupied {
                return Ok(Err(WinError::INVALID_ADDRESS));
            }
            (base, len)
        };
        if env.reserve(&RECORDING, self.core.process, Va::new(base), u64::from(len))?.is_err() {
            return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
        }
        self.kernel32.allocations.insert(base, Allocation { len, protect: page_protect.value(), origin: Origin::Virtual });
        if commit {
            let pages = Pages { first: base, end: base.wrapping_add(len) };
            if self.commit_pages(env, pages, page_protect.prot())?.is_err() {
                self.release(env, Va::new(base))?;
                return Ok(Err(WinError::NOT_ENOUGH_MEMORY));
            }
            self.kernel32.page_marks.changed(pages, page_protect.prot(), page_protect.page == PageProtect::Execute);
        }
        Ok(Ok(base))
    }

    /// `VirtualFree`。
    ///
    /// # 契約
    /// - 拒む: 領域の途中からの長さ 0 の MEM_DECOMMIT、または外せなければ `End`
    /// - 後: MEM_RELEASE は領域の先頭で長さ 0 なら領域を全て外す。MEM_DECOMMIT は領域の中の確定したページを予約へ戻す。違えば INVALID_PARAMETER か INVALID_ADDRESS @test(sake::headless the_default_host_matches_windows)
    /// - 変える: env, self.kernel32
    /// - 失敗: 変えうる env, self.kernel32 — 覚えを消した後や戻す途中で止まる @test(any_calls_keep_the_runtime_whole)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&mut Self, &mut Env, u32, u32, u32) -> Result<Result<(), WinError>, End>)]
    pub fn virtual_free(&mut self, env: &mut Env<'_>, addr: u32, size: u32, kind: u32) -> Result<Result<(), WinError>, End> {
        match kind {
            MEM_RELEASE => {
                if size != 0 {
                    return Ok(Err(WinError::INVALID_PARAMETER));
                }
                match self.kernel32.allocations.get(&addr) {
                    None => Ok(Err(WinError::INVALID_ADDRESS)),
                    Some(Allocation { origin: Origin::Virtual, .. }) => {
                        self.release(env, Va::new(addr))?;
                        Ok(Ok(()))
                    }
                    Some(&Allocation { origin: Origin::View(view), .. }) => Ok(Err(self.free_view(addr, view, addr, true)?)),
                    Some(Allocation { origin: Origin::Image | Origin::Stack | Origin::Heap | Origin::CreatedHeap | Origin::Environment | Origin::ThreadTls | Origin::Com | Origin::DibBits | Origin::Surface | Origin::ScriptTables | Origin::GlTexts | Origin::SoundBuffer, .. }) => {
                        Err(End::Unsupported(Unsupported::Api { api: API_FREE, case: Kernel32Case::FreeForeignAllocation.into() }))
                    }
                }
            }
            MEM_DECOMMIT => {
                if let Some((base, _, view)) = self.view_at(addr) {
                    return Ok(Err(self.free_view(base, view, addr, false)?));
                }
                let Some((base, len)) = self.region_of(API_FREE, addr)? else { return Ok(Err(WinError::INVALID_ADDRESS)) };
                let pages = if size == 0 {
                    if addr != base {
                        return Err(End::Unsupported(Unsupported::Api {
                            api: API_FREE,
                            case: Kernel32Case::PartialDecommitZero.into(),
                        }));
                    }
                    Pages { first: base, end: base.wrapping_add(len) }
                } else {
                    match Pages::covering(addr, size) {
                        Some(pages) if pages.within(base, len) => pages,
                        Some(_) | None => return Ok(Err(WinError::INVALID_ADDRESS)),
                    }
                };
                for (run, committed) in self.runs(env, pages)? {
                    if committed.is_some() {
                        self.decommit_run(env, run)?;
                    }
                }
                self.kernel32.page_marks.forget(pages);
                Ok(Ok(()))
            }
            _ => Ok(Err(WinError::INVALID_PARAMETER)),
        }
    }
}

/// `page` から `end` までの空き。
///
/// # 契約
/// - 前: `page < end` @caller
/// - 後: MEM_FREE、PAGE_NOACCESS、確保の無い答え
///
/// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
#[flux_rs::spec(fn(u32, u32) -> BasicInfo)]
const fn free(page: u32, end: u32) -> BasicInfo {
    BasicInfo { base: page, allocation: 0, allocation_protect: 0, size: end.wrapping_sub(page), state: MEM_FREE, protect: PageProtect::NoAccess.value(), kind: 0 }
}

#[cfg(kani)]
mod proofs;
pub(in crate::win) mod pagemarks;
pub(in crate::win) mod look;
mod fixed;
use self::fixed::{Fixed, next_fixed};
mod view;
pub use self::view::View;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_protect_value_has_one_meaning() {
        let valid = [(0x01, PageProtect::NoAccess), (0x02, PageProtect::ReadOnly), (0x04, PageProtect::ReadWrite), (0x10, PageProtect::Execute), (0x20, PageProtect::ExecuteRead), (0x40, PageProtect::ExecuteReadWrite)];
        for value in 0..0x800u32 {
            let guard = value & PAGE_GUARD != 0;
            let page = valid.iter().find(|(raw, _)| *raw == value & !PAGE_GUARD).map(|(_, page)| *page);
            let expected = page.filter(|page| !guard || *page != PageProtect::NoAccess).map(|page| Protection { page, guard });
            match protect(value) {
                Protect::Valid(protection) => {
                    assert_eq!(Some(protection), expected, "{value:#x}");
                    assert_eq!(protection.value(), value, "{value:#x}");
                    let page = if protection.page == PageProtect::Execute { PageProtect::ExecuteRead } else { protection.page };
                    assert_eq!(Protection::from_prot(protection.prot()), Some(Protection { page, guard }), "{value:#x}");
                    assert_eq!(PageProtect::from_prot(protection.page.prot()), Some(page), "{value:#x}");
                }
                Protect::Invalid => assert!(expected.is_none() && (value & 0x600 == 0 || guard && value & PAGE_NOCACHE != 0) && ![0x08, 0x80].contains(&(value & !PAGE_GUARD)), "{value:#x}"),
                Protect::WriteCopy(written) => {
                    let page = if value & 0x08 != 0 { PageProtect::ReadWrite } else { PageProtect::ExecuteReadWrite };
                    assert!([0x08, 0x80].contains(&(value & !PAGE_GUARD)) && written == Protection { page, guard }, "{value:#x}");
                }
                Protect::Unsupported(_) => assert!(expected.is_none() && !(guard && value & PAGE_NOCACHE != 0), "{value:#x}"),
            }
        }
        assert_eq!(Protection::plain(PageProtect::ReadWrite).value(), 0x04);
        assert_eq!(Protection::from_prot(Prot::NONE.guarded()), None);
    }

    #[test]
    fn alloc_kinds_accept_only_reserve_and_commit() {
        assert_eq!(alloc_kind(MEM_RESERVE), Kind::Valid(AllocKind::Reserve, Side::Low));
        assert_eq!(alloc_kind(MEM_COMMIT), Kind::Valid(AllocKind::Commit, Side::Low));
        assert_eq!(alloc_kind(MEM_COMMIT | MEM_RESERVE), Kind::Valid(AllocKind::ReserveCommit, Side::Low));
        assert_eq!(alloc_kind(0), Kind::Invalid);
        assert_eq!(alloc_kind(MEM_RELEASE), Kind::Invalid);
        assert_eq!(alloc_kind(MEM_COMMIT | MEM_TOP_DOWN), Kind::Valid(AllocKind::Commit, Side::High));
        assert_eq!(alloc_kind(MEM_TOP_DOWN), Kind::Invalid);
        assert!(matches!(alloc_kind(MEM_RESERVE | MEM_WRITE_WATCH), Kind::Unsupported(_)));
    }

    /// 入口の範囲は両端を含み、隣の番地は含まない。
    #[test]
    fn the_entries_are_found_at_both_ends() {
        let at = |addr: u32| super::is_gate(kome::GuestAddr::new(u64::from(addr)));
        assert_eq!([at(super::GATE_FIRST), at(super::GATE_LAST)], [true, true]);
        assert_eq!([at(super::USER_LAST), at(super::GATE_LAST + 1)], [false, false]);
    }

    /// 両端を含むので、一点の範囲は 1 バイト、ゲートの範囲は 64 KiB、利用者の範囲は 2 GiB から下の 64 KiB と
    /// ゲートから上の 1 MiB を引いた大きさ、システムの範囲は 256 KiB。
    #[test]
    fn spans_count_both_ends() {
        assert_eq!(span(5, 5), 1);
        assert_eq!(span(0, u32::MAX - 1), u32::MAX);
        assert_eq!(USER_SPAN, 0x7FEF_0000);
        assert_eq!(SYSTEM_SPAN, 0x4_0000);
    }

    #[test]
    fn pages_cover_partial_pages_on_both_ends() {
        assert_eq!(Pages::covering(0x1_0FFF, 2), Some(Pages { first: 0x1_0000, end: 0x1_2000 }));
        assert_eq!(Pages::covering(0xFFFF_F000, 0x1000), None);
        assert!(Pages { first: 0x1_0000, end: 0x1_2000 }.within(0x1_0000, 0x2000));
        assert!(!Pages { first: 0x1_0000, end: 0x1_3000 }.within(0x1_0000, 0x2000));
    }
}
