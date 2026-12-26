//! 明示の項目の並びを一覧に入れる advapi32 の `SetEntriesInAclA`・`W`。
//!
//! 並びと古い一覧を読み、[`sake_advapi32_core::entries`] で組んだ一覧をプロセスのヒープに置く。答えは戻り値の Win32 の番号で、
//! 最後のエラーは変えない。引数を見る順は Windows の実機の答え (guest/setacl.golden): 受け取り先が NULL、古い一覧、項目の順
//! (仕方と継承の旗を持ち主より先)。

use sake::end::End;
use sake::guest::Va;
use sake::win::Reply;
use sake::win::api::{Api, api, unsupported};
use sake::win::args::Capacity;
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_advapi32_core::entries::{Entry, Explicit, Inheritance, Mode, ObjectsAndName, ObjectsAndSid, Old, Position, Trustee, merged};

use crate::Advapi32;
use crate::account::{Chars, text};
use crate::acl::valid_acl;
use crate::cases::Advapi32Case;
use crate::sid::memory::read_valid;

/// 明示の項目の関数。
pub static APIS: [Api; 2] = [
    api!(Advapi32, "SetEntriesInAclA", set_entries_in_acl_a),
    api!(Advapi32, "SetEntriesInAclW", set_entries_in_acl_w),
];

/// ERROR_NONE_MAPPED。
const NONE_MAPPED: WinError = WinError::code::<1332>();

/// `SetEntriesInAcl(数, 項目の並び, 古い一覧, 新しい一覧の受け取り先)` の引数。
type Args = (Capacity, Va, Va, Va);

/// 持ち主を読むか、返す番号。
type Read<T> = Result<Result<T, Reply>, End>;

/// 番号 `error` を戻り値にした返し。
const fn refused(error: WinError) -> Reply {
    Reply::Return(error.number())
}

/// 番地 `at` の正しい SID。
fn sid(ctx: &mut Ctx<'_, '_, Advapi32>, at: u32) -> Read<Vec<u8>> {
    Ok(read_valid(ctx, Va::new(at))?.ok_or(refused(WinError::INVALID_PARAMETER)))
}

/// 番地 `at` の名前の持ち主。NULL の名前は空の名前と同じ。
fn named(ctx: &mut Ctx<'_, '_, Advapi32>, chars: Chars, at: u32) -> Read<Trustee> {
    let name = if at == 0 {
        Some(String::new())
    } else {
        match text(ctx, chars, Va::new(at))? {
            Ok(name) => name,
            Err(reply) => return Ok(Err(reply)),
        }
    };
    // 長すぎる名前と対になっていないサロゲートのある名前はどれでもない。
    Ok(name.as_deref().and_then(Trustee::named).ok_or(refused(NONE_MAPPED)))
}

/// 項目 `explicit` の持ち主。
fn trustee(ctx: &mut Ctx<'_, '_, Advapi32>, chars: Chars, explicit: Explicit) -> Read<Trustee> {
    let at = explicit.name;
    match explicit.form {
        0 => Ok(sid(ctx, at)?.map(Trustee::plain)),
        1 => named(ctx, chars, at),
        3 => {
            if let Err(reply) = ctx.read_or_raise::<u32>(Va::new(ObjectsAndSid::sid_field(at)))? {
                return Ok(Err(reply));
            }
            let words = match ctx.read_or_raise::<[u8; 40]>(Va::new(at))? {
                Ok(bytes) => ObjectsAndSid::read(bytes),
                Err(reply) => return Ok(Err(reply)),
            };
            let (part, address) = words.split();
            Ok(sid(ctx, address)?.map(|sid| Trustee { object: Some(part), sid }))
        }
        4 => {
            let words = match ctx.read_or_raise::<[u8; 20]>(Va::new(at))? {
                Ok(bytes) => ObjectsAndName::read(bytes),
                Err(reply) => return Ok(Err(reply)),
            };
            if words.names_type() {
                return Ok(Err(refused(WinError::INVALID_PARAMETER)));
            }
            let (part, address) = words.split();
            Ok(named(ctx, chars, address)?.map(|held| Trustee { object: Some(part), ..held }))
        }
        _ => Ok(Err(refused(WinError::INVALID_PARAMETER))),
    }
}

/// 並び `list` の `count` 個の項目。
fn entries(ctx: &mut Ctx<'_, '_, Advapi32>, chars: Chars, Capacity(count): Capacity, list: Va) -> Read<Vec<Entry>> {
    let mut read = Vec::new();
    for index in 0..count {
        let explicit = match ctx.read_or_raise::<[u8; 32]>(Va::new(Explicit::at(list.get(), Position(index))))? {
            Ok(bytes) => Explicit::read(bytes),
            Err(reply) => return Ok(Err(reply)),
        };
        let shape = (explicit.operation == 0).then(|| Mode::of(explicit.mode).zip(Inheritance::of(explicit.inheritance))).flatten();
        let Some((mode, inheritance)) = shape else { return Ok(Err(refused(WinError::INVALID_PARAMETER))) };
        match trustee(ctx, chars, explicit)? {
            Ok(trustee) => read.push(Entry { mask: explicit.mask, mode, inheritance, trustee }),
            Err(reply) => return Ok(Err(reply)),
        }
    }
    Ok(Ok(read))
}

/// # 契約
/// - 拒む: 受け取り先が NULL か、古い一覧が正しくなければ ERROR_INVALID_PARAMETER (受け取り先に触れない)。条件か属性の中身による
///   項目のある古い一覧は `Unsupported`。触れない番地は access violation の返事
/// - 後: 新しい一覧をヒープに置いて受け取り先に書き 0 を返す。項目も古い一覧も無ければ受け取り先は NULL。項目が正しくなければ
///   ERROR_INVALID_PARAMETER、知らない名前は ERROR_NONE_MAPPED、大きさが 0xFFFF を超えれば ERROR_INVALID_PARAMETER で、
///   受け取り先は NULL @test(sake::guests setacl::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — ブロックを取った後で書く途中で止まる
fn set_entries(ctx: &mut Ctx<'_, '_, Advapi32>, api: &'static str, chars: Chars, (count, list, old, out): Args) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(refused(WinError::INVALID_PARAMETER));
    }
    let old = if old.get() == 0 {
        None
    } else {
        let Some(bytes) = valid_acl(ctx, api, old)? else { return Ok(refused(WinError::INVALID_PARAMETER)) };
        Some(bytes)
    };
    // 失敗の返しでは、受け取り先は NULL。
    if let Err(reply) = ctx.write_or_raise(out, &[0; 4])? {
        return Ok(reply);
    }
    let entries = match entries(ctx, chars, count, list)? {
        Ok(entries) => entries,
        Err(reply) => return Ok(reply),
    };
    let acl = match (&old, entries.is_empty()) {
        (None, true) => return Ok(Reply::Return(0)),
        // 項目が無ければ古い一覧のまま。
        (Some(old), true) => old.clone(),
        (old, false) => {
            let Some(acl) = merged(Old(old.as_deref()), &entries) else { return Ok(refused(WinError::INVALID_PARAMETER)) };
            acl
        }
    };
    let size = sake_num::len32(acl.len()).ok_or(unsupported(api, Advapi32Case::HeapExhausted))?;
    let block = ctx.heap_alloc(size)?.ok_or(unsupported(api, Advapi32Case::HeapExhausted))?;
    if let Err(reply) = ctx.write_or_raise(Va::new(block), &acl)? {
        return Ok(reply);
    }
    if let Err(reply) = ctx.write_or_raise(out, &block.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(0))
}

fn set_entries_in_acl_a(ctx: &mut Ctx<'_, '_, Advapi32>, args: Args) -> Result<Reply, End> {
    set_entries(ctx, "SetEntriesInAclA", Chars::Ansi, args)
}

fn set_entries_in_acl_w(ctx: &mut Ctx<'_, '_, Advapi32>, args: Args) -> Result<Reply, End> {
    set_entries(ctx, "SetEntriesInAclW", Chars::Wide, args)
}
