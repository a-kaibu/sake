//! shlwapi のパスの関数の表。処理は `sake_shlwapi_core::path::calls` にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, Widths, api};
use sake::win::ctx::Ctx;
use sake::win::state;
use sake::win::step::{Arrived, Carried, Carry, Keep};
use sake_kernel32::look::Looked;
use sake_save::Save;
use sake_shlwapi_core::path::calls::join::{Append, Canonicalize, Combine, Narrow, Wide};
use sake_shlwapi_core::path::calls::look::{LookOp, PathFileExistsA, PathFileExistsW, PathIsDirectoryA, PathIsDirectoryW, Probe};
use sake_shlwapi_core::path::calls::{PathOp, Walking,
PathRemoveFileSpecA, PathRemoveFileSpecW, PathFindFileNameA, PathFindFileNameW, PathFindExtensionA, PathFindExtensionW, PathRemoveBackslashA, PathRemoveBackslashW, PathAddBackslashA, PathAddBackslashW, PathStripPathA, PathStripPathW, PathIsRelativeA, PathIsRelativeW, PathIsUNCA, PathIsUNCW, PathIsNetworkPathA, PathIsNetworkPathW, PathIsRootA, PathIsRootW, PathStripToRootA, PathStripToRootW, PathSkipRootA, PathSkipRootW, PathFindNextComponentA, PathFindNextComponentW, PathGetDriveNumberA, PathGetDriveNumberW, PathRemoveExtensionA, PathRemoveExtensionW, PathUnquoteSpacesA, PathUnquoteSpacesW, PathRemoveBlanksA, PathRemoveBlanksW, PathIsFileSpecA, PathIsFileSpecW, PathRemoveArgsA, PathRemoveArgsW, PathGetArgsA, PathGetArgsW, PathIsUNCServerA, PathIsUNCServerW, PathIsUNCServerShareA, PathIsUNCServerShareW, PathQuoteSpacesA, PathQuoteSpacesW, PathAddExtensionA, PathAddExtensionW, PathRenameExtensionA, PathRenameExtensionW};

use super::{Shlwapi, needs};

/// パスの関数。
pub static APIS: [Api; 60] = [
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRemoveFileSpecA", step(needs::texts) Walking<PathOp<PathRemoveFileSpecA>>) },
    api!(Shlwapi, "PathRemoveFileSpecW", step(needs::texts) Walking<PathOp<PathRemoveFileSpecW>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathFindFileNameA", step(needs::texts) Walking<PathOp<PathFindFileNameA>>) },
    api!(Shlwapi, "PathFindFileNameW", step(needs::texts) Walking<PathOp<PathFindFileNameW>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathFindExtensionA", step(needs::texts) Walking<PathOp<PathFindExtensionA>>) },
    api!(Shlwapi, "PathFindExtensionW", step(needs::texts) Walking<PathOp<PathFindExtensionW>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRemoveBackslashA", step(needs::texts) Walking<PathOp<PathRemoveBackslashA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRemoveBackslashW", step(needs::texts) Walking<PathOp<PathRemoveBackslashW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathAddBackslashA", step(needs::texts) Walking<PathOp<PathAddBackslashA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathAddBackslashW", step(needs::texts) Walking<PathOp<PathAddBackslashW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathStripPathA", step(needs::texts) Walking<PathOp<PathStripPathA>>) },
    api!(Shlwapi, "PathStripPathW", step(needs::texts) Walking<PathOp<PathStripPathW>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsRelativeA", step(needs::texts) Walking<PathOp<PathIsRelativeA>>) },
    api!(Shlwapi, "PathIsRelativeW", step(needs::texts) Walking<PathOp<PathIsRelativeW>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsUNCA", step(needs::texts) Walking<PathOp<PathIsUNCA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsUNCW", step(needs::texts) Walking<PathOp<PathIsUNCW>>) },
    api!(Shlwapi, "PathIsNetworkPathA", step(needs::texts) Walking<PathOp<PathIsNetworkPathA>>),
    api!(Shlwapi, "PathIsNetworkPathW", step(needs::texts) Walking<PathOp<PathIsNetworkPathW>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsRootA", step(needs::texts) Walking<PathOp<PathIsRootA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsRootW", step(needs::texts) Walking<PathOp<PathIsRootW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathStripToRootA", step(needs::texts) Walking<PathOp<PathStripToRootA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathStripToRootW", step(needs::texts) Walking<PathOp<PathStripToRootW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathSkipRootA", step(needs::texts) Walking<PathOp<PathSkipRootA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathSkipRootW", step(needs::texts) Walking<PathOp<PathSkipRootW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathFindNextComponentA", step(needs::texts) Walking<PathOp<PathFindNextComponentA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathFindNextComponentW", step(needs::texts) Walking<PathOp<PathFindNextComponentW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathGetDriveNumberA", step(needs::texts) Walking<PathOp<PathGetDriveNumberA>>) },
    api!(Shlwapi, "PathGetDriveNumberW", step(needs::texts) Walking<PathOp<PathGetDriveNumberW>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRemoveExtensionA", step(needs::texts) Walking<PathOp<PathRemoveExtensionA>>) },
    api!(Shlwapi, "PathRemoveExtensionW", step(needs::texts) Walking<PathOp<PathRemoveExtensionW>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathUnquoteSpacesA", step(needs::texts) Walking<PathOp<PathUnquoteSpacesA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathUnquoteSpacesW", step(needs::texts) Walking<PathOp<PathUnquoteSpacesW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRemoveBlanksA", step(needs::texts) Walking<PathOp<PathRemoveBlanksA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRemoveBlanksW", step(needs::texts) Walking<PathOp<PathRemoveBlanksW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsFileSpecA", step(needs::texts) Walking<PathOp<PathIsFileSpecA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsFileSpecW", step(needs::texts) Walking<PathOp<PathIsFileSpecW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRemoveArgsA", step(needs::texts) Walking<PathOp<PathRemoveArgsA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRemoveArgsW", step(needs::texts) Walking<PathOp<PathRemoveArgsW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathGetArgsA", step(needs::texts) Walking<PathOp<PathGetArgsA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathGetArgsW", step(needs::texts) Walking<PathOp<PathGetArgsW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsUNCServerA", step(needs::texts) Walking<PathOp<PathIsUNCServerA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsUNCServerW", step(needs::texts) Walking<PathOp<PathIsUNCServerW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsUNCServerShareA", step(needs::texts) Walking<PathOp<PathIsUNCServerShareA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsUNCServerShareW", step(needs::texts) Walking<PathOp<PathIsUNCServerShareW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathQuoteSpacesA", step(needs::texts) Walking<PathOp<PathQuoteSpacesA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathQuoteSpacesW", step(needs::texts) Walking<PathOp<PathQuoteSpacesW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathAddExtensionA", step(needs::texts) Walking<PathOp<PathAddExtensionA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathAddExtensionW", step(needs::texts) Walking<PathOp<PathAddExtensionW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRenameExtensionA", step(needs::texts) Walking<PathOp<PathRenameExtensionA>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathRenameExtensionW", step(needs::texts) Walking<PathOp<PathRenameExtensionW>>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathCanonicalizeA", step(needs::texts) Walking<Canonicalize<Narrow>>) },
    api!(Shlwapi, "PathCanonicalizeW", step(needs::texts) Walking<Canonicalize<Wide>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathCombineA", step(needs::texts) Walking<Combine<Narrow>>) },
    api!(Shlwapi, "PathCombineW", step(needs::texts) Walking<Combine<Wide>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathAppendA", step(needs::texts) Walking<Append<Narrow>>) },
    api!(Shlwapi, "PathAppendW", step(needs::texts) Walking<Append<Wide>>),
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsDirectoryA", step(needs::guest) LookOp<PathIsDirectoryA>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathIsDirectoryW", step(needs::guest) LookOp<PathIsDirectoryW>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathFileExistsA", step(needs::guest) LookOp<PathFileExistsA>) },
    Api { widths: Widths::Narrow, ..api!(Shlwapi, "PathFileExistsW", step(needs::guest) LookOp<PathFileExistsW>) },
];

impl Carry<Shlwapi> for Probe {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shlwapi>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        let seen = match needs::file_look(ctx, self.api, self.name, self.wide)? {
            Looked::There(seen) => Ok(seen.attributes),
            Looked::Fail(error) => Err(error),
            Looked::Raise(_) => return Err(state("読めると確かめた名前を読めない")),
        };
        Ok(Carried::Now(seen, keep))
    }

    fn received(_: Arrived<'_>) -> Result<Self::Reply, End> {
        Err(state("その場で済む頼みに、戻りが届いた"))
    }
}
