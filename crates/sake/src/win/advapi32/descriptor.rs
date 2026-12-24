//! セキュリティ記述子 (advapi32 の `InitializeSecurityDescriptor`・`SetSecurityDescriptorDacl`・`GetSecurityDescriptorOwner` など)。
//!
//! 記述子は 20 バイトの頭 (版・0・制御の旗・所有者・組・システムの一覧・許可の一覧) で、欄は番地か、自分に続く形 (SE_SELF_RELATIVE)
//! なら記述子の先頭からの距離。答えは Windows 実機 (guest/acls.golden) のとおり。

#[cfg(kani)]
mod proofs;

use crate::win::args::{Bool32, Revision};
use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::abi::{self, Guest};
use crate::win::advapi32::Advapi32;
use crate::win::advapi32::acl::valid_acl;
use crate::win::advapi32::sid::memory::{bytes_needed, part_count, read_valid};
use crate::win::api::{Api, FALSE, TRUE, api};
use crate::win::ctx::Ctx;
use crate::win::error::WinError;

/// セキュリティ記述子の関数。
pub static APIS: [Api; 11] = [
    api!(Advapi32, "GetSecurityDescriptorControl", typed get_security_descriptor_control),
    api!(Advapi32, "GetSecurityDescriptorDacl", typed get_security_descriptor_dacl),
    api!(Advapi32, "GetSecurityDescriptorGroup", typed get_security_descriptor_group),
    api!(Advapi32, "GetSecurityDescriptorLength", typed get_security_descriptor_length),
    api!(Advapi32, "GetSecurityDescriptorOwner", typed get_security_descriptor_owner),
    api!(Advapi32, "InitializeSecurityDescriptor", typed initialize_security_descriptor),
    api!(Advapi32, "IsValidSecurityDescriptor", typed is_valid_security_descriptor),
    api!(Advapi32, "SetSecurityDescriptorDacl", typed set_security_descriptor_dacl),
    api!(Advapi32, "SetSecurityDescriptorGroup", typed set_security_descriptor_group),
    api!(Advapi32, "SetSecurityDescriptorOwner", typed set_security_descriptor_owner),
    api!(Advapi32, "SetSecurityDescriptorSacl", typed set_security_descriptor_sacl),
];

/// 記述子の版 (SECURITY_DESCRIPTOR_REVISION)。
const REVISION: u8 = 1;
/// SE_OWNER_DEFAULTED。
const OWNER_DEFAULTED: u16 = 0x0001;
/// SE_GROUP_DEFAULTED。
const GROUP_DEFAULTED: u16 = 0x0002;
/// SE_SELF_RELATIVE。
const SELF_RELATIVE: u16 = 0x8000;
/// 頭の大きさ。
const HEAD: u32 = 20;

/// 一覧の欄。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum List {
    /// 許可の一覧。
    Dacl,
    /// システムの一覧。
    Sacl,
}

impl List {
    /// 一覧があるの旗 (SE_DACL_PRESENT・SE_SACL_PRESENT)。
    ///
    /// # 契約
    /// - 後: 欄ごとの旗 @kani(descriptor_heads)
    ///
    /// 篩型で絞らない: 旗は 4 通りの定数で、ビットごとの演算だけに使う
    #[flux_rs::spec(fn(Self) -> u16)]
    const fn present(self) -> u16 {
        match self {
            List::Dacl => 0x0004,
            List::Sacl => 0x0010,
        }
    }

    /// 一覧を既定から取ったの旗 (SE_DACL_DEFAULTED・SE_SACL_DEFAULTED)。
    ///
    /// # 契約
    /// - 後: 欄ごとの旗 @kani(descriptor_heads)
    ///
    /// 篩型で絞らない: 旗は 4 通りの定数で、ビットごとの演算だけに使う
    #[flux_rs::spec(fn(Self) -> u16)]
    const fn defaulted(self) -> u16 {
        match self {
            List::Dacl => 0x0008,
            List::Sacl => 0x0020,
        }
    }
}

/// 記述子の頭。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Head {
    /// 版。
    revision: u8,
    /// 版の後の 1 バイト (資源の管理者の旗。読み書きで変えない)。
    extra: u8,
    /// 制御の旗。
    control: u16,
    /// 所有者の SID。
    owner: u32,
    /// 組の SID。
    group: u32,
    /// システムの一覧。
    sacl: u32,
    /// 許可の一覧。
    dacl: u32,
}

impl Head {
    /// 20 バイトの頭を読む。
    ///
    /// # 契約
    /// - 後: 欄ごとの値 @kani(descriptor_heads) @test(sake::guests acls::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 欄はゲストの値で、どの値もとる
    #[flux_rs::spec(fn([u8; 20]) -> Self)]
    const fn read(bytes: [u8; 20]) -> Head {
        let [revision, extra, c0, c1, o0, o1, o2, o3, g0, g1, g2, g3, s0, s1, s2, s3, d0, d1, d2, d3] = bytes;
        Head {
            revision,
            extra,
            control: u16::from_le_bytes([c0, c1]),
            owner: u32::from_le_bytes([o0, o1, o2, o3]),
            group: u32::from_le_bytes([g0, g1, g2, g3]),
            sacl: u32::from_le_bytes([s0, s1, s2, s3]),
            dacl: u32::from_le_bytes([d0, d1, d2, d3]),
        }
    }

    /// 頭の 20 バイト。
    ///
    /// # 契約
    /// - 後: [`Head::read`] で元に戻るバイト @kani(descriptor_heads) @test(sake::guests acls::the_default_host_matches_windows)
    #[flux_rs::spec(fn(Self) -> [u8; 20])]
    const fn bytes(self) -> [u8; 20] {
        let [c0, c1] = self.control.to_le_bytes();
        let [o0, o1, o2, o3] = self.owner.to_le_bytes();
        let [g0, g1, g2, g3] = self.group.to_le_bytes();
        let [s0, s1, s2, s3] = self.sacl.to_le_bytes();
        let [d0, d1, d2, d3] = self.dacl.to_le_bytes();
        [self.revision, self.extra, c0, c1, o0, o1, o2, o3, g0, g1, g2, g3, s0, s1, s2, s3, d0, d1, d2, d3]
    }

    /// 欄 `field` の値の指す番地。記述子の番地は `at`。
    ///
    /// # 契約
    /// - 後: 0 は 0。自分に続く形なら `at` からの距離、他は番地そのもの @kani(descriptor_fields) @test(sake::guests acls::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32, u32) -> u32)]
    const fn target(&self, at: u32, field: u32) -> u32 {
        if field == 0 || self.control & SELF_RELATIVE == 0 { field } else { at.wrapping_add(field) }
    }

    /// 一覧 `list` の指す番地 (無ければ `None`、NULL の一覧は 0)。
    ///
    /// # 契約
    /// - 拒む: 一覧があるの旗が無ければ `None`
    /// - 後: 欄の [`Head::target`] @kani(descriptor_fields) @test(sake::guests acls::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(&Self, u32, List) -> Option<u32>)]
    const fn list(&self, at: u32, list: List) -> Option<u32> {
        if self.control & list.present() == 0 {
            return None;
        }
        Some(self.target(
            at,
            match list {
                List::Dacl => self.dacl,
                List::Sacl => self.sacl,
            },
        ))
    }

    /// 一覧 `list` を置いた頭。`acl` が `None` なら一覧が無い。
    ///
    /// # 契約
    /// - 後: 無いなら一覧があるの旗だけを消し、欄と既定の旗は残す。あれば旗を立てて欄を書き、既定の旗を `defaulted` にする @kani(descriptor_fields) @test(sake::guests acls::the_default_host_matches_windows)
    ///
    /// 篩型で絞らない: 番地はどの値でも (32 ビットの空間全体)
    #[flux_rs::spec(fn(Self, List, Option<u32>, bool) -> Self)]
    const fn with_list(self, list: List, acl: Option<u32>, defaulted: bool) -> Head {
        let Some(acl) = acl else { return Head { control: self.control & !list.present(), ..self } };
        let head = Head { control: marked(self.control | list.present(), list.defaulted(), defaulted), ..self };
        match list {
            List::Dacl => Head { dacl: acl, ..head },
            List::Sacl => Head { sacl: acl, ..head },
        }
    }
}

/// 旗 `control` の `bit` を `on` にした値。
///
/// # 契約
/// - 後: `bit` だけを立てるか消した値 @kani(descriptor_fields)
///
/// 篩型で絞らない: 旗はどの値でも (ビットごとの演算だけ)
#[flux_rs::spec(fn(u16, u16, bool) -> u16)]
const fn marked(control: u16, bit: u16, on: bool) -> u16 {
    if on { control | bit } else { control & !bit }
}

/// 長さ `length` に、4 の倍数に切り上げた `size` を足す。
///
/// # 契約
/// - 後: 4 の倍数に切り上げた大きさとの和 @kani(descriptor_fields) @test(sake::guests acls::the_default_host_matches_windows)
///
/// 篩型で絞らない: 大きさはどの値でも (SID と一覧の大きさは 64 KiB までで、和は溢れない)
#[flux_rs::spec(fn(u32, u32) -> u32)]
const fn padded(length: u32, size: u32) -> u32 {
    length.saturating_add(size.saturating_add(3) & !3)
}

/// 記述子 `at` の頭を読み、版を確かめる。
///
/// # 契約
/// - 拒む: 触れなければ access violation、版が 1 でなければ ERROR_UNKNOWN_REVISION で FALSE の返事。kome の失敗は `End`
/// - 後: 版 1 の頭 @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Result<Head, Reply>, End>)]
fn known_head(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<Result<Head, Reply>, End> {
    let head = match ctx.read_or_raise::<[u8; 20]>(at)? {
        Ok(bytes) => Head::read(bytes),
        Err(reply) => return Ok(Err(reply)),
    };
    if head.revision != REVISION {
        return ctx.fail(WinError::UNKNOWN_REVISION, FALSE).map(Err);
    }
    Ok(Ok(head))
}

/// 記述子 `at` の頭を読み、番地で指す形の書き換えられる記述子かを確かめる。
///
/// # 契約
/// - 拒む: [`known_head`] の返事と、自分に続く形なら ERROR_INVALID_SECURITY_DESCR で FALSE の返事。kome の失敗は `End`
/// - 後: 番地で指す形の頭 @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<Result<Head, Reply>, End>)]
fn settable_head(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<Result<Head, Reply>, End> {
    match known_head(ctx, at)? {
        Ok(head) if head.control & SELF_RELATIVE != 0 => ctx.fail(WinError::INVALID_SECURITY_DESCR, FALSE).map(Err),
        other => Ok(other),
    }
}

/// 番地と値の組を順に書く。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 全てを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 前の値を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, &[(Va, u32)]) -> Result<Reply, End>)]
fn answer(ctx: &mut Ctx<'_, '_, Advapi32>, values: &[(Va, u32)]) -> Result<Reply, End> {
    for (out, value) in values {
        if let Err(reply) = ctx.write_or_raise(*out, &value.to_le_bytes())? {
            return Ok(reply);
        }
    }
    Ok(Reply::Return(TRUE))
}

/// 記述子 `at` へ頭 `head` を書く。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 20 バイトを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va, Head) -> Result<Reply, End>)]
fn put_head(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va, head: Head) -> Result<Reply, End> {
    if let Err(reply) = ctx.write_or_raise(at, &head.bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 版が 1 でなければ何も書かずに ERROR_UNKNOWN_REVISION で FALSE。1 なら版の他が全て 0 の 20 バイトを書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Revision)) -> Result<Reply, End>)]
fn initialize_security_descriptor(ctx: &mut Ctx<'_, '_, Advapi32>, (at, revision): (Va, Revision)) -> Result<Reply, End> {
    if revision.0 != u32::from(REVISION) {
        return ctx.fail(WinError::UNKNOWN_REVISION, FALSE);
    }
    put_head(ctx, at, Head { revision: REVISION, extra: 0, control: 0, owner: 0, group: 0, sacl: 0, dacl: 0 })
}

/// # 契約
/// - 拒む: [`settable_head`] の返事
/// - 後: SID を確かめずに所有者の欄を書き、既定の旗を `defaulted` が 0 でないかにして TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Bool32)) -> Result<Reply, End>)]
fn set_security_descriptor_owner(ctx: &mut Ctx<'_, '_, Advapi32>, (at, sid, defaulted): (Va, Va, Bool32)) -> Result<Reply, End> {
    match settable_head(ctx, at)? {
        Ok(head) => put_head(ctx, at, Head { owner: sid.get(), control: marked(head.control, OWNER_DEFAULTED, defaulted.0 != 0), ..head }),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`known_head`] の返事と、触れない番地は access violation の返事
/// - 後: 所有者の番地 (無ければ 0) と既定の旗 (0 か 1) を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn get_security_descriptor_owner(ctx: &mut Ctx<'_, '_, Advapi32>, (at, sid, defaulted): (Va, Va, Va)) -> Result<Reply, End> {
    match known_head(ctx, at)? {
        Ok(head) => answer(ctx, &[(sid, head.target(at.get(), head.owner)), (defaulted, u32::from(head.control & OWNER_DEFAULTED != 0))]),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`settable_head`] の返事
/// - 後: SID を確かめずに組の欄を書き、既定の旗を `defaulted` が 0 でないかにして TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Bool32)) -> Result<Reply, End>)]
fn set_security_descriptor_group(ctx: &mut Ctx<'_, '_, Advapi32>, (at, sid, defaulted): (Va, Va, Bool32)) -> Result<Reply, End> {
    match settable_head(ctx, at)? {
        Ok(head) => put_head(ctx, at, Head { group: sid.get(), control: marked(head.control, GROUP_DEFAULTED, defaulted.0 != 0), ..head }),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`known_head`] の返事と、触れない番地は access violation の返事
/// - 後: 組の番地 (無ければ 0) と既定の旗 (0 か 1) を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 番地を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn get_security_descriptor_group(ctx: &mut Ctx<'_, '_, Advapi32>, (at, sid, defaulted): (Va, Va, Va)) -> Result<Reply, End> {
    match known_head(ctx, at)? {
        Ok(head) => answer(ctx, &[(sid, head.target(at.get(), head.group)), (defaulted, u32::from(head.control & GROUP_DEFAULTED != 0))]),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`settable_head`] の返事
/// - 後: 許可の一覧を確かめずに [`Head::with_list`] の頭を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Bool32, Va, Bool32)) -> Result<Reply, End>)]
fn set_security_descriptor_dacl(ctx: &mut Ctx<'_, '_, Advapi32>, (at, present, acl, defaulted): (Va, Bool32, Va, Bool32)) -> Result<Reply, End> {
    match settable_head(ctx, at)? {
        Ok(head) => put_head(ctx, at, head.with_list(List::Dacl, (present.0 != 0).then_some(acl.get()), defaulted.0 != 0)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`settable_head`] の返事
/// - 後: システムの一覧を確かめずに [`Head::with_list`] の頭を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Bool32, Va, Bool32)) -> Result<Reply, End>)]
fn set_security_descriptor_sacl(ctx: &mut Ctx<'_, '_, Advapi32>, (at, present, acl, defaulted): (Va, Bool32, Va, Bool32)) -> Result<Reply, End> {
    match settable_head(ctx, at)? {
        Ok(head) => put_head(ctx, at, head.with_list(List::Sacl, (present.0 != 0).then_some(acl.get()), defaulted.0 != 0)),
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: [`known_head`] の返事と、触れない番地は access violation の返事
/// - 後: 許可の一覧があれば一覧の番地 (NULL の一覧は 0)・1・既定の旗 (0 か 1) を、無ければ 0 と 0 を書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 途中まで書いて止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va, Va)) -> Result<Reply, End>)]
fn get_security_descriptor_dacl(ctx: &mut Ctx<'_, '_, Advapi32>, (at, present, acl, defaulted): (Va, Va, Va, Va)) -> Result<Reply, End> {
    match known_head(ctx, at)? {
        Ok(head) => {
            let default = (defaulted, u32::from(head.control & List::Dacl.defaulted() != 0));
            match head.list(at.get(), List::Dacl) {
                Some(list) => answer(ctx, &[(acl, list), (present, TRUE), default]),
                None => answer(ctx, &[(present, FALSE), (defaulted, FALSE)]),
            }
        }
        Err(reply) => Ok(reply),
    }
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 版を 32 ビットで書く。版が 1 でなければ旗を書かずに ERROR_UNKNOWN_REVISION で FALSE、1 なら旗を 16 ビットで書いて TRUE (最後のエラーは変えない) @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 版を書いた後で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va, Va, Va)) -> Result<Reply, End>)]
fn get_security_descriptor_control(ctx: &mut Ctx<'_, '_, Advapi32>, (at, control, revision): (Va, Va, Va)) -> Result<Reply, End> {
    let head = match ctx.read_or_raise::<[u8; 20]>(at)? {
        Ok(bytes) => Head::read(bytes),
        Err(reply) => return Ok(reply),
    };
    if let Err(reply) = ctx.write_or_raise(revision, &u32::from(head.revision).to_le_bytes())? {
        return Ok(reply);
    }
    if head.revision != REVISION {
        return ctx.fail(WinError::UNKNOWN_REVISION, FALSE);
    }
    if let Err(reply) = ctx.write_or_raise(control, &head.control.to_le_bytes())? {
        return Ok(reply);
    }
    Ok(Reply::Return(TRUE))
}

/// 番地 `sid` の SID の長さ (NULL なら 0)。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 部分の数から決まる長さ @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, u32) -> Result<Result<u32, Reply>, End>)]
fn sid_room(ctx: &mut Ctx<'_, '_, Advapi32>, sid: u32) -> Result<Result<u32, Reply>, End> {
    if sid == 0 {
        return Ok(Ok(0));
    }
    Ok(part_count(ctx, Va::new(sid))?.map(bytes_needed))
}

/// 番地 `acl` の一覧の頭に書いた大きさ (無いか NULL なら 0)。
///
/// # 契約
/// - 拒む: 触れない番地は access violation の返事。kome の失敗は `End`
/// - 後: 頭の大きさの欄 @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: 番地はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Option<u32>) -> Result<Result<u32, Reply>, End>)]
fn list_room(ctx: &mut Ctx<'_, '_, Advapi32>, acl: Option<u32>) -> Result<Result<u32, Reply>, End> {
    let Some(acl) = acl.filter(|acl| *acl != 0) else { return Ok(Ok(0)) };
    Ok(ctx.read_or_raise::<[u8; 2]>(Va::new(acl).wrapping_add(2))?.map(|size| u32::from(u16::from_le_bytes(size))))
}

/// # 契約
/// - 拒む: 触れない番地は access violation の返事
/// - 後: 頭の 20 バイトに、NULL でない所有者と組の SID の長さと、ある NULL でない一覧の頭の大きさ (4 の倍数に切り上げる) を足した値。版と中身は確かめず、最後のエラーは変えない @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va,)) -> Result<Reply, End>)]
fn get_security_descriptor_length(ctx: &mut Ctx<'_, '_, Advapi32>, (at,): (Va,)) -> Result<Reply, End> {
    // 制御の旗から読む。
    if let Err(reply) = ctx.read_or_raise::<[u8; 2]>(at.wrapping_add(2))? {
        return Ok(reply);
    }
    let head = match ctx.read_or_raise::<[u8; 20]>(at)? {
        Ok(bytes) => Head::read(bytes),
        Err(reply) => return Ok(reply),
    };
    let mut length = HEAD;
    for sid in [head.target(at.get(), head.owner), head.target(at.get(), head.group)] {
        let size = match sid_room(ctx, sid)? {
            Ok(size) => size,
            Err(reply) => return Ok(reply),
        };
        length = padded(length, size);
    }
    for list in [List::Sacl, List::Dacl] {
        let size = match list_room(ctx, head.list(at.get(), list))? {
            Ok(size) => size,
            Err(reply) => return Ok(reply),
        };
        length = padded(length, size);
    }
    Ok(Reply::Return(length))
}

/// # 契約
/// - 拒む: 一覧の項目の中身による一覧は `Unsupported`
/// - 後: 版が 1 で、NULL でない所有者と組が正しい SID で、ある NULL でない一覧が正しければ TRUE (最後のエラーは変えない)。他は (NULL も読めない記述子も) ERROR_INVALID_SECURITY_DESCR で FALSE @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 最後のエラーを書く途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, (Va,)) -> Result<Reply, End>)]
fn is_valid_security_descriptor(ctx: &mut Ctx<'_, '_, Advapi32>, (at,): (Va,)) -> Result<Reply, End> {
    if holds(ctx, at)? { Ok(Reply::Return(TRUE)) } else { ctx.fail(WinError::INVALID_SECURITY_DESCR, FALSE) }
}

/// 記述子 `at` が正しいか。
///
/// # 契約
/// - 拒む: 一覧の項目の中身による一覧は `Unsupported`、kome の失敗は `End`
/// - 後: 版・所有者・組・二つの一覧の全てが正しければ真 @test(sake::guests acls::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 読む途中で止まる
///
/// 篩型で絞らない: ゲストの API の引数はどの値でも (受け取って処理するだけ)
#[flux_rs::spec(fn(&mut Ctx<Advapi32>, Va) -> Result<bool, End>)]
fn holds(ctx: &mut Ctx<'_, '_, Advapi32>, at: Va) -> Result<bool, End> {
    let Ok(bytes) = abi::read_value::<[u8; 20]>(ctx.process(), ctx.env(), at).or_fault()? else { return Ok(false) };
    let head = Head::read(bytes);
    if head.revision != REVISION {
        return Ok(false);
    }
    for sid in [head.target(at.get(), head.owner), head.target(at.get(), head.group)] {
        if sid != 0 && read_valid(ctx, Va::new(sid))?.is_none() {
            return Ok(false);
        }
    }
    for list in [List::Dacl, List::Sacl] {
        if let Some(acl) = head.list(at.get(), list).filter(|acl| *acl != 0)
            && valid_acl(ctx, "IsValidSecurityDescriptor", Va::new(acl))?.is_none()
        {
            return Ok(false);
        }
    }
    Ok(true)
}
