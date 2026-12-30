//! ID2D1RenderTarget::BeginDraw。

use super::*;

/// ID2D1RenderTarget::BeginDraw。
pub struct BeginDraw;

impl Operation for BeginDraw {
    type Args = (ComObject,);
    type State<'a> = Framing<'a>;
    type Ask = Drawn;
    type Next = Framed;

    /// # 契約
    /// - 拒む: 描画先でない
    /// - 後: ロックの無い WIC の描画先はビットマップの GetSize から、描いていない DC の描画先は DC の画素を写してから描き始める @test(sake_d2d1_core::frames::tests::a_frame_begins_and_swaps_the_parameters) @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dwictarget::the_default_host_matches_windows)
    fn start(mut framing: Framing<'_>, (this,): Self::Args) -> Stepped {
        let held = target(&mut framing, this.0)?;
        if let Place::Wic { source, held: None, .. } = held.place
            && !held.scene.drawing()
        {
            let params = (held.params != 0 && held.params != held.cached).then_some([held.params, held.cached]);
            if let Some([new, _]) = params {
                held.cached = new;
            }
            return locking(&mut framing, wictarget::Call::Size(source), Framed::Locking { this: this.0, step: Beginning::Sized { source }, params });
        }
        if !held.scene.drawing() && matches!(held.place, Place::Dc { .. }) {
            return Ok(Step::Ask(Drawn::Load(this.0), Framed::Loaded(this.0)));
        }
        began(&mut framing, this.0)
    }

    /// # 契約
    /// - 拒む: 測っていない戻り (`UnmeasuredSource`)
    /// - 後: 次の呼び出しか、描き始めの終わり @test(sake::guests d2dwictarget::the_default_host_matches_windows)
    fn resume(mut framing: Framing<'_>, next: Framed, returned: Returned) -> Stepped {
        match next {
            Framed::Loaded(this) => began(&mut framing, this),
            Framed::Locking { this, step, params } => {
                let begun = wictarget::begun(step, returned.value, &returned.blocks).map_err(|_| refused(D2d1Case::UnmeasuredSource))?;
                match begun {
                    wictarget::Begin::Ask(call, step) => locking(&mut framing, call, Framed::Locking { this, step, params }),
                    wictarget::Begin::Load(held) => {
                        load(&mut framing, this, held)?;
                        finish(&mut framing, params)
                    }
                    wictarget::Begin::Fail(code) => {
                        target(&mut framing, this)?.record(code);
                        finish(&mut framing, params)
                    }
                }
            }
            Framed::Counting { rest, answer } => counting(&mut framing, rest, answer),
            Framed::Flushing { .. } | Framed::Tagging(_) | Framed::Ending { .. } | Framed::Closed(_) | Framed::Given(_) | Framed::Shown(_) => Err(refused(D2d1Case::NotObject)),
        }
    }
}

/// WIC のビットマップの方法を呼び、戻ったら `next` を続ける。
fn locking(framing: &mut Framing<'_>, call: wictarget::Call, next: Framed) -> Stepped {
    Ok(Step::Ask(Drawn::Call(wictarget::invoke(&mut framing.guest, call)?), next))
}

/// 描き始める。使う描画の設定が替わっていれば、参照を替える。
fn began(framing: &mut Framing<'_>, this: u32) -> Stepped {
    let held = target(framing, this)?;
    held.scene.begin(held.state.tags);
    if matches!(held.place, Place::Dc { dc: 0, .. }) {
        held.record(WRONG_STATE);
    }
    if held.params == 0 || held.params == held.cached {
        return Ok(Step::Done(Answer::new(0)));
    }
    let params = [held.params, core::mem::replace(&mut held.cached, held.params)];
    finish(framing, Some(params))
}

/// 描き始めの終わりに、描画の設定の参照を替える。
fn finish(framing: &mut Framing<'_>, params: Option<[u32; 2]>) -> Stepped {
    let rest = match params {
        Some([new, old]) => core::iter::once(Counted { object: new, add: true }).chain((old != 0).then_some(Counted { object: old, add: false })).collect(),
        None => Vec::new(),
    };
    counting(framing, rest, 0)
}

/// ロック `held` の画素を読んで、描画先 `this` の画素にし、描き始める。
fn load(framing: &mut Framing<'_>, this: u32, held: Held) -> Result<(), Halt> {
    let Locked { image, bytes } = locked(framing, this, held)?;
    wictarget::load(image, &bytes, held.stride);
    let drawn = target(framing, this)?;
    if let Place::Wic { held: slot, .. } = &mut drawn.place {
        *slot = Some(held);
    }
    drawn.scene.begin(drawn.state.tags);
    Ok(())
}
