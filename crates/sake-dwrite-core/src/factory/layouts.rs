//! IDWriteTextLayout を作る方法。オブジェクトと参照は [`Laid`] で殻に頼む。

#[cfg(test)]
mod tests;

use kome::Resource;
use sake_save::Save;
use sake_winapi::args::{Bool32, ComObject, DataLength, SingleBits};
use sake_winapi::guest::{Guest, Va};
use sake_winapi::portable::WordOut;
use sake_winapi::step::{Answer, Ask, Halt, Operation, Step};

use super::makers::Table as Factories;
use crate::cases::DwriteCase;
use crate::format::Format;
use crate::layout::state::{Compatible, Layout};
use crate::real;
use crate::sign::sign_layout;

/// S_OK。
const S_OK: u32 = 0;
/// E_INVALIDARG。
const E_INVALIDARG: u32 = 0x8007_0057;

/// 工場と形式の表。
pub trait Table: Factories {
    /// ポインタ `this` の形式。
    fn format(&self, this: ComObject) -> Option<&Format>;
}

/// 方法が借りるもの。
pub struct Makes<'a> {
    /// オブジェクトの表。
    pub table: &'a mut dyn Table,
    /// 呼び出し元のメモリ。
    pub guest: Guest<'a>,
}

/// 殻への頼み。
#[derive(Clone, Debug, PartialEq)]
pub enum Laid {
    /// 集まりと工場の参照を一つずつ足して、新しいレイアウトを作る。
    Layout(Box<Layout>),
    /// 投げる仕組みの準備をする。
    Thrown,
    /// 切り詰めの印のゲストのオブジェクトの AddRef を呼ぶ。
    Sign(u32),
    /// 集まりと工場の参照を一つずつ足して、切り詰めの「…」の印を作る。
    Ellipsis(Box<Layout>),
}

impl Ask for Laid {
    /// 作ったレイアウトのポインタ。他の頼みでは使わない数。
    type Reply = u32;
}

/// 頼みが済んだ後。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Placed {
    /// ポインタを `out` へ書き、切り詰めの印があれば AddRef を頼む。
    Written {
        /// 出力先。
        out: WordOut,
        /// 切り詰めの印 (無ければ 0)。
        sign: u32,
    },
    /// この値を返す。
    Answered(u32),
}

/// レイアウトの求め。
struct Wish {
    this: ComObject,
    string: Va,
    length: DataLength,
    format: ComObject,
    sides: [u32; 2],
    out: WordOut,
}

/// `this` が工場であることを確かめ、出力先を NULL にする。
fn begun(makes: &mut Makes<'_>, this: ComObject, out: WordOut) -> Result<(), Halt> {
    if !makes.table.is_factory(this) {
        return Err(Halt::Refused(DwriteCase::NotObject.into()));
    }
    makes.guest.write(out.at(), &out.encoded(0))
}

const fn done(value: u32) -> Step<Laid, Placed> {
    Step::Done(Answer::new(value))
}

/// # 契約
/// - 前: `wish.this` は工場で、出力先は NULL にしてある @caller
/// - 後: NULL の文字列は投げる準備を頼んで E_INVALIDARG。NULL の形式、負か NaN の幅か高さは E_INVALIDARG。他は形式を写したレイアウトを頼む @test(tests::a_layout_needs_a_string_and_a_format) @test(sake::guests dwrange::the_default_host_matches_windows)
fn laid_out(makes: &mut Makes<'_>, wish: Wish, compatible: Option<Compatible>) -> Result<Step<Laid, Placed>, Halt> {
    let Wish { this, string, length, format, sides, out } = wish;
    if string.get() == 0 {
        return Ok(Step::Ask(Laid::Thrown, Placed::Answered(E_INVALIDARG)));
    }
    if format.0 == 0 {
        return Ok(done(E_INVALIDARG));
    }
    let shape = makes.table.format(format).ok_or(Halt::Refused(DwriteCase::NotObject.into()))?.clone();
    let size = usize::try_from(length.0).ok().and_then(|length| length.checked_mul(size_of::<u16>())).ok_or(Halt::Exhausted(Resource::BackingBytes))?;
    let bytes = makes.guest.read_vec(string, size)?;
    let text = bytes.as_chunks().0.iter().map(|unit| u16::from_le_bytes(*unit)).collect();
    let sign = shape.sign;
    let Some(layout) = Layout::new((this.0, shape), text, sides, compatible) else { return Ok(done(E_INVALIDARG)) };
    Ok(Step::Ask(Laid::Layout(Box::new(layout)), Placed::Written { out, sign }))
}

/// 頼みが済んだ後の続き。
fn resumed(mut makes: Makes<'_>, placed: Placed, address: u32) -> Result<Step<Laid, Placed>, Halt> {
    Ok(match placed {
        Placed::Written { out, sign } => {
            makes.guest.write(out.at(), &out.encoded(address))?;
            if sign == 0 { done(S_OK) } else { Step::Ask(Laid::Sign(sign), Placed::Answered(S_OK)) }
        }
        Placed::Answered(value) => done(value),
    })
}

/// # 契約
/// - 後: 出力先を NULL にする。NULL の形式は E_INVALIDARG。他は形式を写した「…」の印を頼む @test(tests::an_ellipsis_sign_needs_a_format) @test(sake::guests dwsign::the_default_host_matches_windows)
fn ellipsis(mut makes: Makes<'_>, (this, format, out): (ComObject, ComObject, WordOut)) -> Result<Step<Laid, Placed>, Halt> {
    begun(&mut makes, this, out)?;
    if format.0 == 0 {
        return Ok(done(E_INVALIDARG));
    }
    let shape = makes.table.format(format).ok_or(Halt::Refused(DwriteCase::NotObject.into()))?;
    let layout = sign_layout(this.0, shape).ok_or(Halt::Refused(DwriteCase::Unmeasured.into()))?;
    Ok(Step::Ask(Laid::Ellipsis(Box::new(layout)), Placed::Written { out, sign: 0 }))
}

/// IDWriteFactory::CreateTextLayout の引数。
type TextArgs = (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, WordOut);

/// # 契約
/// - 後: 出力先を NULL にして、設計の寸法のレイアウトを頼む @test(tests::a_layout_needs_a_string_and_a_format) @test(sake::guests dwrange::the_default_host_matches_windows)
fn designed(mut makes: Makes<'_>, (this, string, length, format, width, height, out): TextArgs) -> Result<Step<Laid, Placed>, Halt> {
    begun(&mut makes, this, out)?;
    laid_out(&mut makes, Wish { this, string, length, format, sides: [width.0, height.0], out }, None)
}

/// IDWriteFactory::CreateGdiCompatibleTextLayout の引数。
type GdiArgs = (ComObject, Va, DataLength, ComObject, SingleBits, SingleBits, SingleBits, Va, Bool32, WordOut);

/// # 契約
/// - 後: 出力先を NULL にする。NaN の画素の数は E_INVALIDARG。他は GDI に合わせた寸法のレイアウトを頼む (NULL の変換は変えない行列) @test(tests::a_gdi_layout_needs_a_scale) @test(sake::guests dwrange::the_default_host_matches_windows)
fn gdi_compatible(mut makes: Makes<'_>, (this, string, length, format, width, height, scale, transform, natural, out): GdiArgs) -> Result<Step<Laid, Placed>, Halt> {
    begun(&mut makes, this, out)?;
    if !real::number(scale.0) {
        return Ok(done(E_INVALIDARG));
    }
    let matrix = if transform.get() == 0 {
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0]
    } else {
        let bytes: [u8; 24] = makes.guest.read(transform)?;
        let mut matrix = [0.0; 6];
        for (value, word) in matrix.iter_mut().zip(bytes.as_chunks().0) {
            *value = f32::from_le_bytes(*word);
        }
        matrix
    };
    let compatible = Compatible { scale: f32::from_bits(scale.0), matrix, natural: natural.0 != 0 };
    laid_out(&mut makes, Wish { this, string, length, format, sides: [width.0, height.0], out }, Some(compatible))
}

/// `Operation` の形の方法を一つ。
macro_rules! operation {
    ($(#[$doc:meta])* $name:ident($args:ty) = $start:ident) => {
        $(#[$doc])*
        pub struct $name;

        impl Operation for $name {
            type Args = $args;
            type State<'a> = Makes<'a>;
            type Ask = Laid;
            type Next = Placed;

            fn start(makes: Makes<'_>, args: $args) -> Result<Step<Laid, Placed>, Halt> {
                $start(makes, args)
            }

            fn resume(makes: Makes<'_>, placed: Placed, address: u32) -> Result<Step<Laid, Placed>, Halt> {
                resumed(makes, placed, address)
            }
        }
    };
}

operation! {
    /// IDWriteFactory::CreateTextLayout。
    ///
    /// 後: まず出力先を NULL にする。設計の寸法のレイアウトで、形式の集まりと工場の参照を一つずつ持つ。
    CreateTextLayout(TextArgs) = designed
}

operation! {
    /// IDWriteFactory::CreateGdiCompatibleTextLayout。
    ///
    /// 後: [`CreateTextLayout`] と同じで、寸法を GDI に合わせる。
    CreateGdiCompatibleTextLayout(GdiArgs) = gdi_compatible
}

operation! {
    /// IDWriteFactory::CreateEllipsisTrimmingSign。
    ///
    /// 後: まず出力先を NULL にする。印は形式を写し、形式の集まりと工場の参照を一つずつ持つ。
    CreateEllipsisTrimmingSign((ComObject, ComObject, WordOut)) = ellipsis
}
