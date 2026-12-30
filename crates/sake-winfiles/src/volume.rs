//! ディスクの空きとドライブの並び (kernel32 の `GetDiskFreeSpaceA`・`GetDiskFreeSpaceExA`・`GetLogicalDriveStringsA`)。
//!
//! sake の機械のドライブは C: だけ ([`sake::win::kernel32::folders`] の GetDriveTypeA と同じ) で、その大きさは sake の
//! 機械の決まり (`VOLUME`: 512 バイトのセクタ 8 つのクラスタが 16M 個の 64 GiB、空きはその半分) で、ホストの記憶域の
//! 大きさに依らない (同じゲストはどのホストでも同じ答えを読む)。Windows で測ったのは名前の形と最後のエラー、値の関係
//! (空き ≤ 全体、セクタとクラスタは 2 の冪、Ex の全体と空き = A のクラスタの数 × クラスタの大きさ、使える分 ≤ 空き。
//! guest/fileattr.golden の disk.*)。

use sake_host::{HostPath, StorageError};
use sake_kernel32_core::cases::Kernel32Case;
use sake_kernel32_core::counts::Clusters;
use sake_kernel32_core::files::drives::{Drives, Strings, mask};
use sake_num::host_len;
use sake_save::Save;
use sake_winapi::args::Capacity;
use sake_winapi::error::WinError;
use sake_winapi::guest::Va;
use sake_winapi::step::{Answer, Halt};

use crate::directories::Directories;
use crate::path::{BACKSLASH, COLON, Ending, MAX_PATH_CHARS, PathError, decode, encode_units, terminated};

mod drivetype;
mod information;
mod place;
#[cfg(kani)]
mod proofs;
#[cfg(test)]
pub(crate) mod tests;

pub use self::drivetype::{get_drive_type_a, get_drive_type_w};
pub use self::information::{get_volume_information_a, get_volume_information_w};
use self::place::{Place, Target, look};

const TRUE: u32 = 1;
const FALSE: u32 = 0;

/// 名前の文字の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Save)]
pub enum Chars {
    /// 既定の ANSI コードページのバイト (A 版の関数)。
    Ansi,
    /// UTF-16 (W 版の関数)。
    Wide,
}

/// 名前の指すものの種類。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// ファイル。
    File,
    /// ディレクトリ。
    Directory,
}

/// 読むために開けなかった `error` からわかる、名前の種類か無い理由。
///
/// # 契約
/// - 拒む: 名前の有無も種類もわからない失敗は `None`
/// - 後: ディレクトリなので開けなければ `Directory`、無ければ ERROR_FILE_NOT_FOUND、途中が無ければ ERROR_PATH_NOT_FOUND @kani(refused_opens)
#[must_use]
pub const fn refused_open(error: StorageError) -> Option<Result<Kind, WinError>> {
    match error {
        StorageError::IsDirectory => Some(Ok(Kind::Directory)),
        StorageError::NotFound => Some(Err(WinError::FILE_NOT_FOUND)),
        StorageError::PathNotFound => Some(Err(WinError::PATH_NOT_FOUND)),
        StorageError::AccessDenied | StorageError::AlreadyExists | StorageError::NotEmpty | StorageError::NotDirectory | StorageError::Failed => None,
    }
}

/// 記憶域に問う関数の触る所。
pub trait Volumes: Directories {
    /// 道筋がファイルかディレクトリか。無ければその理由の Windows のエラー。
    ///
    /// # Errors
    ///
    /// 名前の有無も種類もわからない記憶域の失敗は [`Halt::Storage`]。
    fn kind_of(&mut self, path: &HostPath, ending: Ending) -> Result<Result<Kind, WinError>, Halt>;
}

/// NULL の名前は拒み、`chars` の形の名前 `at` を単位で読む (A 版は受け取る名前のコードページで解く)。
///
/// # 契約
/// - 拒む: NULL の名前、MAX_PATH を超える名前、[`decode`] の扱わない名前
/// - 後: 名前の単位 @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
pub(crate) fn read_text(state: &mut dyn Volumes, at: Va, chars: Chars) -> Result<Vec<u16>, Halt> {
    if at.get() == 0 {
        return Err(Halt::Refused(Kernel32Case::NullName.into()));
    }
    let over = || Halt::Refused(Kernel32Case::NameOverMaxPath.into());
    match chars {
        Chars::Wide => state.guest().wide_string(at, MAX_PATH_CHARS.saturating_add(1))?.ok_or_else(over),
        Chars::Ansi => {
            let text = state.guest().c_string(at, MAX_PATH_CHARS.saturating_add(1))?.ok_or_else(over)?;
            decode(&text, state.name_page()).map_err(|error| match error {
                PathError::Unsupported(case) => Halt::Refused(case.into()),
                PathError::Guest(_) => Halt::Broken(sake_core::end::Broken::State("名前を文字にする変換がゲストのエラーを返した")),
            })
        }
    }
}

/// `out` が NULL でなければ `bytes` を書く。
fn put(state: &mut dyn Volumes, out: Va, bytes: &[u8]) -> Result<(), Halt> {
    if out.get() == 0 {
        return Ok(());
    }
    state.guest().write(out, bytes)
}

/// sake の機械の C: の形。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Volume {
    /// クラスタあたりのセクタ。
    sectors_per_cluster: u32,
    /// セクタあたりのバイト。
    bytes_per_sector: u32,
    /// 空いているクラスタ。
    free_clusters: u32,
    /// 全てのクラスタ。
    clusters: u32,
}

/// sake の機械の C: (64 GiB、空き 32 GiB)。
const VOLUME: Volume = Volume { sectors_per_cluster: 8, bytes_per_sector: 512, free_clusters: 0x0080_0000, clusters: 0x0100_0000 };

impl Volume {
    /// クラスタの数 `clusters` のバイト。
    ///
    /// # 契約
    /// - 後: `clusters` × クラスタあたりのセクタ × セクタあたりのバイト (`VOLUME` の形では u64 で溢れない、溢れる形は u64 の上限で止まる) @test(sake::guests fileattr::the_default_host_matches_windows) @kani(volume_values_are_consistent)
    fn bytes(self, clusters: u32) -> u64 {
        Clusters { clusters, sectors: self.sectors_per_cluster, bytes: self.bytes_per_sector }.total()
    }
}

/// 関数の形 (無いディレクトリの答えだけが違う)。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// GetDiskFreeSpaceA (無いディレクトリは ERROR_FILE_NOT_FOUND)。
    Clusters,
    /// GetDiskFreeSpaceExA (無いディレクトリは ERROR_PATH_NOT_FOUND)。
    Bytes,
}

/// 名前の指すもの `place` のドライブの空きを答えない理由。
///
/// # 契約
/// - 後: ドライブの根と在るディレクトリ (区切りで終わらなくてもよい) は `None`。空の名前・C: でないドライブ・途中の無い名前は ERROR_PATH_NOT_FOUND、`\\?\C:` は ERROR_INVALID_FUNCTION、使えない名前は ERROR_INVALID_NAME、ファイルは ERROR_DIRECTORY、無いディレクトリは `form` が `Clusters` なら ERROR_FILE_NOT_FOUND で `Bytes` なら ERROR_PATH_NOT_FOUND @kani(drive_root_forms) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
const fn free_refusal(place: Place, form: Form) -> Option<WinError> {
    match (place.target, form) {
        (Target::Root | Target::Directory, _) => None,
        (Target::Empty | Target::OtherDrive | Target::NoPath, _) | (Target::NoFile, Form::Bytes) => Some(WinError::PATH_NOT_FOUND),
        (Target::NoFile, Form::Clusters) => Some(WinError::FILE_NOT_FOUND),
        (Target::Device, _) => Some(WinError::INVALID_FUNCTION),
        (Target::Invalid, _) => Some(WinError::INVALID_NAME),
        (Target::File, _) => Some(WinError::DIRECTORY),
    }
}

/// 答えられない名前の指すもの `place` で、GetDiskFreeSpace がセクタあたりのバイトの出し先を 0 にするか。Windows 実機は名前を
/// 開く前に 0 を書き、名前にならない空の名前と、開けるドライブの装置だけは書かない。
///
/// # 契約
/// - 後: 空の名前と `\\?\C:` は偽、他は真 @kani(drive_root_forms) @test(sake::guests volinfo::the_default_host_matches_windows)
const fn clears_bytes(place: Place) -> bool {
    match place.target {
        Target::Empty | Target::Device => false,
        Target::Root | Target::OtherDrive | Target::Invalid | Target::File | Target::Directory | Target::NoFile | Target::NoPath => true,
    }
}

/// `GetDiskFreeSpace` の A 版と W 版。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの。書けない出力先はアクセス違反
/// - 後: ドライブが C: なら、NULL でない出力先へクラスタのセクタ数・セクタのバイト数・空きと全体のクラスタ数を書いて TRUE (最後のエラーは変えない)。他は [`free_refusal`] のエラーで FALSE (バイト数の出力先は [`clears_bytes`] なら 0) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
fn disk_free_space(state: &mut dyn Volumes, chars: Chars, (root, sectors, bytes, free, total): (Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let place = look(state, root, chars)?;
    if let Some(error) = free_refusal(place, Form::Clusters) {
        if clears_bytes(place) {
            put(state, bytes, &0u32.to_le_bytes())?;
        }
        return Ok(Answer::fail(error, FALSE));
    }
    for (out, value) in [(sectors, VOLUME.sectors_per_cluster), (bytes, VOLUME.bytes_per_sector), (free, VOLUME.free_clusters), (total, VOLUME.clusters)] {
        put(state, out, &value.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}

/// `GetDiskFreeSpaceA` (名前は既定の ANSI コードページ)。
///
/// # Errors
/// [`look`] の拒むものと書けない出力先。
pub fn get_disk_free_space_a(state: &mut dyn Volumes, args: (Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    disk_free_space(state, Chars::Ansi, args)
}

/// [`get_disk_free_space_a`] の UTF-16 版。
///
/// # Errors
/// [`look`] の拒むものと書けない出力先。
pub fn get_disk_free_space_w(state: &mut dyn Volumes, args: (Va, Va, Va, Va, Va)) -> Result<Answer, Halt> {
    disk_free_space(state, Chars::Wide, args)
}

/// `GetDiskFreeSpaceEx` の A 版と W 版。
///
/// # 契約
/// - 拒む: [`look`] の拒むもの。書けない出力先はアクセス違反
/// - 後: ドライブが C: なら、NULL でない出力先へ使える空きのバイト (空きと同じ)・全体のバイト・空きのバイトを書いて TRUE (最後のエラーは変えない)。他は [`free_refusal`] のエラーで FALSE (disk.*) @test(sake::guests fileattr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
fn disk_free_space_ex(state: &mut dyn Volumes, chars: Chars, (root, available, total, free): (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    let place = look(state, root, chars)?;
    if let Some(error) = free_refusal(place, Form::Bytes) {
        return Ok(Answer::fail(error, FALSE));
    }
    let free_bytes = VOLUME.bytes(VOLUME.free_clusters);
    for (out, value) in [(available, free_bytes), (total, VOLUME.bytes(VOLUME.clusters)), (free, free_bytes)] {
        put(state, out, &value.to_le_bytes())?;
    }
    Ok(Answer::new(TRUE))
}

/// `GetDiskFreeSpaceExA`。
///
/// # Errors
/// [`look`] の拒むものと書けない出力先。
pub fn get_disk_free_space_ex_a(state: &mut dyn Volumes, args: (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    disk_free_space_ex(state, Chars::Ansi, args)
}

/// `GetDiskFreeSpaceExW`。
///
/// # Errors
/// [`look`] の拒むものと書けない出力先。
pub fn get_disk_free_space_ex_w(state: &mut dyn Volumes, args: (Va, Va, Va, Va)) -> Result<Answer, Halt> {
    disk_free_space_ex(state, Chars::Wide, args)
}

/// 機械のドライブの文字。ドライブは C: だけ。
const DRIVES: [u8; 1] = *b"C";

/// `GetLogicalDrives`: 機械のドライブのビットの並び ([`mask`])。最後のエラーは変えない。
///
/// # Errors
/// 止まらない。
pub const fn get_logical_drives(_: &mut dyn Volumes, (): ()) -> Result<Answer, Halt> {
    Ok(Answer::new(mask(&DRIVES)))
}

/// 機械のドライブの根を並べて書く (A 版と W 版の GetLogicalDriveStrings)。
///
/// # 契約
/// - 拒む: なし。書く先に書けなければ access violation
/// - 後: [`Drives::strings_in`] の数だけ、それぞれ 0 で終わるドライブの根 ([`DRIVES`] の `x:\`) を文字の形 `chars` で並べて終わりの 0 を書き (一つも書かなければ終わりの 0 も書かない)、長さを文字の数で返す。最後のエラーは変えない @test(sake::guests drivestr::the_default_host_matches_windows) @test(sake::guests volinfo::the_default_host_matches_windows)
fn logical_drive_strings(state: &mut dyn Volumes, chars: Chars, size: u32, buffer: Va) -> Result<Answer, Halt> {
    let broken = |message| Halt::Broken(sake_core::end::Broken::State(message));
    let count = u32::try_from(DRIVES.len()).map_err(|_| broken("ドライブの数"))?;
    let Strings { written, returned } = Drives(count).strings_in(size);
    let mut roots: Vec<u16> = Vec::new();
    for letter in DRIVES.iter().take(host_len(written)) {
        roots.extend([u16::from(*letter), COLON, BACKSLASH, 0]);
    }
    if roots.is_empty() {
        return Ok(Answer::new(returned));
    }
    let bytes = match chars {
        Chars::Wide => terminated(&roots),
        // 根は ASCII だけなので、どの既定の ANSI コードページでも一つの単位が一つのバイト。
        Chars::Ansi => {
            roots.push(0);
            encode_units(&roots, state.code_page()).map_err(|_| broken("ドライブの根を ANSI にできない"))?
        }
    };
    state.guest().write(buffer, &bytes)?;
    Ok(Answer::new(returned))
}

/// `GetLogicalDriveStringsA`。
///
/// # Errors
/// 書けない出力先。
pub fn get_logical_drive_strings_a(state: &mut dyn Volumes, (Capacity(size), buffer): (Capacity, Va)) -> Result<Answer, Halt> {
    logical_drive_strings(state, Chars::Ansi, size, buffer)
}

/// `GetLogicalDriveStringsW`。
///
/// # Errors
/// 書けない出力先。
pub fn get_logical_drive_strings_w(state: &mut dyn Volumes, (Capacity(size), buffer): (Capacity, Va)) -> Result<Answer, Halt> {
    logical_drive_strings(state, Chars::Wide, size, buffer)
}
