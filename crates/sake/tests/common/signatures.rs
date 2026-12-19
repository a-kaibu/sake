//! 合成するプログラムが呼ぶ候補: kernel32 の関数の名前と引数の数 (gate.rs と translated.rs が使う)。

use sake::win::api::{Dll, module};
use sake_testkit::synth::Signature;

/// 表にある kernel32 の全ての関数の名前と引数の数 (表の順)。
pub fn kernel32() -> Vec<Signature> {
    module(Dll::Kernel32).into_iter().map(|api| (api.name, api.args)).collect()
}
