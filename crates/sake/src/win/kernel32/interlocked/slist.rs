//! 一方向の不可分のリスト (kernel32 の `InterlockedPushEntrySList`・`InterlockedPopEntrySList`・
//! `InterlockedFlushSList`・`QueryDepthSList`)。
//!
//! 頭は [`super::empty_slist_header`] の 8 バイトで、項目の先頭の 4 バイトが次の項目。Windows 実機 (guest/slist.golden) で
//! 測った規則: 入れると深さが 1 増え、取ると 1 減り、頭の最後の 2 バイトは 0 のまま (32 ビットのプロセスでは数えない)。取った項目の
//! 次の番地は残る。最後のエラーは変えない。sake は関数の呼び出しの間に他のスレッドを進めないので、一続きがそのまま不可分になる。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::{Api, api, unsupported};
use crate::win::cases::Kernel32Case;
use crate::win::ctx::Ctx;
use crate::win::kernel32::Kernel32;

#[cfg(kani)]
mod proofs;

/// リストの関数。
pub static APIS: [Api; 4] = [
    api!(Kernel32, "InterlockedPushEntrySList", interlocked_push_entry_slist),
    api!(Kernel32, "InterlockedPopEntrySList", interlocked_pop_entry_slist),
    api!(Kernel32, "InterlockedFlushSList", interlocked_flush_slist),
    api!(Kernel32, "QueryDepthSList", query_depth_slist),
];

/// リストの頭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Head {
    /// 先頭の項目 (無ければ NULL)。
    first: Va,
    /// 項目の数。
    depth: u16,
    /// 最後の 2 バイト (入れても取っても変わらない)。
    count: u16,
}

impl Head {
    /// 8 バイトから読む。
    ///
    /// # 契約
    /// - 後: 先頭の 4 バイトが項目、次の 2 バイトが深さ、最後の 2 バイトが数 @kani(slist_push_pop)
    ///
    /// 篩型で絞らない: バイトはどの値でも (読むだけ)
    #[flux_rs::spec(fn([u8; _]) -> Head)]
    const fn of([n0, n1, n2, n3, d0, d1, c0, c1]: [u8; super::SLIST_HEADER]) -> Head {
        Head { first: Va::new(u32::from_le_bytes([n0, n1, n2, n3])), depth: u16::from_le_bytes([d0, d1]), count: u16::from_le_bytes([c0, c1]) }
    }

    /// 8 バイトにする。
    ///
    /// # 契約
    /// - 後: [`Head::of`] の逆 @kani(slist_push_pop)
    ///
    /// 篩型で絞らない: 頭はどの値でも (書くだけ)
    #[flux_rs::spec(fn(Head) -> [u8; _])]
    const fn bytes(self) -> [u8; super::SLIST_HEADER] {
        let [n0, n1, n2, n3] = self.first.get().to_le_bytes();
        let [d0, d1] = self.depth.to_le_bytes();
        let [c0, c1] = self.count.to_le_bytes();
        [n0, n1, n2, n3, d0, d1, c0, c1]
    }

    /// 項目 `entry` を先頭に入れた頭。
    ///
    /// # 契約
    /// - 拒む: 深さが 16 ビットを超えれば `None`
    /// - 後: 先頭が `entry`、深さが 1 増える @kani(slist_push_pop)
    const fn pushed(self, entry: Va) -> Option<Head> {
        match self.depth.checked_add(1) {
            Some(depth) => Some(Head { first: entry, depth, count: self.count }),
            None => None,
        }
    }

    /// 先頭の項目を取り、その次の項目 `next` を先頭にした頭。
    ///
    /// # 契約
    /// - 拒む: 深さが 0 (項目があるのに数が合わない頭) なら `None`
    /// - 後: 先頭が `next`、深さが 1 減る @kani(slist_push_pop)
    const fn popped(self, next: Va) -> Option<Head> {
        match self.depth.checked_sub(1) {
            Some(depth) => Some(Head { first: next, depth, count: self.count }),
            None => None,
        }
    }

    /// 全ての項目を取った頭。
    ///
    /// # 契約
    /// - 後: 先頭が NULL、深さが 0 @kani(slist_push_pop)
    const fn flushed(self) -> Head {
        Head { first: Va::new(0), depth: 0, count: self.count }
    }
}

/// `head` の頭を読む。
///
/// # 契約
/// - 拒む: 読めなければアクセス違反の返事
/// - 後: 頭の 8 バイトの [`Head`]
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
fn read(ctx: &mut Ctx<'_, '_, Kernel32>, head: Va) -> Result<Result<Head, Reply>, End> {
    Ok(ctx.read_or_raise::<[u8; super::SLIST_HEADER]>(head)?.map(Head::of))
}

/// # 契約
/// - 拒む: 頭か項目を読み書きできなければアクセス違反の返事。深さが 65535 の頭は `Unsupported`
/// - 後: 項目の次を今の先頭にし、項目を先頭にして、前の先頭 (無ければ NULL) を返す。最後のエラーは変えない (guest/slist.golden の push.*) @test(sake::guests slist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 項目へ書いた後で頭へ書けずに止まる
fn interlocked_push_entry_slist(ctx: &mut Ctx<'_, '_, Kernel32>, (head, entry): (Va, Va)) -> Result<Reply, End> {
    let old = match read(ctx, head)? {
        Ok(old) => old,
        Err(reply) => return Ok(reply),
    };
    let new = old.pushed(entry).ok_or(unsupported("InterlockedPushEntrySList", Kernel32Case::SListDepth))?;
    if let Err(reply) = ctx.write_or_raise(entry, &old.first.get().to_le_bytes())? {
        return Ok(reply);
    }
    Ok(ctx.write_or_raise(head, &new.bytes())?.err().unwrap_or(Reply::Return(old.first.get())))
}

/// # 契約
/// - 拒む: 頭か先頭の項目を読み書きできなければアクセス違反の返事。項目があるのに深さが 0 の頭は `Unsupported`
/// - 後: 先頭の項目を外して返す (項目の中は変えない)。空なら NULL を返して何も変えない。最後のエラーは変えない (guest/slist.golden の pop.*) @test(sake::guests slist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭へ書く途中で止まる
fn interlocked_pop_entry_slist(ctx: &mut Ctx<'_, '_, Kernel32>, (head,): (Va,)) -> Result<Reply, End> {
    let old = match read(ctx, head)? {
        Ok(old) => old,
        Err(reply) => return Ok(reply),
    };
    if old.first.get() == 0 {
        return Ok(Reply::Return(0));
    }
    let next = match ctx.read_or_raise::<[u8; 4]>(old.first)? {
        Ok(bytes) => Va::new(u32::from_le_bytes(bytes)),
        Err(reply) => return Ok(reply),
    };
    let new = old.popped(next).ok_or(unsupported("InterlockedPopEntrySList", Kernel32Case::SListDepth))?;
    Ok(ctx.write_or_raise(head, &new.bytes())?.err().unwrap_or(Reply::Return(old.first.get())))
}

/// # 契約
/// - 拒む: 頭を読み書きできなければアクセス違反の返事
/// - 後: 頭を空にして前の先頭の項目 (空なら NULL) を返す。項目の並びは変えない。最後のエラーは変えない (guest/slist.golden の flush・flush.empty) @test(sake::guests slist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 頭へ書く途中で止まる
fn interlocked_flush_slist(ctx: &mut Ctx<'_, '_, Kernel32>, (head,): (Va,)) -> Result<Reply, End> {
    let old = match read(ctx, head)? {
        Ok(old) => old,
        Err(reply) => return Ok(reply),
    };
    Ok(ctx.write_or_raise(head, &old.flushed().bytes())?.err().unwrap_or(Reply::Return(old.first.get())))
}

/// # 契約
/// - 拒む: 頭を読めなければアクセス違反の返事
/// - 後: 項目の数。最後のエラーは変えない (guest/slist.golden の depth) @test(sake::guests slist::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読むために借りるだけで何も変えない
fn query_depth_slist(ctx: &mut Ctx<'_, '_, Kernel32>, (head,): (Va,)) -> Result<Reply, End> {
    Ok(match read(ctx, head)? {
        Ok(head) => Reply::Return(u32::from(head.depth)),
        Err(reply) => reply,
    })
}
