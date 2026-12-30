//! ID2D1RenderTarget::Flush と EndDraw。

use super::*;

/// 成功の HRESULT。
const S_OK: u32 = 0;

/// 命令を画素にする頼み。
fn settling(framing: &mut Framing<'_>, this: ComObject, next: Framed) -> Stepped {
    target(framing, this.0)?;
    Ok(Step::Ask(Drawn::Settle(this.0), next))
}

/// ID2D1RenderTarget::Flush。
pub struct Flush;

impl Operation for Flush {
    type Args = (ComObject, Va, Va);
    type State<'a> = Framing<'a>;
    type Ask = Drawn;
    type Next = Framed;

    /// # 契約
    /// - 拒む: 描画先でない
    /// - 後: 溜めた命令を画素にする頼み @test(sake_d2d1_core::frames::tests::the_first_error_is_reported) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    fn start(mut framing: Framing<'_>, (this, first, second): Self::Args) -> Stepped {
        settling(&mut framing, this, Framed::Flushing { this: this.0, tags_at: [first.get(), second.get()] })
    }

    /// # 契約
    /// - 後: 覚えた誤りと、そのときの印を NULL でない出力先に書いて返し、誤りを忘れる。誤りを覚えていれば、残っている切り抜きを全て捨てる @kani(d2d_first_error_ends_the_frame) @test(sake_d2d1_core::frames::tests::the_first_error_is_reported) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    fn resume(mut framing: Framing<'_>, next: Framed, _: Returned) -> Stepped {
        match next {
            Framed::Flushing { this, tags_at } => {
                let drawn = target(&mut framing, this)?;
                if drawn.scene.fault().is_some() {
                    drawn.queue.abandon();
                }
                let kept = drawn.queue.layered();
                let Fault { code, tags } = drawn.scene.flush(drawn.state.tags);
                Ok(Step::Ask(Drawn::GiveBack { target: this, kept }, Framed::Tagging(Ended { this, tags_at, code, tags, drawing: false })))
            }
            Framed::Tagging(ended) => {
                write_tags(&mut framing.guest, ended.tags_at, ended.tags)?;
                Ok(Step::Done(Answer::new(ended.code)))
            }
            Framed::Loaded(_) | Framed::Locking { .. } | Framed::Counting { .. } | Framed::Ending { .. } | Framed::Closed(_) | Framed::Given(_) | Framed::Shown(_) => Err(refused(D2d1Case::NotObject)),
        }
    }
}

/// ID2D1RenderTarget::EndDraw。
pub struct EndDraw;

impl Operation for EndDraw {
    type Args = (ComObject, Va, Va);
    type State<'a> = Framing<'a>;
    type Ask = Drawn;
    type Next = Framed;

    /// # 契約
    /// - 拒む: 描画先でない
    /// - 後: 溜めた命令を画素にする頼み @test(sake_d2d1_core::frames::tests::the_first_error_is_reported) @test(sake::guests d2dbegin::the_default_host_matches_windows)
    fn start(mut framing: Framing<'_>, (this, first, second): Self::Args) -> Stepped {
        settling(&mut framing, this, Framed::Ending { this: this.0, tags_at: [first.get(), second.get()] })
    }

    /// # 契約
    /// - 後: 誤りが無ければウィンドウへ見せ、覚えた誤りと、そのときの印を NULL でない出力先に書いて返す。この一枚で積んだ切り抜きが残っていれば D2DERR_PUSH_POP_UNBALANCED で、その前に誤りを覚えていれば残っている切り抜きを全て捨てる。WIC の描画先はロックの画素を書いて二回 Release する @kani(d2d_first_error_ends_the_frame) @test(sake_d2d1_core::frames::tests::the_first_error_is_reported) @test(sake::guests d2dbegin::the_default_host_matches_windows) @test(sake::guests d2dwictarget::the_default_host_matches_windows)
    /// - 順序: 見せてから印を書く
    fn resume(mut framing: Framing<'_>, next: Framed, _: Returned) -> Stepped {
        match next {
            Framed::Ending { this, tags_at } => ending(&mut framing, this, tags_at),
            Framed::Closed(ended) => Ok(give_back(ended)),
            Framed::Given(ended) if ended.drawing && ended.code == S_OK => Ok(Step::Ask(Drawn::Present(ended.this), Framed::Shown(ended))),
            Framed::Given(ended) | Framed::Shown(ended) => shown(&mut framing, ended),
            Framed::Counting { rest, answer } => counting(&mut framing, rest, answer),
            Framed::Loaded(_) | Framed::Locking { .. } | Framed::Flushing { .. } | Framed::Tagging(_) => Err(refused(D2d1Case::NotObject)),
        }
    }
}

/// 一枚を終える。
fn ending(framing: &mut Framing<'_>, this: u32, tags_at: [u32; 2]) -> Stepped {
    let held = target(framing, this)?;
    let drawing = held.scene.drawing();
    if held.scene.fault().is_some() {
        held.queue.abandon();
    }
    let Fault { code, tags } = held.scene.end(held.state.tags);
    let lost = matches!(held.place, Place::Window { lost: true, .. });
    let code = if lost && drawing && code == S_OK { RECREATE_TARGET } else { code };
    let ended = Ended { this, tags_at, code, tags, drawing };
    Ok(if held.queue.layered() { Step::Ask(Drawn::Close(this), Framed::Closed(ended)) } else { give_back(ended) })
}

/// 使ったレイヤーを返す頼み。
const fn give_back(ended: Ended) -> Step<Drawn, Framed> {
    Step::Ask(Drawn::GiveBack { target: ended.this, kept: false }, Framed::Given(ended))
}

/// 印を書き、WIC の描画先のロックを返して答える。印を書けなくてもロックの画素は書く。
fn shown(framing: &mut Framing<'_>, ended: Ended) -> Stepped {
    let written = write_tags(&mut framing.guest, ended.tags_at, ended.tags);
    let lock = store(framing, ended.this)?;
    written?;
    let rest = match lock {
        Some(object) => vec![Counted { object, add: false }; 2],
        None => Vec::new(),
    };
    counting(framing, rest, ended.code)
}

/// ロックを持つ WIC の描画先なら、描いた画素をロックに書き、ロックを手放して返す。
fn store(framing: &mut Framing<'_>, this: u32) -> Result<Option<u32>, Halt> {
    let Place::Wic { held: Some(held), .. } = target(framing, this)?.place else { return Ok(None) };
    let Locked { image, mut bytes } = locked(framing, this, held)?;
    wictarget::store(image, &mut bytes, held.stride);
    framing.guest.write(Va::new(held.data), &bytes)?;
    if let Place::Wic { held: slot, .. } = &mut target(framing, this)?.place {
        *slot = None;
    }
    Ok(Some(held.lock))
}
