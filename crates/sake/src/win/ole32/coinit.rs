//! COM の初期化 (ole32 の `CoInitialize`・`CoInitializeEx`・`CoUninitialize`、combase の `RoInitialize`・`RoUninitialize`) と GUID の生成 (`CoCreateGuid`)。
//!
//! 全て Windows 実機 (guest/coinit.golden) で測った。スレッドごとに初期化の回数を数える。
//! - CoInitialize(NULL): 初めて (回数 0) なら S_OK で最後のエラーを 0 にする。二度目からは S_FALSE で最後のエラーを変えない。
//! - 予約の引数が NULL でなければ E_INVALIDARG で最後のエラーを 0 にする (初期化した後で測った)。
//! - CoUninitialize: 最後の一回 (回数 1 → 0) は最後のエラーを ERROR_MOD_NOT_FOUND (サーバを降ろした後も
//!   oleaut32 が読み込まれているか、読み込まれている間に終わらせたことがあれば 0、guest/wicloaded.golden・guest/comlast.golden) にする。他の回と、初期化していないスレッドの呼び出しは最後のエラーを変えない。
//! - OleInitialize(NULL) と OleUninitialize (guest/oleinit.golden): COM の初期化の回数を CoInitialize と同じく足し引きし
//!   (答えと最後のエラーも同じ: 初めては S_OK と 0、二度目からは S_FALSE で変えない、最後の一回の解放は ERROR_MOD_NOT_FOUND)、
//!   OLE の初期化の回数を別に数える。OLE の初期化の後の CoInitialize は S_FALSE。OLE の回数が 0 で COM も初期化していない
//!   スレッドの OleUninitialize は何もしない。
//! - CoInitializeEx と RoInitialize (guest/winrtinit.golden): 同じ回数を数え、初めての呼び出しがスレッドのアパートメントの種類
//!   (一本・複数) を決める。同じ種類で重ねれば S_FALSE、違う種類は RPC_E_CHANGED_MODE で回数を足さない (どちらも最後の
//!   エラーは変えない)。CoInitialize(NULL) は一本。最後の一回を放すと種類も忘れる。
//! - CoCreateGuid (guest/krkrmisc.golden): 版 4 (乱数) と RFC 4122 の変種の GUID を書いて S_OK、呼ぶごとに違う値。
//!   NULL は E_INVALIDARG。どちらも最後のエラーは変えない。sake は記録と再生で同じ実行になるように、プロセスの中の
//!   通し番号を SplitMix64 で混ぜた値を使う (実機の GUID は実行ごとに違うが、ゲストは値の中身に頼れない)。

use sake_num::{Absent, OrAbsent as _};
use sake_save::Save;
use crate::win::args::{Flags, Reserved};
use crate::win::cases::Ole32Case;
use crate::win::abi::{self, Guest};
use sake_ordered::BTreeMap;

use kome::ThreadId;

use crate::win::api::{Api, api, unsupported};
use crate::win::ole32::com::{S_FALSE, S_OK};
use crate::win::error::WinError;
use crate::win::{Reply, Windows};
use crate::win::companions::Deed;
use crate::win::ctx::Ctx;
use crate::win::leaf::Requests;
use crate::win::ole32::{Ole32, needs};
use crate::end::End;
use crate::guest::Va;

/// COM の初期化の関数。
pub static APIS: [Api; 6] = [
    api!(Ole32, "CoInitialize", co_initialize),
    api!(Ole32, "CoInitializeEx", co_initialize_ex),
    api!(Ole32, "CoUninitialize", co_uninitialize),
    api!(Ole32, "OleInitialize", ole_initialize),
    api!(Ole32, "OleUninitialize", ole_uninitialize),
    api!(Ole32, "CoCreateGuid", co_create_guid, loads Guid),
];

/// E_INVALIDARG。
pub const E_INVALIDARG: u32 = 0x8007_0057;

/// RPC_E_CHANGED_MODE (違う種類のアパートメントで初期化してある)。
const RPC_E_CHANGED_MODE: u32 = 0x8001_0106;

/// スレッドのアパートメントの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Apartment {
    /// 一本のスレッド (COINIT_APARTMENTTHREADED・RO_INIT_SINGLETHREADED)。
    #[save(1)]
    Single,
    /// 複数のスレッド (COINIT_MULTITHREADED・RO_INIT_MULTITHREADED)。
    #[save(2)]
    Multi,
}

/// 初期化してあるスレッドの状態。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
struct Entered {
    /// 初めての初期化が決めた種類。
    #[save(1)]
    apartment: Apartment,
    /// 初期化の回数 (解放の分を引いた数)。
    #[save(2)]
    count: core::num::NonZeroU32,
}

/// スレッドごとの COM の初期化の種類と回数。
#[derive(Debug, Default, Save)]
pub struct Com {
    /// 初期化してあるスレッド。
    #[save(1)]
    entered: BTreeMap<ThreadId, Entered>,
    /// スレッドごとの OLE の初期化の回数。
    #[save(2)]
    ole: BTreeMap<ThreadId, u32>,
    /// 作った GUID の数。
    #[save(3)]
    guids: u64,
    /// CoCreateInstance を呼んだことがあるか。
    #[save(4)]
    activated: bool,
    /// oleaut32 が読み込まれている間に、スレッドの最後の CoUninitialize をしたことがあるか。
    #[save(5)]
    automated: bool,
}

impl Com {
    /// スレッド `thread` が COM を初期化しているか。
    ///
    /// # 契約
    /// - 後: CoInitialize の回数が 0 でなければ真 @test(sake::guests comboedit::the_default_host_matches_windows)
    #[must_use]
    pub(in crate::win) fn initialized(&self, thread: ThreadId) -> bool {
        self.entered.contains_key(&thread)
    }

    /// スレッド `thread` の COM の初期化の回数。
    ///
    /// # 契約
    /// - 後: 初期化していなければ 0、他はその回数 @test(sake::guests oleinit::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 回数は u32 の全ての値をとる
    fn count(&self, thread: ThreadId) -> u32 {
        self.entered.get(&thread).map(|entered| entered.count.get()).absent(Absent::NotFound, 0)
    }

    /// 次の版 4 の GUID (CoCreateGuid と、rpcrt4 の UuidCreate)。
    ///
    /// # 契約
    /// - 後: 通し番号の [`guid`] を返し、番号を一つ進める @test(sake::guests krkrmisc::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (回る)
    #[flux_rs::spec(fn(&mut Self) -> [u8; 16])]
    pub(in crate::win) fn next_guid(&mut self) -> [u8; 16] {
        let bytes = guid(self.guids);
        self.guids = self.guids.wrapping_add(1);
        bytes
    }

    /// CoCreateInstance を呼んだと覚え、プロセスで最初の呼び出しだったかを返す。
    ///
    /// # 契約
    /// - 後: 最初の呼び出しだけ真 @test(sake::guests comdsound::the_default_host_matches_windows)
    /// - 変える: self
    pub(super) const fn first_activation(&mut self) -> bool {
        !core::mem::replace(&mut self.activated, true)
    }

    /// スレッドの最後の CoUninitialize が残す最後のエラー。`present` は、サーバを降ろした後に oleaut32 が読み込まれているか。
    ///
    /// # 契約
    /// - 後: 一度でも `present` で呼ばれていれば 0、いなければ ERROR_MOD_NOT_FOUND @test(sake::guests comlast::the_default_host_matches_windows) @test(sake::guests coinit::the_default_host_matches_windows)
    /// - 変える: self
    const fn uninitialized_error(&mut self, present: bool) -> WinError {
        self.automated |= present;
        if self.automated { WinError::SUCCESS } else { WinError::MOD_NOT_FOUND }
    }
}

/// ole32 の外の DLL (combase・rpcrt4) が使う、プロセスの COM の状態の口。
impl Windows {
    /// スレッド `thread` が COM を初期化しているか ([`Com::initialized`])。
    ///
    /// # 契約
    /// - 後: CoInitialize の回数が 0 でなければ真 @test(sake::guests winrtinit::the_default_host_matches_windows)
    #[must_use]
    pub fn com_initialized(&self, thread: ThreadId) -> bool {
        self.own.ole32.co_init.initialized(thread)
    }

    /// 次の版 4 の GUID ([`Com::next_guid`])。
    ///
    /// # 契約
    /// - 後: まだ渡していない GUID @test(sake::guests uuid::the_default_host_matches_windows)
    /// - 変える: self
    ///
    /// 篩型で絞らない: 番号はどの値でも (回る)
    #[flux_rs::spec(fn(&mut Self) -> [u8; 16])]
    pub fn next_guid(&mut self) -> [u8; 16] {
        self.own.ole32.co_init.next_guid()
    }
}

/// SplitMix64 の一段。
///
/// # 契約
/// - 後: `state` を黄金比の定数だけ進めた値を混ぜた 64 ビット (異なる `state` は異なる値) @test(guids_are_version_4_and_differ)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
const fn mix(state: u64) -> u64 {
    let mut z = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// 通し番号 `serial` の GUID の 16 バイト。
///
/// # 契約
/// - 後: 番号を混ぜた 128 ビットの、Data3 の上位 4 ビットを版 4、Data4[0] の上位 2 ビットを変種 0b10 にしたもの (番号ごとに違う) @kani(ole_guid_version) @test(guids_are_version_4_and_differ)
///
/// 篩型で絞らない: 番号や語はどの値でも (表を引くか写すだけ)
fn guid(serial: u64) -> [u8; 16] {
    let low = mix(serial.wrapping_mul(2));
    let high = mix(serial.wrapping_mul(2).wrapping_add(1));
    let mut bytes = [0u8; 16];
    let (first, second) = bytes.split_at_mut(8);
    first.copy_from_slice(&low.to_le_bytes());
    second.copy_from_slice(&high.to_le_bytes());
    if let Some(version) = bytes.get_mut(7) {
        *version = (*version & 0x0F) | 0x40;
    }
    if let Some(variant) = bytes.get_mut(8) {
        *variant = (*variant & 0x3F) | 0x80;
    }
    bytes
}

/// # 契約
/// - 拒む: 書けない出力先は `Unsupported`
/// - 後: NULL は E_INVALIDARG。他は次の通し番号の GUID を書いて S_OK。どちらも最後のエラーは変えない @test(sake::guests krkrmisc::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番号を進めた後で書けずに止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Va,)) -> Result<Reply, End>)]
fn co_create_guid(ctx: &mut Ctx<'_, '_, Ole32>, (out,): (Va,)) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Reply::Return(E_INVALIDARG));
    }
    let bytes = ctx.dll_mut().co_init.next_guid();
    if abi::write_bytes(ctx.process(), ctx.env(), out, &bytes).or_fault()?.is_err() {
        return Err(unsupported("CoCreateGuid", Ole32Case::UnwritableOut));
    }
    Ok(Reply::Return(S_OK))
}

/// # 契約
/// - 拒む: 初期化していないスレッドへの NULL でない予約の引数と、複数のスレッドのアパートメントのスレッド (測っていない)、回数が尽きれば `End`
/// - 後: 予約の引数が NULL でなければ E_INVALIDARG と最後のエラー 0。NULL なら回数を一つ足し、初めてなら S_OK と最後のエラー 0、二度目からは S_FALSE (最後のエラーは変えない) @test(sake::guests coinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を足した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 番地や語はどの値でも (ゲストのメモリを読み書きするだけ)
#[flux_rs::spec(fn(&mut Ctx<Ole32>, (Reserved,)) -> Result<Reply, End>)]
fn co_initialize(ctx: &mut Ctx<'_, '_, Ole32>, (reserved,): (Reserved,)) -> Result<Reply, End> {
    let thread = ctx.thread();
    const API: &str = "CoInitialize";
    if reserved.0 != 0 {
        if !ctx.dll().co_init.initialized(thread) {
            return Err(unsupported(API, Ole32Case::ReservedOnUninitializedThread));
        }
        ctx.set_last_error(WinError::SUCCESS)?;
        return Ok(Reply::Return(E_INVALIDARG));
    }
    initialize_single(ctx, API).map(Reply::Return)
}

/// CoInitializeEx の旗の、アパートメントの種類。
///
/// # 契約
/// - 拒む: 測った旗 (0・COINIT_APARTMENTTHREADED・それと COINIT_DISABLE_OLE1DDE) の他は None
/// - 後: 0 は複数、他は一本 @kani(apartment_rules)
///
/// 篩型で絞らない: 旗はゲストの値で、u32 の全ての値をとる
const fn apartment_of(flags: u32) -> Option<Apartment> {
    match flags {
        0 => Some(Apartment::Multi),
        2 | 6 => Some(Apartment::Single),
        _ => None,
    }
}

/// # 契約
/// - 拒む: NULL でない予約の引数と測っていない旗、回数が尽きれば `End`
/// - 後: [`initialize`] の答え @test(sake::guests winrtinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`initialize`] の失敗
///
/// 篩型で絞らない: 予約の引数と旗はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Ole32>, (Reserved, Flags)) -> Result<Reply, End>)]
fn co_initialize_ex(ctx: &mut Ctx<'_, '_, Ole32>, (reserved, flags): (Reserved, Flags)) -> Result<Reply, End> {
    const API: &str = "CoInitializeEx";
    if reserved.0 != 0 {
        return Err(unsupported(API, Ole32Case::ReservedGivenToEx));
    }
    let wanted = apartment_of(flags.0).ok_or(unsupported(API, Ole32Case::OtherInitFlags))?;
    initialize(ctx, API, wanted).map(Reply::Return)
}

/// 一本のアパートメントの初期化 (CoInitialize(NULL) と OleInitialize(NULL))。
///
/// # 契約
/// - 拒む: 複数のスレッドのアパートメントのスレッド (測っていない)、回数が尽きれば `api` の `Unsupported`
/// - 後: [`initialize`] の答え @test(sake::guests coinit::the_default_host_matches_windows) @test(sake::guests oleinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — [`initialize`] の失敗
///
/// 篩型で絞らない: 答えは HRESULT (ゲストへ返す語)
#[flux_rs::sig(fn(&mut Ctx<Ole32>, &str) -> Result<u32, End>)]
fn initialize_single(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str) -> Result<u32, End> {
    let thread = ctx.thread();
    if ctx.dll().co_init.entered.get(&thread).is_some_and(|entered| entered.apartment == Apartment::Multi) {
        return Err(unsupported(api, Ole32Case::SingleOnMultiThread));
    }
    initialize(ctx, api, Apartment::Single)
}

/// スレッドを種類 `wanted` のアパートメントで初期化する (CoInitialize・CoInitializeEx・OleInitialize・RoInitialize)。
///
/// # 契約
/// - 拒む: 回数が尽きれば `api` の `Unsupported`
/// - 後: 初めてなら種類を決めて S_OK と最後のエラー 0、同じ種類の二度目からは S_FALSE、違う種類は回数を足さずに RPC_E_CHANGED_MODE (どちらも最後のエラーは変えない) @test(sake::guests coinit::the_default_host_matches_windows) @test(sake::guests winrtinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を足した後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 答えは HRESULT (ゲストへ返す語)
#[flux_rs::sig(fn(&mut Ctx<Ole32>, &str, Apartment) -> Result<u32, End>)]
pub fn initialize(ctx: &mut Ctx<'_, '_, Ole32>, api: &'static str, wanted: Apartment) -> Result<u32, End> {
    let thread = ctx.thread();
    match init_step(ctx.dll().co_init.entered.get(&thread).copied(), wanted) {
        InitStep::First(entered) => {
            ctx.dll_mut().co_init.entered.insert(thread, entered);
            ctx.parts().1.deeds.mark(match wanted {
                Apartment::Single => Deed::SingleApartment,
                Apartment::Multi => Deed::MultiApartment,
            });
            let thread = ctx.thread();
            ctx.dll_mut().errors.touch(thread);
            ctx.set_last_error(WinError::SUCCESS)?;
            Ok(S_OK)
        }
        InitStep::Again(entered) => {
            ctx.dll_mut().co_init.entered.insert(thread, entered);
            Ok(S_FALSE)
        }
        InitStep::Changed => Ok(RPC_E_CHANGED_MODE),
        InitStep::Exhausted => Err(unsupported(api, Ole32Case::InitCountExhausted)),
    }
}

/// 初期化の一段の結果。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum InitStep {
    /// 初めての初期化。
    First(Entered),
    /// 同じ種類で重ねた。
    Again(Entered),
    /// 違う種類で初期化してある (何も変えない)。
    Changed,
    /// 回数が尽きた (何も変えない)。
    Exhausted,
}

/// 状態 `now` のスレッドを種類 `wanted` で初期化した結果。
///
/// # 契約
/// - 後: 初期化していなければ種類 `wanted` で回数 1 の `First`、同じ種類なら種類を保って回数を一つ足した `Again` (尽きていれば `Exhausted`)、違う種類なら `Changed` @kani(init_step_rule)
///
/// 篩型で絞らない: 回数は u32 の全ての値をとる
const fn init_step(now: Option<Entered>, wanted: Apartment) -> InitStep {
    let Some(entered) = now else { return InitStep::First(Entered { apartment: wanted, count: core::num::NonZeroU32::MIN }) };
    match (entered.apartment, wanted) {
        (Apartment::Single, Apartment::Single) | (Apartment::Multi, Apartment::Multi) => match entered.count.checked_add(1) {
            Some(count) => InitStep::Again(Entered { apartment: entered.apartment, count }),
            None => InitStep::Exhausted,
        },
        (Apartment::Single, Apartment::Multi) | (Apartment::Multi, Apartment::Single) => InitStep::Changed,
    }
}

/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 回数を一つ減らす。最後の一回なら最後のエラーを ERROR_MOD_NOT_FOUND (サーバを載せていれば 0) にする。初期化していないスレッドは何もしない @test(sake::guests coinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を減らした後で最後のエラーを書く途中で止まる
pub fn co_uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, requests: Requests<'_, '_>, (): ()) -> Result<Reply, End> {
    uninitialize(ctx, requests)
}

/// COM の初期化の回数を一つ減らす (CoUninitialize・OleUninitialize・RoUninitialize)。
///
/// # 契約
/// - 拒む: kome の失敗なら `End`
/// - 後: 回数を一つ減らして 0 を返す。最後の一回なら載せたサーバを降ろし、種類を忘れて最後のエラーを ERROR_MOD_NOT_FOUND ([`Com::uninitialized_error`]) か 0 にし、エラーの情報を手放す。初期化していないスレッドは何もしない @test(sake::guests coinit::the_default_host_matches_windows) @test(sake::guests oleinit::the_default_host_matches_windows) @test(sake::guests winrtinit::the_default_host_matches_windows) @test(sake::guests comlast::the_default_host_matches_windows) @test(sake::guests errgive::the_default_host_matches_windows) @test(sake::guests comdsound::the_default_host_matches_windows) @test(sake::guests wicloaded::the_default_host_matches_windows) @test(sake::guests wicthread::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 回数を減らした後で最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: 整数を受け取らない
#[flux_rs::spec(fn(&mut Ctx<Ole32>, Requests) -> Result<Reply, End>)]
fn uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, mut requests: Requests<'_, '_>) -> Result<Reply, End> {
    let thread = ctx.thread();
    match ctx.dll().co_init.entered.get(&thread).copied().map(release_step) {
        None => Ok(Reply::Return(0)),
        Some(None) => {
            ctx.dll_mut().co_init.entered.remove(&thread);
            let last = ctx.dll().co_init.entered.is_empty();
            let alone = last && ctx.dll().wmi.is_empty();
            ctx.parts().1.deeds.unload_servers(alone);
            if last {
                requests.apartments_ended(ctx)?;
                ctx.dll_mut().security.end();
            }
            let present = needs::automation_present(ctx);
            let error = ctx.dll_mut().co_init.uninitialized_error(present);
            ctx.set_last_error(error)?;
            super::classobj::apartment_ends(ctx, last)
        }
        Some(Some(entered)) => {
            ctx.dll_mut().co_init.entered.insert(thread, entered);
            Ok(Reply::Return(0))
        }
    }
}

/// 状態 `now` のスレッドを一回解放した後の状態。
///
/// # 契約
/// - 拒む: 最後の一回なら None
/// - 後: 最後の一回 (回数 1) なら None、他は種類を保って回数を一つ減らした状態 @kani(release_step_rule)
///
/// 篩型で絞らない: 回数は u32 の全ての値をとる
const fn release_step(now: Entered) -> Option<Entered> {
    match core::num::NonZeroU32::new(now.count.get().saturating_sub(1)) {
        Some(count) => Some(Entered { apartment: now.apartment, count }),
        None => None,
    }
}

/// OleUninitialize がすること。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OleRelease {
    /// OLE の回数を一つ減らし、COM の回数も一つ減らす。
    Release,
    /// OLE も COM も初期化していない: 何もしない。
    Nothing,
}

/// OLE の回数 `ole` と COM の回数 `co` のスレッドの OleUninitialize。
///
/// # 契約
/// - 拒む: OLE の回数が 0 で COM を初期化しているスレッドは `OleUninitializeWithoutOle` (測っていない)
/// - 後: OLE の回数があれば `Release`、どちらも 0 なら `Nothing` @kani(ole_release_rule)
///
/// 篩型で絞らない: 回数は u32 の全ての値をとる
const fn ole_release(ole: u32, co: u32) -> Result<OleRelease, Ole32Case> {
    match (ole, co) {
        (0, 0) => Ok(OleRelease::Nothing),
        (0, _) => Err(Ole32Case::OleUninitializeWithoutOle),
        _ => Ok(OleRelease::Release),
    }
}

/// # 契約
/// - 拒む: NULL でない予約の引数と、複数のスレッドのアパートメントのスレッド (測っていない)、回数が尽きれば `Unsupported`
/// - 後: COM の初期化の回数を CoInitialize(NULL) と同じく足して同じ答え (初めては S_OK と最後のエラー 0、他は S_FALSE)、OLE の回数を一つ足す @test(sake::guests oleinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — COM の回数を足した後で止まる
///
/// 篩型で絞らない: 予約の引数はゲストの値で、u32 の全ての値をとる
#[flux_rs::sig(fn(&mut Ctx<Ole32>, (Reserved,)) -> Result<Reply, End>)]
fn ole_initialize(ctx: &mut Ctx<'_, '_, Ole32>, (reserved,): (Reserved,)) -> Result<Reply, End> {
    const API: &str = "OleInitialize";
    if reserved.0 != 0 {
        return Err(unsupported(API, Ole32Case::OleReservedArg));
    }
    let thread = ctx.thread();
    let ole = ctx.dll().co_init.ole.get(&thread).copied().absent(Absent::NotFound, 0);
    let next = ole.checked_add(1).ok_or(unsupported(API, Ole32Case::InitCountExhausted))?;
    let answer = initialize_single(ctx, API)?;
    ctx.dll_mut().co_init.ole.insert(thread, next);
    Ok(Reply::Return(answer))
}

/// # 契約
/// - 拒む: OLE を初期化していないで COM を初期化しているスレッド (測っていない) は `Unsupported`
/// - 後: OLE の回数を一つ減らし、COM の回数を CoUninitialize と同じく減らす (最後の一回は ERROR_MOD_NOT_FOUND)。どちらも初期化していないスレッドは何もしない @test(sake::guests oleinit::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — OLE の回数を減らした後で止まる
fn ole_uninitialize(ctx: &mut Ctx<'_, '_, Ole32>, requests: Requests<'_, '_>, (): ()) -> Result<Reply, End> {
    let thread = ctx.thread();
    let ole = ctx.dll().co_init.ole.get(&thread).copied().absent(Absent::NotFound, 0);
    let co = ctx.dll().co_init.count(thread);
    match ole_release(ole, co).map_err(|case| unsupported("OleUninitialize", case))? {
        OleRelease::Nothing => Ok(Reply::Return(0)),
        OleRelease::Release => {
            ctx.dll_mut().co_init.ole.insert(thread, ole.saturating_sub(1));
            uninitialize(ctx, requests)
        }
    }
}

#[cfg(kani)]
mod proofs;

#[cfg(test)]
mod tests {
    use super::guid;

    #[test]
    fn guids_are_version_4_and_differ() {
        let mut seen = sake_ordered::BTreeSet::new();
        for serial in 0..1000 {
            let bytes = guid(serial);
            assert_eq!(bytes[7] >> 4, 4);
            assert_eq!(bytes[8] >> 6, 2);
            assert!(seen.insert(bytes));
        }
    }
}
