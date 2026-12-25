//! 筆の種類ごとの関数の共通の部分。
//!
//! Windows は筆の種類を確かめず、他の種類の筆を渡すと筆の外を読み書きして落ちるので、[`GdiplusCase::AnotherBrush`] で止める。

use crate::end::End;
use crate::guest::Va;
use crate::win::Reply;
use crate::win::api::unsupported;
use crate::win::cases::GdiplusCase;
use crate::win::ctx::Ctx;
use crate::win::gdiplus::Gdiplus;
use crate::win::gdiplus::brush::Brush;
use crate::win::gdiplus::brush::line::Line;
use crate::win::gdiplus::brush::path_gradient::PathGradient;
use crate::win::gdiplus::brush::texture::Texture;
use crate::win::gdiplus::objects;
use crate::win::gdiplus::status::Status;

/// 専用の関数を持つ筆の種類。
pub(super) trait Kind: Clone + Into<Brush> {
    /// 筆 `brush` の、この種類の中身。
    ///
    /// # 契約
    /// - 拒む: 他の種類の筆なら `None`
    /// - 後: この種類の筆の中身
    ///
    /// 篩型で絞らない: 整数を受け取らない
    #[flux_rs::spec(fn(&Brush) -> Option<&Self>)]
    fn part(brush: &Brush) -> Option<&Self>;
}

/// 種類と、筆の中の名前。
macro_rules! kinds {
    ($($kind:ident),+ $(,)?) => {
        $(impl Kind for $kind {
            fn part(brush: &Brush) -> Option<&Self> {
                if let Brush::$kind(part) = brush { Some(part) } else { None }
            }
        }

        impl From<$kind> for Brush {
            fn from(part: $kind) -> Brush {
                Brush::$kind(part)
            }
        })+
    };
}

kinds! {
    Line,
    PathGradient,
    Texture,
}

/// ポインタ `handle` の `K` の筆。
///
/// # 契約
/// - 拒む: [`objects::held_object`] の拒むもの、他の種類の筆なら `AnotherBrush`
/// - 後: NULL なら InvalidParameter、他はその筆の写し @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: なし
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<K>(&Ctx<Gdiplus>, &str, u32) -> Result<Result<K, Status>, End>)]
pub(super) fn held_kind<K: Kind>(ctx: &Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32) -> Result<Result<K, Status>, End> {
    match objects::held_object::<Brush>(ctx, api, handle)? {
        Ok(brush) => match K::part(&brush) {
            Some(part) => Ok(Ok(part.clone())),
            None => Err(unsupported(api, GdiplusCase::AnotherBrush)),
        },
        Err(status) => Ok(Err(status)),
    }
}

/// ポインタ `handle` の `K` の筆を `change` で変える。
///
/// 写しを変えてから書き戻すので、`change` が途中で拒んでも筆には何も残らない。
///
/// # 契約
/// - 拒む: [`held_kind`] と [`objects::held_mut`] の拒むもの
/// - 後: NULL なら InvalidParameter、`change` が拒めばその状態で筆は元のまま、他は変えて Ok @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 何も変えない
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<K, F>(&mut Ctx<Gdiplus>, &str, u32, F) -> Result<Reply, End>)]
pub(super) fn change_kind<K: Kind, F: FnOnce(&mut K) -> Result<(), Status>>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, change: F) -> Result<Reply, End> {
    let mut part = match held_kind::<K>(ctx, api, handle)? {
        Ok(part) => part,
        Err(status) => return Ok(status.reply()),
    };
    if let Err(status) = change(&mut part) {
        return Ok(status.reply());
    }
    match objects::held_mut::<Brush>(ctx, api, handle)? {
        Ok(brush) => {
            *brush = part.into();
            Ok(Status::Ok.reply())
        }
        Err(status) => Ok(status.reply()),
    }
}

/// ポインタ `handle` の`K` の筆についての `N` 個の 32 ビットの答え `ask` を `out` へ書く。
///
/// # 契約
/// - 拒む: [`held_kind`] の拒むもの、kome の失敗なら `End`
/// - 後: 筆か `out` が NULL なら InvalidParameter、他は答えを書いて Ok。書けなければ access violation @test(sake::guests gdipline::the_default_host_matches_windows)
/// - 変える: ctx
/// - 失敗: 変えうる ctx — 答えを書く途中で止まる
///
/// 篩型で絞らない: ポインタはゲストの値でどの値でも
#[flux_rs::spec(fn<K>(&mut Ctx<Gdiplus>, &str, u32, Va, fn(&K) -> [u32; _]) -> Result<Reply, End>)]
pub(super) fn tell_kind<K: Kind, const N: usize>(ctx: &mut Ctx<'_, '_, Gdiplus>, api: &'static str, handle: u32, out: Va, ask: fn(&K) -> [u32; N]) -> Result<Reply, End> {
    if out.get() == 0 {
        return Ok(Status::InvalidParameter.reply());
    }
    let words = match held_kind::<K>(ctx, api, handle)? {
        Ok(part) => ask(&part).map(u32::to_le_bytes),
        Err(status) => return Ok(status.reply()),
    };
    Ok(ctx.write_or_raise(out, words.as_flattened())?.err().unwrap_or(Status::Ok.reply()))
}
