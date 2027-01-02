//! shlwapi のパスの関数の表。処理は `sake_shlwapi_core::path::calls` にある。

use core::fmt::Debug;

use sake::end::End;
use sake::win::api::{Api, api};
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
    api!(Shlwapi, "PathRemoveFileSpecA", step(needs::texts) Walking<PathOp<PathRemoveFileSpecA>>),
    api!(Shlwapi, "PathRemoveFileSpecW", step(needs::texts) Walking<PathOp<PathRemoveFileSpecW>>),
    api!(Shlwapi, "PathFindFileNameA", step(needs::texts) Walking<PathOp<PathFindFileNameA>>),
    api!(Shlwapi, "PathFindFileNameW", step(needs::texts) Walking<PathOp<PathFindFileNameW>>),
    api!(Shlwapi, "PathFindExtensionA", step(needs::texts) Walking<PathOp<PathFindExtensionA>>),
    api!(Shlwapi, "PathFindExtensionW", step(needs::texts) Walking<PathOp<PathFindExtensionW>>),
    api!(Shlwapi, "PathRemoveBackslashA", step(needs::texts) Walking<PathOp<PathRemoveBackslashA>>),
    api!(Shlwapi, "PathRemoveBackslashW", step(needs::texts) Walking<PathOp<PathRemoveBackslashW>>),
    api!(Shlwapi, "PathAddBackslashA", step(needs::texts) Walking<PathOp<PathAddBackslashA>>),
    api!(Shlwapi, "PathAddBackslashW", step(needs::texts) Walking<PathOp<PathAddBackslashW>>),
    api!(Shlwapi, "PathStripPathA", step(needs::texts) Walking<PathOp<PathStripPathA>>),
    api!(Shlwapi, "PathStripPathW", step(needs::texts) Walking<PathOp<PathStripPathW>>),
    api!(Shlwapi, "PathIsRelativeA", step(needs::texts) Walking<PathOp<PathIsRelativeA>>),
    api!(Shlwapi, "PathIsRelativeW", step(needs::texts) Walking<PathOp<PathIsRelativeW>>),
    api!(Shlwapi, "PathIsUNCA", step(needs::texts) Walking<PathOp<PathIsUNCA>>),
    api!(Shlwapi, "PathIsUNCW", step(needs::texts) Walking<PathOp<PathIsUNCW>>),
    api!(Shlwapi, "PathIsNetworkPathA", step(needs::texts) Walking<PathOp<PathIsNetworkPathA>>),
    api!(Shlwapi, "PathIsNetworkPathW", step(needs::texts) Walking<PathOp<PathIsNetworkPathW>>),
    api!(Shlwapi, "PathIsRootA", step(needs::texts) Walking<PathOp<PathIsRootA>>),
    api!(Shlwapi, "PathIsRootW", step(needs::texts) Walking<PathOp<PathIsRootW>>),
    api!(Shlwapi, "PathStripToRootA", step(needs::texts) Walking<PathOp<PathStripToRootA>>),
    api!(Shlwapi, "PathStripToRootW", step(needs::texts) Walking<PathOp<PathStripToRootW>>),
    api!(Shlwapi, "PathSkipRootA", step(needs::texts) Walking<PathOp<PathSkipRootA>>),
    api!(Shlwapi, "PathSkipRootW", step(needs::texts) Walking<PathOp<PathSkipRootW>>),
    api!(Shlwapi, "PathFindNextComponentA", step(needs::texts) Walking<PathOp<PathFindNextComponentA>>),
    api!(Shlwapi, "PathFindNextComponentW", step(needs::texts) Walking<PathOp<PathFindNextComponentW>>),
    api!(Shlwapi, "PathGetDriveNumberA", step(needs::texts) Walking<PathOp<PathGetDriveNumberA>>),
    api!(Shlwapi, "PathGetDriveNumberW", step(needs::texts) Walking<PathOp<PathGetDriveNumberW>>),
    api!(Shlwapi, "PathRemoveExtensionA", step(needs::texts) Walking<PathOp<PathRemoveExtensionA>>),
    api!(Shlwapi, "PathRemoveExtensionW", step(needs::texts) Walking<PathOp<PathRemoveExtensionW>>),
    api!(Shlwapi, "PathUnquoteSpacesA", step(needs::texts) Walking<PathOp<PathUnquoteSpacesA>>),
    api!(Shlwapi, "PathUnquoteSpacesW", step(needs::texts) Walking<PathOp<PathUnquoteSpacesW>>),
    api!(Shlwapi, "PathRemoveBlanksA", step(needs::texts) Walking<PathOp<PathRemoveBlanksA>>),
    api!(Shlwapi, "PathRemoveBlanksW", step(needs::texts) Walking<PathOp<PathRemoveBlanksW>>),
    api!(Shlwapi, "PathIsFileSpecA", step(needs::texts) Walking<PathOp<PathIsFileSpecA>>),
    api!(Shlwapi, "PathIsFileSpecW", step(needs::texts) Walking<PathOp<PathIsFileSpecW>>),
    api!(Shlwapi, "PathRemoveArgsA", step(needs::texts) Walking<PathOp<PathRemoveArgsA>>),
    api!(Shlwapi, "PathRemoveArgsW", step(needs::texts) Walking<PathOp<PathRemoveArgsW>>),
    api!(Shlwapi, "PathGetArgsA", step(needs::texts) Walking<PathOp<PathGetArgsA>>),
    api!(Shlwapi, "PathGetArgsW", step(needs::texts) Walking<PathOp<PathGetArgsW>>),
    api!(Shlwapi, "PathIsUNCServerA", step(needs::texts) Walking<PathOp<PathIsUNCServerA>>),
    api!(Shlwapi, "PathIsUNCServerW", step(needs::texts) Walking<PathOp<PathIsUNCServerW>>),
    api!(Shlwapi, "PathIsUNCServerShareA", step(needs::texts) Walking<PathOp<PathIsUNCServerShareA>>),
    api!(Shlwapi, "PathIsUNCServerShareW", step(needs::texts) Walking<PathOp<PathIsUNCServerShareW>>),
    api!(Shlwapi, "PathQuoteSpacesA", step(needs::texts) Walking<PathOp<PathQuoteSpacesA>>),
    api!(Shlwapi, "PathQuoteSpacesW", step(needs::texts) Walking<PathOp<PathQuoteSpacesW>>),
    api!(Shlwapi, "PathAddExtensionA", step(needs::texts) Walking<PathOp<PathAddExtensionA>>),
    api!(Shlwapi, "PathAddExtensionW", step(needs::texts) Walking<PathOp<PathAddExtensionW>>),
    api!(Shlwapi, "PathRenameExtensionA", step(needs::texts) Walking<PathOp<PathRenameExtensionA>>),
    api!(Shlwapi, "PathRenameExtensionW", step(needs::texts) Walking<PathOp<PathRenameExtensionW>>),
    api!(Shlwapi, "PathCanonicalizeA", step(needs::texts) Walking<Canonicalize<Narrow>>),
    api!(Shlwapi, "PathCanonicalizeW", step(needs::texts) Walking<Canonicalize<Wide>>),
    api!(Shlwapi, "PathCombineA", step(needs::texts) Walking<Combine<Narrow>>),
    api!(Shlwapi, "PathCombineW", step(needs::texts) Walking<Combine<Wide>>),
    api!(Shlwapi, "PathAppendA", step(needs::texts) Walking<Append<Narrow>>),
    api!(Shlwapi, "PathAppendW", step(needs::texts) Walking<Append<Wide>>),
    api!(Shlwapi, "PathIsDirectoryA", step(needs::guest) LookOp<PathIsDirectoryA>),
    api!(Shlwapi, "PathIsDirectoryW", step(needs::guest) LookOp<PathIsDirectoryW>),
    api!(Shlwapi, "PathFileExistsA", step(needs::guest) LookOp<PathFileExistsA>),
    api!(Shlwapi, "PathFileExistsW", step(needs::guest) LookOp<PathFileExistsW>),
];

impl Carry<Shlwapi> for Probe {
    fn carry<N: Save + Clone + Debug + 'static>(self, ctx: &mut Ctx<'_, '_, Shlwapi>, keep: Keep<N>) -> Result<Carried<Self::Reply, N>, End> {
        let seen = match needs::file_look(ctx, self.api, self.name, self.text)? {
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
