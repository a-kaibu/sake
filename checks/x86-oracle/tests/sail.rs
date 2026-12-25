//! 64 ビットの参照実行器 (sake-x64) と、x86 の形式意味論 sail-x86 の模型の差分試験。模型は checks/sail-x86/CMakeLists.txt が作る。

use x86_oracle::sail::{Sail, Vendor};
use x86_oracle::x64::{Peer, agree};

/// 模型の仕様書を `vendor` のものにして比べる。
fn agree_with_the_model(vendor: Vendor) {
    let program = std::env::var_os("SAIL_STEP").expect("SAIL_STEP に checks/sail-x86 の作った sail-step の絶対の道筋を渡す");
    agree(move || Sail::new(&program, vendor), Peer::Model(vendor));
}

/// Intel の仕様書の模型。
#[test]
fn random_instructions_match_the_intel_model() {
    agree_with_the_model(Vendor::Intel);
}

/// AMD の仕様書の模型。
#[test]
fn random_instructions_match_the_amd_model() {
    agree_with_the_model(Vendor::Amd);
}
