//! `include!` する表を `OUT_DIR` に作る。書き方と、変わったときに作り直す印は sake-tablegen が持つ。

#[path = "build/charsets.rs"]
mod charsets;
#[path = "build/joined.rs"]
mod joined;

use sake_tablegen::{Done, emit, places, write};

fn main() -> Done {
    let (guest, out) = places()?;
    emit(&out, &guest.join("charset.golden"), "charset_table.rs", charsets::generate)?;
    // 重なる字の三色の濃さの組は、標本の組から数える。
    write(&out, "joined_table.rs", &joined::generate()?)
}
