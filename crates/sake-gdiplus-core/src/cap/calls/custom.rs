//! 自作の線の端の関数。

use super::*;

/// `GdipCreateCustomLineCap(塗りの道, 線の道, 底の端, 底の引っ込み, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先か両方の道が NULL なら InvalidParameter で出力先に触れない。他は [`fits`] が拒めば NULL を書いてその状態、拒まなければ新しい線の端のポインタを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn create_custom_line_cap(mut state: State<'_>, (fill, stroke, base, inset, out): (GpPath, GpPath, EnumNumber, Real, HandleOut)) -> Result<Answer, Halt> {
    if let Some(status) = refused(state.running, &[out.at()]) {
        return Ok(answer(status));
    }
    if fill.0 == 0 && stroke.0 == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let (fill, stroke) = (state.path_or_none(fill)?, state.path_or_none(stroke)?);
    match fits(&fill, &stroke, state.arithmetic) {
        Ok(()) => state.give(Cap::plain(base.0, inset), out),
        Err(status) => give_nothing_to(&mut state.guest, status, out),
    }
}

/// `GdipCreateAdjustableArrowCap(高さ, 幅, 塗るか, 出力先)`。
///
/// # 契約
/// - 拒む: 番号が尽きれば `ObjectsRunOut`
/// - 後: 起きていなければ GdiplusNotInitialized、出力先が NULL なら InvalidParameter、他は中の切れ込みが 0 の矢じり ([`Cap::arrow`]) のポインタを書いて Ok。塗りの長さは確かめない @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn create_adjustable_arrow_cap(mut state: State<'_>, (height, width, filled, out): (Real, Real, Bool32, HandleOut)) -> Result<Answer, Halt> {
    match refused(state.running, &[out.at()]) {
        Some(status) => Ok(answer(status)),
        None => state.give(Cap::arrow(Arrow { height, width, middle: Real::ZERO, filled: filled.0 }, state.arithmetic), out),
    }
}

/// `GdipCloneCustomLineCap(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`、番号が尽きれば `ObjectsRunOut`
/// - 後: 端が NULL なら InvalidParameter。塗る矢じりの塗りの長さが 2^-23 より小さければ NULL を書いて NotImplemented、他は同じ新しい端 ([`Cap::copied`]) のポインタを書いて Ok。出力先は NULL でも確かめずに書く (access violation) @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn clone_custom_line_cap(mut state: State<'_>, (cap, out): (GpCap, HandleOut)) -> Result<Answer, Halt> {
    let cap = match held(state.caps, cap.0)? {
        Ok(cap) => *cap,
        Err(status) => return Ok(answer(status)),
    };
    match cap.copied(state.arithmetic) {
        Some(copy) => state.give(copy, out),
        None => give_nothing_to(&mut state.guest, Status::NotImplemented, out),
    }
}

/// `GdipDeleteCustomLineCap(端)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端が NULL なら InvalidParameter、他は端を消して Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn delete_custom_line_cap(state: State<'_>, (cap,): (GpCap,)) -> Result<Answer, Halt> {
    if let Err(status) = held(state.caps, cap.0)? {
        return Ok(answer(status));
    }
    state.caps.remove(&cap.0);
    Ok(answer(Status::Ok))
}

/// `GdipGetCustomLineCapType(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は種類の番号 (道から作った端は 0、矢じりは 1)を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_custom_line_cap_type(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| Ok(cap.shape.kind()))
}

/// `GdipGetCustomLineCapBaseCap(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は底の端の番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_custom_line_cap_base_cap(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| Ok(cap.base.number()))
}

/// `GdipGetCustomLineCapBaseInset(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は底の引っ込みを書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_custom_line_cap_base_inset(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| Ok(cap.inset.bits()))
}

/// `GdipGetCustomLineCapWidthScale(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は幅の倍率を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_custom_line_cap_width_scale(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| Ok(cap.scale.bits()))
}

/// `GdipGetCustomLineCapStrokeJoin(端, 出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端か出力先が NULL なら InvalidParameter、他は線のつなぎの番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_custom_line_cap_stroke_join(mut state: State<'_>, (cap, out): (GpCap, Va)) -> Result<Answer, Halt> {
    state.tell(cap, out, |cap| Ok(cap.join))
}

/// `GdipGetCustomLineCapStrokeCaps(端, 始まりの出力先, 終わりの出力先)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: どれかが NULL なら InvalidParameter でどちらの出力先にも触れない。他は線の始まりと終わりの端の番号を書いて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn get_custom_line_cap_stroke_caps(mut state: State<'_>, (cap, start, end): (GpCap, Va, Va)) -> Result<Answer, Halt> {
    if start.get() == 0 || end.get() == 0 {
        return Ok(answer(Status::InvalidParameter));
    }
    let (first, last) = match held(state.caps, cap.0)? {
        Ok(cap) => (cap.start, cap.end),
        Err(status) => return Ok(answer(status)),
    };
    for (out, line) in [(start, first), (end, last)] {
        state.guest.write(out, &line.number().to_le_bytes())?;
    }
    Ok(answer(Status::Ok))
}

/// `GdipSetCustomLineCapBaseCap(端, 底の端)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端が NULL か底の端の番号が 0 から 3 でなければ InvalidParameter で変えない。他は替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_custom_line_cap_base_cap(mut state: State<'_>, (cap, base): (GpCap, EnumNumber)) -> Result<Answer, Halt> {
    state.change(cap, |cap| {
        let Some(base) = LineCap::of(base.0) else { return Ok(Status::InvalidParameter) };
        cap.base = base;
        Ok(Status::Ok)
    })
}

/// `GdipSetCustomLineCapStrokeCaps(端, 線の始まりの端, 線の終わりの端)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端が NULL かどちらかの番号が 0 から 3 でなければ InvalidParameter でどちらも変えない。他は両方替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_custom_line_cap_stroke_caps(mut state: State<'_>, (cap, start, end): (GpCap, EnumNumber, EnumNumber)) -> Result<Answer, Halt> {
    state.change(cap, |cap| {
        let (Some(start), Some(end)) = (LineCap::of(start.0), LineCap::of(end.0)) else { return Ok(Status::InvalidParameter) };
        cap.start = start;
        cap.end = end;
        Ok(Status::Ok)
    })
}

/// `GdipSetCustomLineCapBaseInset(端, 値)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端が NULL なら InvalidParameter、他は底の引っ込みをビットのまま替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_custom_line_cap_base_inset(mut state: State<'_>, (cap, value): (GpCap, Real)) -> Result<Answer, Halt> {
    state.change(cap, |cap| {
        cap.inset = value;
        Ok(Status::Ok)
    })
}

/// `GdipSetCustomLineCapWidthScale(端, 値)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端が NULL なら InvalidParameter、他は幅の倍率をビットのまま替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_custom_line_cap_width_scale(mut state: State<'_>, (cap, value): (GpCap, Real)) -> Result<Answer, Halt> {
    state.change(cap, |cap| {
        cap.scale = value;
        Ok(Status::Ok)
    })
}

/// `GdipSetCustomLineCapStrokeJoin(端, 値)`。
///
/// # 契約
/// - 拒む: 表に無いポインタなら `UnknownObject`
/// - 後: 端が NULL なら InvalidParameter、他は線のつなぎの番号を確かめずに替えて Ok @test(sake::guests gdipcap::the_default_host_matches_windows)
pub fn set_custom_line_cap_stroke_join(mut state: State<'_>, (cap, value): (GpCap, EnumNumber)) -> Result<Answer, Halt> {
    state.change(cap, |cap| {
        cap.join = value.0;
        Ok(Status::Ok)
    })
}
