//! `IWIC…_Proxy` の方法。

use sake_save::Save;
use sake_winapi::word::Word;
use sake_winapi::args::{ComObject, Passed};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::portable::{DoubleBits, PortableArgs};
use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answering::{Stop, settled};
use crate::guestly::{method, words_at};
use crate::refusal::Refusal;
use crate::relay::Relayed;
use crate::words::{Halves, supplied};

#[cfg(test)]
mod tests;

/// IWICBitmapFrameEncode::SetResolution の番号。
const SET_RESOLUTION: u32 = 5;
/// IWICBitmapFrameEncode::WriteSource の番号。
const WRITE_SOURCE: u32 = 11;
/// IWICPalette::GetColorCount の番号。
const GET_COLOR_COUNT: u32 = 8;

/// そのまま渡す引数の一つ。
pub trait Carried: Copy {
    /// 呼ぶ方法に渡す形。
    fn argument(self) -> Argument;
    /// 0 かどうかを見る語 (小数は拒まないので 0 でない語)。
    fn word(self) -> u32;
}

impl Carried for Passed {
    fn argument(self) -> Argument {
        Argument::Value(self.0)
    }

    fn word(self) -> u32 {
        self.0
    }
}

impl Carried for DoubleBits {
    fn argument(self) -> Argument {
        Argument::Double(self.0)
    }

    fn word(self) -> u32 {
        1
    }
}

/// そのまま渡す引数の組。
pub trait Words: Copy {
    /// 引数を左から並べた語。
    fn words(self) -> Vec<u32>;
    /// 引数を左から並べた渡す形。
    fn arguments(self) -> Vec<Argument>;
}

/// 長さごとの引数の組の名前と [`Words`]。
macro_rules! arities {
    ($($(#[$doc:meta])* $alias:ident = $($name:ident)+;)+) => {$(
        $(#[$doc])*
        pub type $alias = ($(arities!(@word $name),)+);

        impl Words for $alias {
            fn words(self) -> Vec<u32> {
                let ($($name,)+) = self;
                vec![$(Carried::word($name)),+]
            }

            fn arguments(self) -> Vec<Argument> {
                let ($($name,)+) = self;
                vec![$(Carried::argument($name)),+]
            }
        }
    )+};
    (@word $name:ident) => {
        Passed
    };
}

arities! {
    /// 一つの引数。
    Of1 = a;
    /// 二つの引数。
    Of2 = a b;
    /// 三つの引数。
    Of3 = a b c;
    /// 四つの引数。
    Of4 = a b c d;
    /// 五つの引数。
    Of5 = a b c d e;
    /// 六つの引数。
    Of6 = a b c d e f;
    /// 八つの引数。
    Of8 = a b c d e f g h;
}

/// IWICBitmap_SetResolution の引数 (`this` と二つの解像度) 。
pub type Resolution = (Passed, DoubleBits, DoubleBits);
impl Words for Resolution {
    fn words(self) -> Vec<u32> {
        let (this, x, y) = self;
        vec![this.word(), x.word(), y.word()]
    }

    fn arguments(self) -> Vec<Argument> {
        let (this, x, y) = self;
        vec![this.argument(), x.argument(), y.argument()]
    }
}

/// IWICFormatConverter_Initialize の引数 (しきい値が倍精度)。
pub type Converting = (Passed, Passed, Passed, Passed, Passed, DoubleBits, Passed);

impl Words for Converting {
    fn words(self) -> Vec<u32> {
        let (a, b, c, d, e, f, g) = self;
        vec![a.word(), b.word(), c.word(), d.word(), e.word(), f.word(), g.word()]
    }

    fn arguments(self) -> Vec<Argument> {
        let (a, b, c, d, e, f, g) = self;
        vec![a.argument(), b.argument(), c.argument(), d.argument(), e.argument(), f.argument(), g.argument()]
    }
}

/// 呼ぶ方法を探すゲストのメモリ。
pub struct State<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
    /// 呼んだプログラムの番地の幅。ゲストの物の表を読むのに使う。
    pub word: Word,
}

/// 引数を断る答え。
fn refused() -> Result<Step<Invoke, ()>, Halt> {
    Ok(Step::Done(settled(Err(Stop::Refused(Refusal::InvalidArgument)))?))
}

/// メソッドの番号 `SLOT` を同じ引数で呼ぶ方法。`NEEDED` は 0 を拒む引数 (下の位から)。
pub struct PassedOn<const SLOT: u32, const NEEDED: u32, A>(PhantomData<A>);

impl<const SLOT: u32, const NEEDED: u32, A: Words + PortableArgs> Relayed for PassedOn<SLOT, NEEDED, A> {
    type Args = A;
    type State<'a> = State<'a>;

    /// # 契約
    /// - 拒む: `NEEDED` の位の引数が 0 なら呼ばない。`this` の表を読めなければ access violation
    /// - 後: 今の表の `SLOT` 番目を引数のまま呼ぶ @test(sake_windowscodecs_core::proxy::calls::tests::the_method_in_the_table_is_called)
    fn call(mut state: State<'_>, args: A) -> Result<Step<Invoke, ()>, Halt> {
        let words = args.words();
        match words.first() {
            Some(&this) if supplied(&words, NEEDED) => Ok(Step::Ask(method(&mut state.guest, (this, state.word), SLOT, args.arguments())?, ())),
            Some(_) | None => refused(),
        }
    }
}

/// 解像度のビット列が通る大きさか。
fn resolution(value: DoubleBits) -> bool {
    let halves = sake_num::Halves::of(value.0);
    Halves { low: halves.low, high: halves.high }.fine()
}

/// IWICBitmapFrameEncode_SetResolution_Proxy。
pub struct SetResolution;

impl Relayed for SetResolution {
    type Args = Resolution;
    type State<'a> = State<'a>;

    /// # 契約
    /// - 拒む: `this` の NULL と、[`Halves::fine`] でない解像度は呼ばない。`this` の表を読めなければ access violation
    /// - 後: 同じ引数で呼ぶ @test(sake::guests wicproxy::the_default_host_matches_windows)
    fn call(mut state: State<'_>, args: Resolution) -> Result<Step<Invoke, ()>, Halt> {
        let (this, x, y) = args;
        if this.0 == 0 || !resolution(x) || !resolution(y) {
            return refused();
        }
        Ok(Step::Ask(method(&mut state.guest, (this.0, state.word), SET_RESOLUTION, args.arguments())?, ()))
    }
}

/// IWICBitmapFrameEncode_WriteSource_Proxy。
pub struct WriteSource;

impl Relayed for WriteSource {
    type Args = (ComObject, ComObject, Va);
    type State<'a> = State<'a>;

    /// # 契約
    /// - 拒む: `this` と源の NULL、左上が負の矩形は呼ばない。矩形か `this` の表を読めなければ access violation
    /// - 後: 空の矩形は NULL にして渡す @test(sake::guests wicproxy::the_default_host_matches_windows) @test(sake_windowscodecs_core::proxy::calls::tests::an_empty_rectangle_is_passed_as_null)
    fn call(mut state: State<'_>, (this, source, rect): Self::Args) -> Result<Step<Invoke, ()>, Halt> {
        if this.0 == 0 || source.0 == 0 {
            return refused();
        }
        let mut passed = 0;
        if rect.get() != 0 {
            match drawable(words_at(&mut state.guest, rect)?) {
                Some(true) => passed = rect.get(),
                Some(false) => {}
                None => return refused(),
            }
        }
        Ok(Step::Ask(method(&mut state.guest, (this.0, state.word), WRITE_SOURCE, [this.0, source.0, passed].map(Argument::Value).to_vec())?, ()))
    }
}

/// 色の数を数えた後の続き: 出力先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub struct Counted(Va);

/// IWICPalette_GetColorCount_Proxy。
pub struct GetColorCount;

impl Operation for GetColorCount {
    type Args = (ComObject, Va);
    type State<'a> = State<'a>;
    type Ask = Invoke;
    type Next = Counted;

    /// # 契約
    /// - 拒む: NULL は E_INVALIDARG。`this` の表を読めなければ access violation
    /// - 後: メソッドに自分の場所 (初めは 0) を渡し、戻ったら成否に関わらず場所の値を出力先へ書いて、メソッドの答え @test(sake::guests wicproxy::the_default_host_matches_windows) @test(sake_windowscodecs_core::proxy::calls::tests::the_count_is_copied_out)
    fn start(mut state: State<'_>, (this, out): Self::Args) -> Result<Step<Invoke, Counted>, Halt> {
        if this.0 == 0 || out.get() == 0 {
            return Ok(Step::Done(settled(Err(Stop::Refused(Refusal::InvalidArgument)))?));
        }
        let args = vec![Argument::Value(this.0), Argument::Block(vec![0; 4])];
        Ok(Step::Ask(method(&mut state.guest, (this.0, state.word), GET_COLOR_COUNT, args)?, Counted(out)))
    }

    fn resume(mut state: State<'_>, Counted(out): Counted, returned: Returned) -> Result<Step<Invoke, Counted>, Halt> {
        let count = returned.blocks.first().ok_or(Halt::Broken(Broken::State("GetColorCount に渡した場所")))?;
        state.guest.write(out, count)?;
        Ok(Step::Done(Answer::new(returned.value)))
    }
}

/// 絵を書く矩形 (左・上・幅・高さ) に、画素があるか。
///
/// # 契約
/// - 拒む: 左か上が負なら `None` @kani(wic_rectangles_start_inside) @test(sake::guests wicproxy::the_default_host_matches_windows)
/// - 後: 幅と高さが正のときだけ真 @kani(wic_rectangles_start_inside)
pub(crate) const fn drawable(rect: [i32; 4]) -> Option<bool> {
    let [x, y, width, height] = rect;
    if x < 0 || y < 0 { None } else { Some(width > 0 && height > 0) }
}
