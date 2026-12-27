//! ホストの画面へ渡す転送。

use super::*;

/// 確かめた矩形と効果の転送。
#[derive(Clone, Copy)]
pub(in crate::ddraw) struct Sent {
    pub(in crate::ddraw) from: Rect,
    pub(in crate::ddraw) to: Rect,
    pub(in crate::ddraw) mirror: Mirror,
    pub(in crate::ddraw) key: Option<u32>,
}

/// 写さない理由を API の答えにする。
///
/// # 契約
/// - 拒む: 実機の答えを測れない使い方は `End`
/// - 後: 実機の返すエラー @test(sake::guests ddblocks::the_default_host_matches_windows)
pub(in crate::ddraw) fn refused(api: &'static str, refusal: Refusal) -> Result<Reply, End> {
    match refusal {
        Refusal::Answer(error) => Ok(Reply::Return(error)),
        Refusal::Unmeasured(case) => Err(unsupported(api, case)),
    }
}

/// 面 `source` から面 `this` へ、[`between::way`] の決めた写し方で写す。
///
/// # 契約
/// - 前: 転送元の矩形は面の中にあり、転送先の矩形は空でない
/// - 拒む: [`between::way`] の拒むエラーと使い方、ビデオメモリの写しの面 (DuplicateSurface) は E_FAIL、`copy` と `to_primary` の拒むものなら `End`
/// - 後: Lock も DC も残らない面なら、断るときも転送先の一意さの数を一つ増やす @test(sake::guests ddunique::the_default_host_matches_windows)。主面ならクリッパのウィンドウへ、ほかなら面へ写して DD_OK @test(sake::guests ddcross::the_default_host_matches_windows) @test(sake::guests ddblocks::the_default_host_matches_windows)
#[flux_rs::spec(fn(&mut Ctx<Ddraw>, &str, (u32, u32), Sent, &Clip) -> Result<Reply, End>)]
pub(in crate::ddraw) fn hand_over(ctx: &mut Ctx<'_, '_, Ddraw>, api: &'static str, (this, source): (u32, u32), sent: Sent, clip: &Clip) -> Result<Reply, End> {
    let Sent { from, to, mirror, key } = sent;
    let (target, origin) = (surface(ctx.dll(), api, this)?, surface(ctx.dll(), api, source)?);
    let (onto, side) = (Side::of(target), Side::of(origin));
    let ((width, height), (wide, high)) = (from.size(), to.size());
    let fold = if this != source || from.overlap(to).is_none() || high <= height {
        Fold::Apart
    } else if height > 1 && (wide == width || (wide > width && width > 1)) {
        Fold::Over
    } else {
        Fold::Other
    };
    let shape = Shape {
        level: from.size() == to.size(),
        whole: from == origin.plane.bounds(),
        aligned: cornered(from) && cornered(to),
        keyed: key.is_some(),
        mirrored: mirror != Mirror::default(),
        fold,
    };
    let window = matches!(clip, Clip::Window);
    let way = match if window { between::window(&side, shape) } else { between::way(&onto, &side, shape) } {
        Ok(way) => way,
        Err(refusal) => return refused(api, refusal),
    };
    if lent(target) || lent(origin) {
        return Ok(Reply::Return(E_FAIL));
    }
    let plain = Transfer::plain(from, to);
    let transfer = match way {
        Way::Units => {
            units(ctx, api, (this, source), from, to)?;
            return Ok(Reply::Return(DD_OK));
        }
        Way::Pixels => Transfer { key: key.map(|low| Key::Whole(side.format.keyed(low))), mirror, ..plain },
        Way::Device { means, tint } => {
            let key = match key {
                Some(low) => Some(Key::device(side.format, onto.format, low).ok_or(state("表示装置の読まない形式のキー"))?),
                None => None,
            };
            Transfer { key, means, tint, ..plain }
        }
        Way::Window { tint, mirrors } => Transfer { mirror: if mirrors { mirror } else { Mirror::default() }, means: Means::Window, tint, ..plain },
        Way::Nothing => return Ok(Reply::Return(DD_OK)),
    };
    if window {
        to_primary(ctx, this, source, transfer)?;
    } else {
        copy(ctx, api, this, source, transfer, clip)?;
    }
    Ok(Reply::Return(DD_OK))
}
