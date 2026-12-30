//! `IWIC…_Proxy` の方法。

use sake_save::Save;
use sake_winapi::args::{ComObject, Passed};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::invoke::{Argument, Invoke, Returned};
use sake_winapi::portable::PortableArgs;
use core::marker::PhantomData;

use sake_core::end::Broken;
use sake_winapi::step::{Answer, Halt, Operation, Step};

use crate::answering::{Stop, settled};
use crate::grid::Grid;
use crate::refusal::Refusal;
use crate::words::{Halves, supplied};

#[cfg(test)]
mod tests;

/// IWICBitmapFrameEncode::SetResolution の番号。
const SET_RESOLUTION: u32 = 5;
/// IWICBitmapFrameEncode::WriteSource の番号。
const WRITE_SOURCE: u32 = 11;
/// IWICPalette::GetColorCount の番号。
const GET_COLOR_COUNT: u32 = 8;

/// そのまま渡す引数の組。
pub trait Words: Copy {
    /// 引数を左から並べた語。
    fn words(self) -> Vec<u32>;
}

/// 長さごとの引数の組の名前と [`Words`]。
macro_rules! arities {
    ($($(#[$doc:meta])* $alias:ident = $($name:ident)+;)+) => {$(
        $(#[$doc])*
        pub type $alias = ($(arities!(@word $name),)+);

        impl Words for $alias {
            fn words(self) -> Vec<u32> {
                let ($($name,)+) = self;
                vec![$($name.0),+]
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

/// 呼ぶ方法を探すゲストのメモリ。
pub struct State<'a> {
    /// ゲストのメモリ。
    pub guest: Guest<'a>,
}

impl State<'_> {
    /// 物 `this` の今の表の `slot` 番目のメソッドを、`args` で呼ぶ頼み。
    fn method(&mut self, slot: u32, this: u32, args: Vec<Argument>) -> Result<Invoke, Halt> {
        let table = u32::from_le_bytes(self.guest.read::<4>(Va::new(this))?);
        let target = u32::from_le_bytes(self.guest.read::<4>(Va::new(Grid { at: table, stride: 4 }.row(slot)))?);
        Ok(Invoke { target, args })
    }
}

/// 引数を断る答え。
const fn refused() -> Result<Answer, Halt> {
    settled(Err(Stop::Refused(Refusal::InvalidArgument)))
}

/// 引数を確かめてメソッドを呼び、その答えをそのまま返す方法。
pub trait Relayed {
    /// 引数の組。
    type Args: PortableArgs;

    /// 呼ぶメソッド。引数を断るなら `None`。
    ///
    /// # Errors
    ///
    /// 矩形や表を読めなければ access violation。
    fn call(state: State<'_>, args: Self::Args) -> Result<Option<Invoke>, Halt>;
}

/// [`Relayed`] の方法 `M`。
pub struct Relay<M>(PhantomData<M>);

impl<M: Relayed> Operation for Relay<M> {
    type Args = M::Args;
    type State<'a> = State<'a>;
    type Ask = Invoke;
    type Next = ();

    /// # 契約
    /// - 拒む: 引数の拒みは E_INVALIDARG
    /// - 後: [`Relayed::call`] の呼び出し @test(sake::guests wicproxy::the_default_host_matches_windows) @test(sake_windowscodecs_core::proxy::calls::tests::the_method_in_the_table_is_called)
    fn start(state: State<'_>, args: M::Args) -> Result<Step<Invoke, ()>, Halt> {
        match M::call(state, args)? {
            Some(call) => Ok(Step::Ask(call, ())),
            None => Ok(Step::Done(refused()?)),
        }
    }

    fn resume(_: State<'_>, (): (), returned: Returned) -> Result<Step<Invoke, ()>, Halt> {
        Ok(Step::Done(Answer::new(returned.value)))
    }
}

/// メソッドの番号 `SLOT` を同じ引数で呼ぶ方法。`NEEDED` は 0 を拒む引数 (下の位から)。
pub struct PassedOn<const SLOT: u32, const NEEDED: u32, A>(PhantomData<A>);

impl<const SLOT: u32, const NEEDED: u32, A: Words + PortableArgs> Relayed for PassedOn<SLOT, NEEDED, A> {
    type Args = A;

    /// # 契約
    /// - 拒む: `NEEDED` の位の引数が 0 なら呼ばない。`this` の表を読めなければ access violation
    /// - 後: 今の表の `SLOT` 番目を引数のまま呼ぶ @test(sake_windowscodecs_core::proxy::calls::tests::the_method_in_the_table_is_called)
    fn call(mut state: State<'_>, args: A) -> Result<Option<Invoke>, Halt> {
        let words = args.words();
        match words.first() {
            Some(&this) if supplied(&words, NEEDED) => state.method(SLOT, this, words.iter().copied().map(Argument::Value).collect()).map(Some),
            Some(_) | None => Ok(None),
        }
    }
}

/// IWICBitmapFrameEncode_SetResolution_Proxy。
pub struct SetResolution;

impl Relayed for SetResolution {
    type Args = Of5;

    /// # 契約
    /// - 拒む: `this` の NULL と、[`Halves::fine`] でない解像度は呼ばない。`this` の表を読めなければ access violation
    /// - 後: 同じ引数で呼ぶ @test(sake::guests wicproxy::the_default_host_matches_windows)
    fn call(mut state: State<'_>, args: Of5) -> Result<Option<Invoke>, Halt> {
        let (this, x, x_high, y, y_high) = args;
        if this.0 == 0 || !(Halves { low: x.0, high: x_high.0 }).fine() || !(Halves { low: y.0, high: y_high.0 }).fine() {
            return Ok(None);
        }
        state.method(SET_RESOLUTION, this.0, args.words().into_iter().map(Argument::Value).collect()).map(Some)
    }
}

/// IWICBitmapFrameEncode_WriteSource_Proxy。
pub struct WriteSource;

impl Relayed for WriteSource {
    type Args = (ComObject, ComObject, Va);

    /// # 契約
    /// - 拒む: `this` と源の NULL、左上が負の矩形は呼ばない。矩形か `this` の表を読めなければ access violation
    /// - 後: 空の矩形は NULL にして渡す @test(sake::guests wicproxy::the_default_host_matches_windows) @test(sake_windowscodecs_core::proxy::calls::tests::an_empty_rectangle_is_passed_as_null)
    fn call(mut state: State<'_>, (this, source, rect): Self::Args) -> Result<Option<Invoke>, Halt> {
        if this.0 == 0 || source.0 == 0 {
            return Ok(None);
        }
        let mut passed = 0;
        if rect.get() != 0 {
            let bytes = state.guest.read::<16>(rect)?;
            let (edges, _) = bytes.as_chunks::<4>();
            let mut words = [0; 4];
            for (word, edge) in words.iter_mut().zip(edges) {
                *word = i32::from_le_bytes(*edge);
            }
            match drawable(words) {
                Some(true) => passed = rect.get(),
                Some(false) => {}
                None => return Ok(None),
            }
        }
        state.method(WRITE_SOURCE, this.0, [this.0, source.0, passed].map(Argument::Value).to_vec()).map(Some)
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
            return Ok(Step::Done(refused()?));
        }
        let args = vec![Argument::Value(this.0), Argument::Block(vec![0; 4])];
        Ok(Step::Ask(state.method(GET_COLOR_COUNT, this.0, args)?, Counted(out)))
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
