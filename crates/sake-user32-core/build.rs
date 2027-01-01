//! 測った出力 (guest/) から、`include!` するキーの配列の表を `OUT_DIR` に作る。

#[path = "build/keys.rs"]
mod keys;
#[path = "build/accesskeys.rs"]
mod accesskeys;
#[path = "build/firstcalls.rs"]
mod firstcalls;
#[path = "build/metrics.rs"]
mod metrics;
#[path = "build/oem.rs"]
mod oem;
#[path = "build/spi.rs"]
mod spi;
#[path = "build/syscolor.rs"]
mod syscolor;

use std::path::Path;

use sake_tablegen::{Done, emit, of, places, read, write};

/// SystemParametersInfoA と SystemParametersInfoW の表 (最初の呼び出しの golden は [`spi::FIRST_ACTIONS`])。
fn spi_tables(guest: &Path, out: &Path) -> Done {
    let mut firsts = Vec::new();
    for (action, name) in spi::FIRST_ACTIONS {
        firsts.push((action, read(&guest.join(format!("{name}.golden")))?));
    }
    let narrow = read(&guest.join("spi.golden"))?;
    let mut table = of("spi.golden", spi::system_parameters(&narrow, &firsts))?;
    table.push_str(&of("spiw.golden", spi::wide_parameters(&narrow, &read(&guest.join("spiw.golden"))?))?);
    write(out, "spi_table.rs", &table)
}

/// GetSystemMetrics の表。
fn metrics_tables(guest: &Path, out: &Path) -> Done {
    let [every, first, once] = ["metrics.golden", "metricfirst.golden", "oncemetricall.golden"].map(|name| read(&guest.join(name)));
    write(out, "metrics_table.rs", &of("metrics.golden", metrics::metrics(&every?, &first?, &once?))?)
}

fn main() -> Done {
    let (guest, out) = places()?;
    emit(&out, &guest.join("dcstate.golden"), "syscolor_table.rs", syscolor::system_colors)?;
    emit(&out, &guest.join("oemchar.golden"), "oem_table.rs", oem::generate)?;
    emit(&out, &guest.join("keynames.golden"), "keys_table.rs", keys::generate)?;
    spi_tables(&guest, &out)?;
    metrics_tables(&guest, &out)?;
    emit(&out, &guest.join("dxutwin.golden"), "access_keys_table.rs", accesskeys::generate)
}
