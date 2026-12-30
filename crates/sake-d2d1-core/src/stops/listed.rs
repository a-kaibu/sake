//! 色の並びの色と外の塗り方を読む方法。

use sake_num::host_len;
use sake_vector::real::Real;
use sake_winapi::args::{ComObject, DataLength};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::step::{Answer, Halt};

use super::StopCollections;
use crate::cases::D2d1Case;
use crate::drawing::{put, refused};
use crate::figures::length;

/// 色を読む方法の借りる状態。
pub struct Listed<'a> {
    /// 色の並びの物。
    pub collections: &'a dyn StopCollections,
    /// 呼んだプログラムのメモリ。
    pub guest: Guest<'a>,
}

/// 番地 `this` の並びの色と、外の塗り方。
fn held(collections: &dyn StopCollections, this: ComObject) -> Result<(&[[u32; 5]], u32), Halt> {
    collections.listed(this.0).ok_or_else(|| refused(D2d1Case::NotObject))
}

/// 語の並びを番地 `out` に書いて 0 を答える。語が無ければ番地を見ない。
fn answered(guest: &mut Guest<'_>, out: Va, words: &[u32]) -> Result<Answer, Halt> {
    if !words.is_empty() {
        put(guest, out, words)?;
    }
    Ok(Answer::new(0))
}

/// ID2D1GradientStopCollection::GetGradientStopCount。
///
/// # 契約
/// - 拒む: 色の並びでない
/// - 後: 色の数 @test(sake_d2d1_core::stops::tests::colors_are_listed) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_gradient_stop_count(listed: Listed<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    length(held(listed.collections, this)?.0.len())
}

/// ID2D1GradientStopCollection::GetExtendMode。
///
/// # 契約
/// - 拒む: 色の並びでない
/// - 後: 範囲の外の塗り方 @test(sake_d2d1_core::stops::tests::colors_are_listed) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_extend_mode(listed: Listed<'_>, (this,): (ComObject,)) -> Result<Answer, Halt> {
    Ok(Answer::new(held(listed.collections, this)?.1))
}

/// ID2D1GradientStopCollection::GetGradientStops。
///
/// # 契約
/// - 拒む: 色の並びでないか、NULL の番地
/// - 後: 初めの `count` 色を順に書く。持つ色より後の欄は変えない @test(sake_d2d1_core::stops::tests::colors_are_listed) @test(sake::guests d2dbrush::the_default_host_matches_windows)
pub fn get_gradient_stops(mut listed: Listed<'_>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    let words: Vec<u32> = held(listed.collections, this)?.0.iter().take(host_len(count.0)).flatten().copied().collect();
    answered(&mut listed.guest, out, &words)
}

/// ID2D1GradientStopCollection1::GetGradientStops1。
///
/// # 契約
/// - 拒む: 色の並びでないか、NULL の番地
/// - 後: 初めの `count` 色を [`super::Made::shown`] で順に書く @test(sake_d2d1_core::stops::tests::colors_are_listed) @test(sake::guests d2dstops1::the_default_host_matches_windows)
pub fn get_gradient_stops1(mut listed: Listed<'_>, (this, out, count): (ComObject, Va, DataLength)) -> Result<Answer, Halt> {
    let made = listed.collections.made(this.0).ok_or_else(|| refused(D2d1Case::NotObject))?;
    let mut words = Vec::new();
    for [at, red, green, blue, alpha] in held(listed.collections, this)?.0.iter().take(host_len(count.0)) {
        words.push(*at);
        words.extend(made.shown([*red, *green, *blue, *alpha].map(Real::from_bits)).map(Real::bits));
    }
    answered(&mut listed.guest, out, &words)
}
