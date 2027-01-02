//! ホストのディレクトリを、Linux のコマンドの木に写す窓口。ファイルの中身は写さず、読むときに取りに行く。

use sake_files::store::{Borrowed, Key, Outside};
use sake_files::{Hosted, Stamp, Time};
use sake_linux::disk::Disk;

use super::*;
use crate::host::JsOrigin;

/// 次の [`sake_run_linux`] の木に置く一つの物。
pub(super) struct Mounted {
    /// 根からの名前。
    path: Vec<u8>,
    what: What,
    time: Time,
}

/// 置く物の種類。
enum What {
    Folder,
    /// ホストの中身を持つファイル。
    File(Borrowed),
    /// 指す名前。
    Link(Vec<u8>),
}

/// 次の [`sake_mount`] の名前の領域を `len` バイトにし、その先頭を返す (JavaScript が、根からの名前と、リンクなら指す名前を続けて書く)。
///
/// # 契約
/// - 後: 名前の領域を 0 の `len` バイトにし、その先頭を返す (次の sake_mount が使って空にする) @test(a_dynamic_linux_program_runs_from_a_mounted_folder)
#[unsafe(no_mangle)]
pub extern "C" fn sake_mount_name(len: usize) -> *mut u8 {
    MOUNT_NAME.with(|name| fresh(name, len))
}

/// 名前の領域の先頭 `path` バイトを名前とする物を、次の [`sake_run_linux`] の木に足す。`kind` は 0 がディレクトリ、1 が
/// ホストの番号 `key` の `size` バイトのファイル、2 が残りのバイトを指すシンボリックリンク。時刻は `seconds` と `nanos`。
///
/// # 契約
/// - 拒む: `path` が名前の領域より長いか、`kind` が他の番号なら 1
/// - 後: 足したら 0 @test(a_dynamic_linux_program_runs_from_a_mounted_folder)
#[unsafe(no_mangle)]
pub extern "C" fn sake_mount(kind: u32, path: usize, key: u64, size: u64, seconds: i64, nanos: u32) -> u32 {
    let mut name = MOUNT_NAME.with(taken);
    if path > name.len() {
        return 1;
    }
    let target = name.split_off(path);
    let what = match kind {
        0 => What::Folder,
        1 => What::File(Borrowed { key: Key(key), size }),
        2 => What::Link(target),
        _ => return 1,
    };
    MOUNTS.with(|mounts| mounts.borrow_mut().push(Mounted { path: name, what, time: Time { seconds, nanos } }));
    0
}

/// [`sake_mount`] で足した物を、足した順に `disk` に置く (足したものは残らない)。
///
/// # 契約
/// - 拒む: 置けない物があれば、その名前と理由
/// - 後: 全ての物が木にある @test(a_dynamic_linux_program_runs_from_a_mounted_folder)
pub(super) fn place(disk: &mut Disk<Outside<JsOrigin>>) -> Result<(), String> {
    for Mounted { path, what, time } in MOUNTS.with(|mounts| core::mem::take(&mut *mounts.borrow_mut())) {
        let stamp = Stamp::At(time);
        let placed = match what {
            What::Folder => disk.host_put(&path, Hosted::Folder(stamp)),
            What::File(far) => disk.host_lend(&path, far, stamp),
            What::Link(to) => disk.host_put(&path, Hosted::Link(&to, stamp)),
        };
        placed.map_err(|failure| format!("error mount {}: {failure:?}\n", String::from_utf8_lossy(&path)))?;
    }
    Ok(())
}
