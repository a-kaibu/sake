//! ペンの端と継ぎ目と尖りの限りの関数 (guest/gdippcp.golden)。どの関数も値を確かめず、そのまま持つ。

use sake_gdiplus_rules::status::Status;
use sake_vector::real::Real;
use sake_winapi::args::{EnumNumber, GpPen};
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use super::{State, change, tell};

/// ペンの一つの値を替える関数。
macro_rules! setter {
    ($(#[$doc:meta])* $name:ident($value:ident: $kind:ty) = $set:expr) => {
        $(#[$doc])*
        ///
        /// # 契約
        /// - 拒む: 知らないポインタは `UnknownObject`
        /// - 後: ペンが NULL なら InvalidParameter、他は値を持って Ok @proptest(sake_gdiplus_core::pen::calls::tests::the_ends_are_read_and_changed)
        pub fn $name(state: State<'_>, (pen, $value): (GpPen, $kind)) -> Result<Answer, Halt> {
            change(state, pen, |pen| {
                $set(&mut pen.ends, $value);
                Status::Ok
            })
        }
    };
}

/// ペンの一つの値を出力先に書く関数。
macro_rules! getter {
    ($(#[$doc:meta])* $name:ident = $value:expr) => {
        $(#[$doc])*
        ///
        /// # 契約
        /// - 拒む: 知らないポインタは `UnknownObject`、書けなければ access violation
        /// - 後: ペンか出力先が NULL なら InvalidParameter、他は値を書いて Ok @proptest(sake_gdiplus_core::pen::calls::tests::the_ends_are_read_and_changed)
        pub fn $name(state: State<'_>, (pen, out): (GpPen, Va)) -> Result<Answer, Halt> {
            tell(state, pen, out, $value)
        }
    };
}

setter!(
    /// `GdipSetPenStartCap(ペン, 形)`。
    set_pen_start_cap(cap: EnumNumber) = |ends: &mut sake_gdiplus_rules::pen::ends::Ends, cap: EnumNumber| ends.start = cap.0
);
setter!(
    /// `GdipSetPenEndCap(ペン, 形)`。
    set_pen_end_cap(cap: EnumNumber) = |ends: &mut sake_gdiplus_rules::pen::ends::Ends, cap: EnumNumber| ends.finish = cap.0
);
setter!(
    /// `GdipSetPenDashCap197819(ペン, 形)`。
    set_pen_dash_cap(cap: EnumNumber) = |ends: &mut sake_gdiplus_rules::pen::ends::Ends, cap: EnumNumber| ends.set_dash(cap.0)
);
setter!(
    /// `GdipSetPenLineJoin(ペン, 形)`。
    set_pen_line_join(join: EnumNumber) = |ends: &mut sake_gdiplus_rules::pen::ends::Ends, join: EnumNumber| ends.join = join.0
);
setter!(
    /// `GdipSetPenMiterLimit(ペン, 限り)`。
    set_pen_miter_limit(limit: Real) = |ends: &mut sake_gdiplus_rules::pen::ends::Ends, limit: Real| ends.set_miter(limit)
);

setter!(
    /// `GdipSetPenMode(ペン, 置き方)`。
    set_pen_mode(mode: EnumNumber) = |ends: &mut sake_gdiplus_rules::pen::ends::Ends, mode: EnumNumber| ends.mode = mode.0
);

getter!(
    /// `GdipGetPenStartCap(ペン, 出力先)`。
    get_pen_start_cap = |pen| pen.ends.start
);
getter!(
    /// `GdipGetPenEndCap(ペン, 出力先)`。
    get_pen_end_cap = |pen| pen.ends.finish
);
getter!(
    /// `GdipGetPenDashCap197819(ペン, 出力先)`。
    get_pen_dash_cap = |pen| pen.ends.dash
);
getter!(
    /// `GdipGetPenLineJoin(ペン, 出力先)`。
    get_pen_line_join = |pen| pen.ends.join
);
getter!(
    /// `GdipGetPenMiterLimit(ペン, 出力先)`。
    get_pen_miter_limit = |pen| pen.ends.miter.bits()
);
getter!(
    /// `GdipGetPenMode(ペン, 出力先)`。
    get_pen_mode = |pen| pen.ends.mode
);

/// `GdipSetPenLineCap197819(ペン, 始め, 終わり, 破線)`。
///
/// # 契約
/// - 拒む: 知らないポインタは `UnknownObject`
/// - 後: ペンが NULL なら InvalidParameter、他は三つの形を持って Ok @proptest(sake_gdiplus_core::pen::calls::tests::the_ends_are_read_and_changed)
pub fn set_pen_line_cap(state: State<'_>, (pen, start, finish, dash): (GpPen, EnumNumber, EnumNumber, EnumNumber)) -> Result<Answer, Halt> {
    change(state, pen, |pen| {
        (pen.ends.start, pen.ends.finish) = (start.0, finish.0);
        pen.ends.set_dash(dash.0);
        Status::Ok
    })
}
