//! 実行ファイルを Linux の x86-64 では non-PIE で link する (起動の再配置を無くす。理由は sake-cli/build/no_pie.rs)。

#[path = "../sake-cli/build/no_pie.rs"]
mod no_pie;

fn main() {
    no_pie::link_without_pie();
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-changed=../sake-cli/build/no_pie.rs");
}
