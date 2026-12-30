//! 測った出力 (guest/) から、`include!` するキーの配列の表を `OUT_DIR` に作る。

#[path = "build/keys.rs"]
mod keys;
#[path = "build/accesskeys.rs"]
mod accesskeys;
#[path = "build/oem.rs"]
mod oem;
#[path = "build/syscolor.rs"]
mod syscolor;

use sake_tablegen::{Done, emit, places};

fn main() -> Done {
    let (guest, out) = places()?;
    emit(&out, &guest.join("dcstate.golden"), "syscolor_table.rs", syscolor::system_colors)?;
    emit(&out, &guest.join("oemchar.golden"), "oem_table.rs", oem::generate)?;
    emit(&out, &guest.join("keynames.golden"), "keys_table.rs", keys::generate)?;
    emit(&out, &guest.join("dxutwin.golden"), "access_keys_table.rs", accesskeys::generate)
}
