//! `sake` と同じく、Linux の x86-64 では non-PIE で link する (起動の再配置の数を、測る数に混ぜない)。

#[path = "../sake-cli/build/no_pie.rs"]
mod no_pie;

fn main() {
    no_pie::link_without_pie();
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=../sake-cli/build/no_pie.rs");
}
