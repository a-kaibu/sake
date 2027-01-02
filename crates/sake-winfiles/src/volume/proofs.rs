//! sake の機械の C: の値の関係 (Windows で測った関係を満たすこと) と、ドライブの名前の形。Windows との照合は
//! guest/fileattr.c・guest/trialmisc.c・guest/volinfo.c の縦断試験。

use super::drivetype::drive_type;
use super::information::{Room, refusal, room, writes};
use super::place::{Place, Spelling, Target, spelling};
use super::{Form, VOLUME, clears_bytes, free_refusal};
use super::{Encoding, Kind, refused_open};
use sake_host::StorageError;
use crate::path::{BACKSLASH, COLON, DOT, QUESTION, separator};
use sake_winapi::error::WinError;

/// 空き ≤ 全体、セクタとクラスタの大きさは 2 の冪、バイトの値は u64 に収まり、クラスタの数から決まる。どのクラスタの数でも溢れない。
#[kani::proof]
#[kani::unwind(1)]
fn volume_values_are_consistent() {
    assert!(VOLUME.free_clusters <= VOLUME.clusters);
    assert!(VOLUME.bytes_per_sector.is_power_of_two() && VOLUME.sectors_per_cluster.is_power_of_two());
    let clusters: u32 = kani::any();
    let bytes = VOLUME.bytes(clusters);
    // VOLUME のクラスタの大きさ (4096 バイト) では 32 ビットのどの数でも溢れない。
    assert_eq!(u128::from(bytes), u128::from(clusters) * u128::from(VOLUME.sectors_per_cluster) * u128::from(VOLUME.bytes_per_sector));
    assert!(VOLUME.bytes(VOLUME.free_clusters) <= VOLUME.bytes(VOLUME.clusters));
    assert_eq!(free_refusal(Place { target: Target::NoFile, closed: kani::any() }, Form::Clusters), Some(WinError::FILE_NOT_FOUND));
}

/// 任意の名前の指すもの。
fn any_place() -> Place {
    let all = [
        Target::Empty,
        Target::Root,
        Target::OtherDrive,
        Target::Device,
        Target::Invalid,
        Target::File,
        Target::Directory,
        Target::NoFile,
        Target::NoPath,
    ];
    let index: usize = kani::any();
    kani::assume(index < all.len());
    Place { target: all[index], closed: kani::any() }
}

/// 三つの関数の答えの関係: ボリュームの情報を答える名前は、固定のドライブで空きも答える。在るものを指さない名前はどれも
/// 答えない。固定のドライブと答えるのは区切りで終わる名前だけ。
#[kani::proof]
#[kani::unwind(1)]
fn drive_root_forms() {
    let place = any_place();
    let present = matches!(place.target, Target::Root | Target::File | Target::Directory);
    let (kind, note) = drive_type(place);
    assert_eq!(kind == 3, place.closed && present);
    assert_eq!(note.is_some(), place.closed && place.target == Target::Directory);
    assert!(clears_bytes(place) || free_refusal(place, Form::Clusters).is_some());
    for_form(place, Form::Clusters);
    for_form(place, Form::Bytes);
    assert_eq!(refusal(place).is_none(), place.closed && place.target == Target::Root);
    if refusal(place).is_none() {
        assert_eq!((kind, note), (3, None));
        assert!(free_refusal(place, Form::Clusters).is_none());
    }
}

/// 空きを答えるのは、根と在るディレクトリだけ (終わり方に依らない)。形で違うのは無いディレクトリだけ。
fn for_form(place: Place, form: Form) {
    let answer = free_refusal(place, form);
    assert_eq!(answer.is_none(), matches!(place.target, Target::Root | Target::Directory));
    if place.target != Target::NoFile {
        assert_eq!(answer, free_refusal(place, Form::Bytes));
    }
}

/// 7 単位までの全ての名前の形: 根と決めるのは `C:` で始まるか `\\?\C:\`・`\\.\C:\` の名前だけで、ファイルの名前に回す形の
/// 終わり方は最後の単位と同じ。
#[kani::proof]
#[kani::unwind(9)]
fn drive_names() {
    let units: [u16; 7] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= 7);
    let name = &units[..len];
    let is_c = |unit: u16| unit == 0x43 || unit == 0x63;
    let prefixed = len >= 4 && units[0] == BACKSLASH && units[1] == BACKSLASH && (units[2] == QUESTION || units[2] == DOT) && units[3] == BACKSLASH;
    let closed = len > 0 && separator(units[len - 1]);
    match spelling(name) {
        Spelling::Known(place) => match place.target {
            Target::Empty => assert_eq!(len, 0),
            Target::Root => {
                assert!(place.closed);
                assert!((is_c(units[0]) && units[1] == COLON && len >= 2) || (prefixed && len == 7 && is_c(units[4]) && units[5] == COLON && units[6] == BACKSLASH));
            }
            Target::OtherDrive => assert!((len >= 2 && units[1] == COLON && !is_c(units[0])) || (prefixed && len == 7 && !is_c(units[4]))),
            Target::Device => assert!(prefixed && len == 6 && is_c(units[4]) && units[5] == COLON && !place.closed),
            Target::Invalid => assert!(len >= 1 && units[1] != COLON || units[0] == COLON),
            Target::File | Target::Directory | Target::NoFile | Target::NoPath => unreachable!(),
        },
        Spelling::Path(ends) => assert!(len >= 1 && ends == closed),
        Spelling::Unmeasured => assert!(len >= 2 && separator(units[0]) && separator(units[1])),
    }
}

/// 入れ物の全ての大きさ: 足りると答えれば名前と終わりの 0 が入り、無い入れ物は大きさを見ない。
#[kani::proof]
#[kani::unwind(1)]
fn volume_information_rooms() {
    let (given, size, least, length): (bool, u32, u32, u32) = (kani::any(), kani::any(), kani::any(), kani::any());
    kani::assume(least <= length);
    let answer = room(given, size, least, length);
    assert_eq!(answer == Room::Enough, !given || size > length);
    assert_eq!(answer == Room::Unusable, given && size < least);
}

/// 書くものは前から順で、全て書いたときだけ止まった理由が無く、足りない入れ物には書かない。
#[kani::proof]
#[kani::unwind(1)]
fn volume_information_writes() {
    let rooms = [Room::Enough, Room::Short, Room::Unusable];
    let (one, two): (usize, usize) = (kani::any(), kani::any());
    kani::assume(one < 3 && two < 3);
    let (label, system) = (rooms[one], rooms[two]);
    let wide = writes(Encoding::Wide, label, system);
    let narrow = writes(Encoding::Ansi, label, system);
    assert_eq!(wide.error, narrow.error);
    assert_eq!((wide.serial, wide.system), (narrow.serial, narrow.system));
    assert_eq!(wide.error.is_none(), wide.system);
    assert_eq!(narrow.label, narrow.system);
    assert_eq!(wide.label, wide.serial);
    assert!(!wide.label || label == Room::Enough);
    assert!(!wide.system || (system == Room::Enough && wide.serial));
}

/// 記憶域の全ての失敗のうち、ディレクトリ・無い・途中が無いの三つだけに答え、ファイルとは決して答えない。
#[kani::proof]
#[kani::unwind(1)]
fn refused_opens() {
    let error = match kani::any::<u8>() % 8 {
        0 => StorageError::IsDirectory,
        1 => StorageError::NotFound,
        2 => StorageError::PathNotFound,
        3 => StorageError::AccessDenied,
        4 => StorageError::AlreadyExists,
        5 => StorageError::NotEmpty,
        6 => StorageError::NotDirectory,
        _ => StorageError::Failed,
    };
    let answer = refused_open(error);
    assert_eq!(answer.is_some(), matches!(error, StorageError::IsDirectory | StorageError::NotFound | StorageError::PathNotFound));
    match answer {
        Some(Ok(kind)) => assert!(kind == Kind::Directory && error == StorageError::IsDirectory),
        Some(Err(missing)) => assert_eq!(missing == WinError::FILE_NOT_FOUND, error == StorageError::NotFound),
        None => {}
    }
}
