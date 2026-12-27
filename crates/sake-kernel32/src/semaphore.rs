//! セマフォ (kernel32 の `CreateSemaphore*`・`OpenSemaphore*`。合図する `ReleaseSemaphore` の処理は [`sake_kernel32_core::wait::signals`])。作る・開く・閉じる規則は
//! [`sake::win::kernel32::named`] にある。

use sake::win::portable::SecurityIn;
use sake::end::End;
use sake::win::Reply;
use sake::win::args::{AccessMask, Ansi, Bool32, Flags, Number, TextIn, Wide};
use sake::win::api::{Api, api};
use sake::win::ctx::Ctx;
use sake::win::error::WinError;
use sake_kernel32_core::wait::signals::release_semaphore;
use crate::event::signaling;
use sake::win::kernel32::Kernel32;
use crate::named::Recipe;
use crate::objects::NameIn;
use sake::win::kernel32::rights::Kind;

/// セマフォの関数。
pub static APIS: [Api; 7] = [
    api!(Kernel32, "CreateSemaphoreA", create_semaphore_a),
    api!(Kernel32, "CreateSemaphoreW", portable create_semaphore_w),
    api!(Kernel32, "CreateSemaphoreExA", create_semaphore_ex_a),
    api!(Kernel32, "CreateSemaphoreExW", create_semaphore_ex_w),
    api!(Kernel32, "OpenSemaphoreA", open_semaphore_a),
    api!(Kernel32, "OpenSemaphoreW", open_semaphore_w),
    api!(Kernel32, "ReleaseSemaphore", pure(signaling) release_semaphore),
];

/// `CreateSemaphoreA`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 始めの数 `first`・最大の数 `most` のセマフォの [`named::create_whole`] の答え (名前は既定の ANSI コードページ) @test(sake::guests semname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Number, Number, TextIn<Ansi>)) -> Result<Reply, End>)]
fn create_semaphore_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, first, most, name): (SecurityIn, Number, Number, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateSemaphoreA", (security, name.into()), Recipe::Semaphore { first: first.0, most: most.0 })
}

/// `CreateSemaphoreW`。
///
/// # 契約
/// - 拒む: [`named::create_whole`] の拒むもの
/// - 後: 始めの数 `first`・最大の数 `most` のセマフォの [`named::create_whole`] の答え (名前は UTF-16) @test(sake::guests syncw::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create_whole`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Number, Number, TextIn<Wide>)) -> Result<Reply, End>)]
fn create_semaphore_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, first, most, name): (SecurityIn, Number, Number, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::create_whole(ctx, "CreateSemaphoreW", (security, name.into()), Recipe::Semaphore { first: first.0, most: most.0 })
}

/// `CreateSemaphoreExA`。
///
/// # 契約
/// - 拒む: [`create_ex`] の拒むもの
/// - 後: [`create_ex`] の答え (名前は既定の ANSI コードページ) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create_ex`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Number, Number, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_semaphore_ex_a(ctx: &mut Ctx<'_, '_, Kernel32>, (security, first, most, name, flags, access): (SecurityIn, Number, Number, TextIn<Ansi>, Flags, AccessMask)) -> Result<Reply, End> {
    create_ex(ctx, "CreateSemaphoreExA", (security, name.into()), Recipe::Semaphore { first: first.0, most: most.0 }, (flags, access))
}

/// `CreateSemaphoreExW`。
///
/// # 契約
/// - 拒む: [`create_ex`] の拒むもの
/// - 後: [`create_ex`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`create_ex`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (SecurityIn, Number, Number, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End>)]
fn create_semaphore_ex_w(ctx: &mut Ctx<'_, '_, Kernel32>, (security, first, most, name, flags, access): (SecurityIn, Number, Number, TextIn<Wide>, Flags, AccessMask)) -> Result<Reply, End> {
    create_ex(ctx, "CreateSemaphoreExW", (security, name.into()), Recipe::Semaphore { first: first.0, most: most.0 }, (flags, access))
}

/// 旗 `flags` と権利 `access` のセマフォ `recipe` を作る (CreateSemaphoreEx)。
///
/// # 契約
/// - 拒む: [`named::create`] の拒むもの
/// - 後: 0 でない旗は ERROR_INVALID_PARAMETER で NULL、他は [`named::create`] の答え @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::create`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, &str, (SecurityIn, NameIn), Recipe, (Flags, AccessMask)) -> Result<Reply, End>)]
fn create_ex(ctx: &mut Ctx<'_, '_, Kernel32>, api: &'static str, place: (SecurityIn, NameIn), recipe: Recipe, (flags, access): (Flags, AccessMask)) -> Result<Reply, End> {
    if flags.0 != 0 {
        return ctx.fail(WinError::INVALID_PARAMETER, 0);
    }
    crate::named::create(ctx, api, place, recipe, access)
}

/// `OpenSemaphoreA`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: セマフォの [`named::open`] の答え (名前は既定の ANSI コードページ) @test(sake::guests semname::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End>)]
fn open_semaphore_a(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Ansi>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenSemaphoreA", Kind::Semaphore, (access, inherit, name.into()))
}

/// `OpenSemaphoreW`。
///
/// # 契約
/// - 拒む: [`named::open`] の拒むもの
/// - 後: セマフォの [`named::open`] の答え (名前は UTF-16) @test(sake::guests syncex::the_default_host_matches_windows)
/// - 失敗: 変えうる ctx — [`named::open`] の失敗
#[flux_rs::spec(fn(&mut Ctx<Kernel32>, (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End>)]
fn open_semaphore_w(ctx: &mut Ctx<'_, '_, Kernel32>, (access, inherit, name): (AccessMask, Bool32, TextIn<Wide>)) -> Result<Reply, End> {
    crate::named::open(ctx, "OpenSemaphoreW", Kind::Semaphore, (access, inherit, name.into()))
}
