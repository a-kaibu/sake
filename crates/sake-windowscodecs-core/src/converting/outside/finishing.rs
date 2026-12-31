//! 聞き終えた後で変換器を作ることと、断ること。

use super::*;

/// 源の参照を `left` 個足してから `code` を返す。
pub(super) fn holding(state: &mut State<'_>, source: u32, left: usize, value: u32) -> Stepped {
    let Some(rest) = left.checked_sub(1) else { return Ok(done(value)) };
    called(&mut state.guest, (source, state.word), ADD_REF, Vec::new(), Next::Holding { source, left: rest, code: value })
}

/// パレットの物 `chosen` を離してから ([`holding`])。
fn settled_with(state: &mut State<'_>, chosen: u32, (source, holds): (u32, usize), value: u32) -> Stepped {
    if chosen == 0 {
        return holding(state, source, holds, value);
    }
    Ok(Step::Ask(Wanted::Drop(chosen), Next::Holding { source, left: holds, code: value }))
}

/// 変換器を `next` にして、パレット `chosen` を離し、源の参照を `holds` 個足してから `value` を返す。
fn kept(state: &mut State<'_>, this: u32, next: Converter, (chosen, source, holds): (u32, u32, usize), value: u32) -> Stepped {
    let held = converter(state, this)?;
    held.open()?;
    *held = next;
    settled_with(state, chosen, (source, holds), value)
}

/// 初めの形式か大きさで断る。
pub(super) fn refused(state: &mut State<'_>, init: Init, value: u32) -> Stepped {
    kept(state, init.this, Converter::RefusedOutside(init.source), (init.chosen, init.source, 1), value)
}

/// 変換を決めた後で断る。
pub(super) fn broken(state: &mut State<'_>, init: Init, value: u32) -> Stepped {
    kept(state, init.this, Converter::BrokenOutside(init.source), (init.chosen, init.source, 2), value)
}

/// CMYK の源の準備の後で断る。
pub(super) fn broken_inked(state: &mut State<'_>, init: Init, value: u32) -> Stepped {
    kept(state, init.this, Converter::BrokenInked(init.source), (init.chosen, init.source, 3), value)
}

/// 拒み `stop` が HRESULT の答えなら [`broken`] にする。
pub(super) fn broke(state: &mut State<'_>, init: Init, stop: Stop) -> Stepped {
    match stop {
        Stop::Refused(refusal) => broken(state, init, code(refusal)),
        Stop::Halted(halt) => Err(halt.into()),
    }
}

/// パレットの物 `at` の中身。
fn palette_of(state: &State<'_>, at: u32) -> Result<Palette, Stop> {
    match state.objects.kind_ref(at) {
        Some(Object::Palette(palette)) => Ok(palette.clone()),
        _ => Err(foreign().into()),
    }
}

/// 変換と CopyPalette の答え。
fn conversion(state: &State<'_>, order: Order<'_>, asked: Asked, picked: Option<Palette>) -> Result<(Rc<Converting>, Shown), Stop> {
    let given = if asked.palette == 0 { None } else { Some(palette_of(state, asked.palette)?) };
    let (write, shown) = if let Format::Index(depth) = order.to {
        let (colors, shown) = target_colors(asked, entries(depth), given.as_ref(), picked)?.ok_or_else(misplaced)?;
        (Some(colors), shown)
    } else if asked.palette != 0 {
        (None, Shown::Given(asked.palette))
    } else {
        (None, Shown::None)
    };
    let order = Order { target: write.as_ref(), ..order };
    Ok((Rc::new(Converting::new(order).map_err(refusal)?), shown))
}

/// 聞き終えた後で変換器を作る。
pub(super) fn finished(state: &mut State<'_>, init: Init, size: Size, (from, to): (Format, Format), read: Option<&Palette>) -> Stepped {
    let clear = clear_below(init.asked.threshold).ok_or(Refusal::InvalidArgument)?;
    let picked = if init.chosen == 0 { None } else { Some(palette_of(state, init.chosen)?) };
    let order = Order { from, source: read, to, target: None, dither: Dither::None, clear: 0 };
    let built = if from == to {
        Converting::new(Order { source: None, ..order }).map_err(|refused| Stop::from(refusal(refused))).map(|built| (Rc::new(built), Shown::Source(init.source)))
    } else {
        match chosen_dither(from, to, init.asked) {
            Ok(dither) => conversion(state, Order { dither, clear, ..order }, init.asked, picked),
            Err(refused) => Err(refused.into()),
        }
    };
    // JPEG の絵を違う形式へ変えるとき、Windows は流れを先頭から解読し直す。
    if from != to && crate::source::streamed(state.objects, init.source) == Some(Container::Jpeg) {
        rewound(state, init.source)?;
    }
    match built {
        Ok((conversion, palette)) => {
            let ready = Ready { source: init.source, kind: crate::holds::Kind::Filter, conversion, errors: Errors::default(), palette, outside: Some(size) };
            let next = Converter::Ready(ready);
            for held in next.holds() {
                state.objects.add_ref(held, foreign())?;
            }
            kept(state, init.this, next, (init.chosen, init.source, OUTSIDE_HOLDS), 0)
        }
        Err(stop) => broke(state, init, stop),
    }
}

/// 源の絵の解読を先頭からにする。
fn rewound(state: &mut State<'_>, source: u32) -> Result<(), Stop> {
    let Some(Object::Decoder(decoding)) = state.objects.kind_mut(source) else { return Err(foreign().into()) };
    if let Some(scan) = decoding.scan.as_mut() {
        scan.rewind();
    }
    Ok(())
}
