//! PushLayer (guest/d2dlayer.golden)。引数の読み方と濃さは [`crate::layer`]。

use sake_vector::paint::Canvas;
use sake_vector::queue::Step;
use sake_vector::scene::UNNAMED;
use sake_winapi::args::ComObject;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{DONE, Painter, Painting, Shaped, drawable_shape, ready, target};
use crate::cases::{D2d1Case, E_INVALIDARG};
use crate::drawing::{refused, words};
use crate::layer::{self, Parameters};

/// ID2D1RenderTarget::PushLayer。
///
/// # 契約
/// - 拒む: 描画先でもレイヤーでもない番地、単色でないブラシと測っていない範囲 (`UnmeasuredLayer`)
/// - 後: 知らない指定は EndDraw の E_INVALIDARG。他はレイヤーを積み、渡されたレイヤーの参照を二つ持つ (二度積みで断るときも) @test(sake_d2d1_core::paints::tests::layers_are_pushed_and_held) @test(sake::guests d2dlayer::the_default_host_matches_windows)
pub fn push_layer(mut painter: Painter<'_>, (this, parameters, held): (ComObject, Va, ComObject)) -> Result<Answer, Halt> {
    let held = held.0;
    if held != 0 {
        painter.painting.layer(held).map_err(refused)?;
    }
    let words = Parameters::read(words::<{ layer::WORDS }>(&mut painter.guest, parameters)?);
    stack(painter.painting, this.0, held, &words)?;
    DONE
}

/// 読み終えた引数でレイヤーを積む。`held` は呼んだ側の渡したレイヤー (無ければ 0)。
fn stack(painting: &mut dyn Painting, this: u32, held: u32, words: &Parameters) -> Result<(), Halt> {
    let drawn = |painting: &mut dyn Painting, used| ready(painting, this, used).map_err(refused);
    if !drawn(painting, (held != 0).then_some(held))? || (words.brush != 0 && !drawn(painting, Some(words.brush))?) {
        return Ok(());
    }
    if !words.known() {
        target(painting, this).map_err(refused)?.record(E_INVALIDARG);
        return Ok(());
    }
    let brush = match words.brush {
        0 => None,
        brush => Some(painting.flat(brush).map_err(refused)?),
    };
    let mask = match words.mask {
        0 => None,
        geometry => match drawable_shape(painting, Shaped { target: this, geometry }).map_err(refused)? {
            Some(figure) => Some(figure),
            None => return Ok(()),
        },
    };
    let bounds = words.content().map_err(|_| refused(D2d1Case::UnmeasuredLayer))?;
    let canvas = Canvas { smooth: words.antialias == 0, ..target(painting, this).map_err(refused)?.canvas() };
    let made = canvas.layer(bounds, mask.as_ref().map(|figure| (figure, words.place)), layer::opacity(words.opacity, brush)).map_err(|case| refused(D2d1Case::from(case)))?;
    let onto = target(painting, this).map_err(refused)?;
    let area = made.extent;
    let name = if held == 0 { UNNAMED } else { held };
    if onto.scene.push_layer(name, onto.state.tags) {
        onto.add(Step::PushLayer(Box::new(made))).map_err(refused)?;
    } else {
        onto.queue.abandon();
    }
    if held != 0 {
        painting.add_ref(held)?;
        painting.add_ref(held)?;
        let onto = target(painting, this).map_err(refused)?;
        onto.held.extend([held; 2]);
        onto.layers.push((held, area));
    }
    Ok(())
}
