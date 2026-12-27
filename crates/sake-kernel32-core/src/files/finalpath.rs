//! GetFinalPathNameByHandle の旗の計算。

/// GetFinalPathNameByHandle が答えに使う旗 (他の旗は見ない、guest/finalpath.golden の flags)。
const SEEN_FLAGS: u32 = 0xF;
/// VOLUME_NAME_GUID
const VOLUME_NAME_GUID: u32 = 1;
/// VOLUME_NAME_NT
const VOLUME_NAME_NT: u32 = 2;
/// VOLUME_NAME_NONE
const VOLUME_NAME_NONE: u32 = 4;
/// FILE_NAME_OPENED
const FILE_NAME_OPENED: u32 = 8;

/// 名前の頭に付ける形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Volume {
    /// `\\?\C:` (VOLUME_NAME_DOS)。
    Dos,
    /// 無し (VOLUME_NAME_NONE)。
    None,
}

/// ボリュームの形の旗が二つ以上ある。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ManyForms;

/// 旗 `flags` の頭の形。`Ok(None)` は測れないボリュームの名前 (GUID と NT の形)。
///
/// # 契約
/// - 拒む: ボリュームの形の旗が二つ以上なら [`ManyForms`] @kani(final_path_forms)
/// - 後: GUID と NT の形は None、他は頭の形 (下の 4 ビットより上と FILE_NAME_OPENED は見ない) @kani(final_path_forms) @test(sake::guests finalpath::the_default_host_matches_windows)
pub const fn volume_of(flags: u32) -> Result<Option<Volume>, ManyForms> {
    match flags & SEEN_FLAGS & !FILE_NAME_OPENED {
        0 => Ok(Some(Volume::Dos)),
        VOLUME_NAME_NONE => Ok(Some(Volume::None)),
        VOLUME_NAME_GUID | VOLUME_NAME_NT => Ok(None),
        _ => Err(ManyForms),
    }
}

#[cfg(kani)]
mod proofs;
