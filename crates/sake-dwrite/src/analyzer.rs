//! IDWriteTextAnalyzer の仮想関数の表と、[`sake_dwrite_core::analysis`] の頼みを運ぶところ。

use core::fmt::Debug;

use super::Dwrite;
use super::api::{aimed, owners};
use super::face::glyphs;
use sake::end::End;
use sake::win::Reply;
use sake::win::api::{Dll, api};
use sake::win::callback::{Arg, Args, Callback};
use sake::win::ctx::Ctx;
use sake::win::ole32::com::{Interface, Slot};
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_dwrite_core::analysis::bidi::operation::AnalyzeBidi;
use sake_dwrite_core::analysis::glyphs::get::get_glyphs;
use sake_dwrite_core::analysis::glyphs::place::get_glyph_placements;
use sake_dwrite_core::analysis::numbers::operation::AnalyzeNumberSubstitution;
use sake_dwrite_core::analysis::script::AnalyzeScript;
use sake_dwrite_core::analysis::{AnalyzeLineBreakpoints, Answered, Wanted};
use sake_dwrite_core::unknown::{AddRef, QueryInterface, Release};
use sake_save::Save;

/// IDWriteTextAnalyzer から IDWriteTextAnalyzer2。
pub(super) static IDWRITETEXTANALYZER2: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteTextAnalyzer2",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::Release", step(owners) Release)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::AnalyzeScript", step(owners) AnalyzeScript)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::AnalyzeBidi", step(owners) AnalyzeBidi)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::AnalyzeNumberSubstitution", step(owners) AnalyzeNumberSubstitution)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::AnalyzeLineBreakpoints", step(owners) AnalyzeLineBreakpoints)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::GetGlyphs", pure(glyphs) get_glyphs)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::GetGlyphPlacements", pure(glyphs) get_glyph_placements)),
        Slot::Missing("IDWriteTextAnalyzer::GetGdiCompatibleGlyphPlacements"),
        Slot::Missing("IDWriteTextAnalyzer1::ApplyCharacterSpacing"),
        Slot::Missing("IDWriteTextAnalyzer1::GetBaseline"),
        Slot::Missing("IDWriteTextAnalyzer1::AnalyzeVerticalGlyphOrientation"),
        Slot::Missing("IDWriteTextAnalyzer1::GetGlyphOrientationTransform"),
        Slot::Missing("IDWriteTextAnalyzer1::GetScriptProperties"),
        Slot::Missing("IDWriteTextAnalyzer1::GetTextComplexity"),
        Slot::Missing("IDWriteTextAnalyzer1::GetJustificationOpportunities"),
        Slot::Missing("IDWriteTextAnalyzer1::JustifyGlyphAdvances"),
        Slot::Missing("IDWriteTextAnalyzer1::GetJustifiedGlyphs"),
        Slot::Missing("IDWriteTextAnalyzer2::GetGlyphOrientationTransform"),
        Slot::Missing("IDWriteTextAnalyzer2::GetTypographicFeatures"),
        Slot::Missing("IDWriteTextAnalyzer2::CheckTypographicFeature"),
    ],
};

/// 文字の分析の IUnknown。
pub(super) static IDWRITETEXTANALYZER_UNKNOWN: Interface = Interface {
    module: Dll::Dwrite,
    name: "IDWriteTextAnalyzerUnknown",
    slots: &[
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::QueryInterface", step(owners) QueryInterface)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::AddRef", step(owners) AddRef)),
        Slot::Api(api!(Dwrite, "IDWriteTextAnalyzer::Release", step(owners) Release)),
    ],
};

impl Carry<Dwrite> for Wanted {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Dwrite>, keep: Keep<N>) -> Result<Carried<Answered, N>, End> {
        let out = || Arg::Block(vec![0; 4]);
        let (object, slot, args) = match self {
            Self::Before { source, position } => (source, 4, vec![Arg::Value(position), out(), out()]),
            Self::Text { source, position } => (source, 3, vec![Arg::Value(position), out(), out()]),
            Self::Script { sink, position, length, analysis } => (sink, 3, vec![Arg::Value(position), Arg::Value(length), Arg::Block(analysis.to_vec())]),
            Self::Direction { source } => (source, 5, Vec::new()),
            Self::Locale { source, position } => (source, 6, vec![Arg::Value(position), out(), out()]),
            Self::Levels { sink, position, length, levels } => (sink, 5, vec![Arg::Value(position), Arg::Value(length), Arg::Value(levels.explicit.into()), Arg::Value(levels.resolved.into())]),
            Self::Numbers { source, position } => (source, 7, vec![Arg::Value(position), out(), out()]),
            Self::Substituted { sink, position, length, substitution } => (sink, 6, vec![Arg::Value(position), Arg::Value(length), Arg::Value(substitution)]),
            Self::Release { object } => (object, 2, Vec::new()),
            Self::Set { sink, position, length, breakpoints } => (sink, 4, vec![Arg::Value(position), Arg::Value(length), Arg::Block(breakpoints)]),
        };
        let (target, args) = match aimed(ctx, object, slot, args)? {
            Ok(aimed) => aimed,
            Err(reply) => return Ok(Carried::Later(reply)),
        };
        Ok(Carried::Later(Reply::Call(Callback { target, args: Args::Listed(args), then: keep.then() })))
    }

    fn received(arrived: Arrived<'_>) -> Result<Answered, End> {
        arrived.returned().map(|(result, blocks)| Answered { result, contents: blocks.to_vec() })
    }
}
