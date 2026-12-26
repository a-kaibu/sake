//! 特権 (advapi32 の `LookupPrivilegeValueA`・`W`・`AdjustTokenPrivileges`)。
//!
//! 持つ特権は [`sake_advapi32_core::privilege::held`]。有効にした特権は、問う関数 (GetTokenInformation の TokenPrivileges と
//! AdjustTokenPrivileges の前の状態) を扱わないので、覚えない。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::abi::{self, Guest};
use sake::win::api::{Api, FALSE, TRUE, api, unsupported};
use sake::win::args::Flags;
use sake::win::ctx::{Capacity, Ctx};
use sake::win::error::WinError;
use sake::win::handles::{Handle, Object};
use sake_advapi32_core::privilege::{held, number};
use sake_num::{Absent, OrAbsent as _};

use crate::Advapi32;
use crate::cases::Advapi32Case;

/// 特権の関数。
pub static APIS: [Api; 3] = [
    api!(Advapi32, "LookupPrivilegeValueA", lookup_privilege_value_a),
    api!(Advapi32, "LookupPrivilegeValueW", lookup_privilege_value_w),
    api!(Advapi32, "AdjustTokenPrivileges", adjust_token_privileges),
];

/// TOKEN_ADJUST_PRIVILEGES
const ADJUST_PRIVILEGES: u32 = 0x20;
/// ERROR_NOT_ALL_ASSIGNED
const NOT_ALL_ASSIGNED: WinError = WinError::code::<1300>();
/// ERROR_NO_SUCH_PRIVILEGE
const NO_SUCH_PRIVILEGE: WinError = WinError::code::<1313>();
/// 名前の長さの上限 (これより長い特権の名前は無い)。
const MOST_NAME: usize = 64;

/// 名前 `name` の特権の番号を `luid` に書く。
///
/// # 契約
/// - 拒む: 別の機械の名前、読めない名前、書けない受け取り先は `Unsupported`
/// - 後: 特権の名前は番号 (上の半分は 0) を書いて TRUE で最後のエラーは 0、他は 0 の番号を書いて FALSE と ERROR_NO_SUCH_PRIVILEGE @test(sake::guests privilege::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn lookup(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, name: &[u16], luid: Va) -> Result<Reply, End> {
    let found = number(name);
    let bytes = sake::guest::le_bytes(&[found.absent(Absent::Windows("privilege"), 0), 0]);
    abi::write_bytes(ctx.process(), ctx.env(), luid, &bytes).or_unsupported(api, Advapi32Case::UnwritableReceiver)?;
    if found.is_none() {
        return ctx.fail(NO_SUCH_PRIVILEGE, FALSE);
    }
    ctx.set_last_error(WinError::SUCCESS)?;
    Ok(Reply::Return(TRUE))
}

/// `LookupPrivilegeValueA(機械, 名前, 受け取り先)`。
///
/// # 契約
/// - 拒む: [`lookup`] の拒むもの
/// - 後: [`lookup`] の答え @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn lookup_privilege_value_a(ctx: &mut Ctx<'_, '_, Advapi32>, (system, name, luid): (Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "LookupPrivilegeValueA";
    if system.get() != 0 {
        return Err(unsupported(API, Advapi32Case::OtherSystem));
    }
    let bytes = abi::read_c_string(ctx.process(), ctx.env(), name, MOST_NAME).or_unsupported(API, Advapi32Case::UnreadableName)?;
    // MOST_NAME より長い名前はどの特権でもないので、空の名前と同じく無いと答える。
    let units: Vec<u16> = bytes.absent_default(Absent::OutOfRange).into_iter().map(u16::from).collect();
    lookup(ctx, API, &units, luid)
}

/// `LookupPrivilegeValueW(機械, 名前, 受け取り先)`。
///
/// # 契約
/// - 拒む: [`lookup`] の拒むもの
/// - 後: [`lookup`] の答え @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn lookup_privilege_value_w(ctx: &mut Ctx<'_, '_, Advapi32>, (system, name, luid): (Va, Va, Va)) -> Result<Reply, End> {
    const API: &str = "LookupPrivilegeValueW";
    if system.get() != 0 {
        return Err(unsupported(API, Advapi32Case::OtherSystem));
    }
    let wide = abi::read_wide(ctx.process(), ctx.env(), name, MOST_NAME).or_unsupported(API, Advapi32Case::UnreadableName)?;
    lookup(ctx, API, &wide.map(sake::text::Wide::into_units).absent_default(Absent::OutOfRange), luid)
}

/// `AdjustTokenPrivileges(トークン, 全て無効にするか, 新しい状態, 大きさ, 前の状態, 前の大きさ)`。
///
/// # 契約
/// - 拒む: 全て無効にする・前の状態を問う・新しい状態が NULL・有効と無効の他の属性・持つかを測っていない特権・読めない状態は `Unsupported`
/// - 後: 開いていないハンドルは FALSE と ERROR_INVALID_HANDLE、TOKEN_ADJUST_PRIVILEGES の無いトークンは FALSE と ERROR_ACCESS_DENIED。他は TRUE で、全ての特権を持てば最後のエラーは 0、持たない特権があれば ERROR_NOT_ALL_ASSIGNED @test(sake::guests x64shell::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
fn adjust_token_privileges(ctx: &mut Ctx<'_, '_, Advapi32>, (token, disable_all, new_state, _length, previous, _needed): (Handle, Flags, Va, Capacity, Va, Va)) -> Result<Reply, End> {
    const API: &str = "AdjustTokenPrivileges";
    let access = match ctx.core().handles.get(token) {
        Some(Object::Token(access)) => access,
        Some(_) => return Err(unsupported(API, Advapi32Case::NotToken)),
        None => return ctx.fail(WinError::INVALID_HANDLE, FALSE),
    };
    if access & ADJUST_PRIVILEGES == 0 {
        return ctx.fail(WinError::ACCESS_DENIED, FALSE);
    }
    if disable_all.0 != 0 || new_state.get() == 0 || previous.get() != 0 {
        return Err(unsupported(API, Advapi32Case::OtherPrivilegeAdjustment));
    }
    let unreadable = || unsupported(API, Advapi32Case::OtherPrivilegeAdjustment);
    let count = abi::read_value::<u32>(ctx.process(), ctx.env(), new_state).or_unsupported(API, Advapi32Case::OtherPrivilegeAdjustment)?;
    let count = usize::try_from(count).ok().filter(|&count| count <= held_at_most()).ok_or_else(unreadable)?;
    let mut entries = vec![[0u8; 12]; count];
    abi::read_into(ctx.process(), ctx.env(), Va::new(new_state.get().wrapping_add(4)), entries.as_flattened_mut()).or_unsupported(API, Advapi32Case::OtherPrivilegeAdjustment)?;
    let elevated = ctx.core().start.elevated;
    let mut all = true;
    for [a, b, c, d, e, f, g, h, i, j, k, l] in entries {
        let (low, high, attributes) = (u32::from_le_bytes([a, b, c, d]), u32::from_le_bytes([e, f, g, h]), u32::from_le_bytes([i, j, k, l]));
        let present = high == 0 && held(low, elevated).ok_or_else(unreadable)?;
        // 持たない特権は、どの属性で変えても持たないまま。持つ特権は有効と無効だけを変えられる。
        if attributes != 0 && attributes != 2 && (attributes != REMOVED || present) {
            return Err(unreadable());
        }
        all &= present;
    }
    ctx.set_last_error(if all { WinError::SUCCESS } else { NOT_ALL_ASSIGNED })?;
    Ok(Reply::Return(TRUE))
}

/// SE_PRIVILEGE_REMOVED。
const REMOVED: u32 = 4;

/// 一度に変えられる特権の数の上限 (知っている特権の数)。
const fn held_at_most() -> usize {
    sake_advapi32_core::privilege::NAMES.len()
}
