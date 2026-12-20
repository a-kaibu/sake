//! ユーザーモードだけで済む kernel32 の関数 (クリティカルセクションの出入り・最後のエラー・スレッドとプロセスの
//! 番号・TLS の値)。Windows では ntdll・kernelbase がシステムコールなしで済ませる関数で、sake ではゲストの中で
//! 動く C の DLL (sake-crt の kernelbase.dll、guest/crt/kernelbase.c) が持つ。互換層の境界を出ないので、呼び出しに
//! 翻訳したコードの出入りも互換層の処理も要らない。
//!
//! kernel32 のこれらの名前は、import・転送・GetProcAddress のどれでも kernelbase.dll の同じ名前の export に
//! 結びつける (互換層の関数の表には無い)。プロセスの初めに、実行ファイルの依存より先に kernelbase.dll を読む。

use crate::end::End;
use crate::pe::Symbol;

use super::Windows;
use super::api::Dll;

/// ゲストの中で動く kernel32 の関数を持つ DLL。
pub(super) const USERLAND: &str = "kernelbase.dll";

/// kernelbase.dll の同じ名前の export に結びつける kernel32 の関数。
pub(super) const IN_GUEST: [&str; 10] = [
    "EnterCriticalSection",
    "TryEnterCriticalSection",
    "LeaveCriticalSection",
    "GetLastError",
    "SetLastError",
    "GetCurrentThreadId",
    "GetCurrentProcessId",
    "IsDebuggerPresent",
    "TlsGetValue",
    "TlsSetValue",
];

/// モジュール `module` の `symbol` が kernelbase.dll の関数なら、その名前。
///
/// # 契約
/// - 拒む: kernel32 でないか、名前が IN_GUEST に無ければ `None` @test(every_userland_function_is_exported_by_kernelbase_and_not_by_the_tables)
/// - 後: IN_GUEST の同じ名前
#[flux_rs::sig(fn(&str, &Symbol) -> Option<&str>)]
fn in_guest(module: &str, symbol: &Symbol) -> Option<&'static str> {
    let Symbol::Name(name) = symbol else { return None };
    if Dll::named(module) != Some(Dll::Kernel32) {
        return None;
    }
    IN_GUEST.into_iter().find(|known| known == name)
}

impl Windows {
    /// kernel32 の `symbol` がゲストの中で動く関数なら、kernelbase.dll のその export のアドレス。
    ///
    /// 篩型で絞らない: アドレスは kernelbase.dll を置いた所によって決まる。
    ///
    /// # 契約
    /// - 拒む: ゲストの中で動く関数でなければ `Ok(None)`。kernelbase.dll を読み込んでいないか export が無ければ `End`
    /// - 後: kernelbase.dll の同じ名前の export のアドレス @test(sake::guests critsec::the_default_host_matches_windows)
    /// - 変える: self
    /// - 失敗: 変えうる self — export を引けないと分かった所で止まる
    #[flux_rs::sig(fn(&mut Self, &str, &Symbol) -> Result<Option<u32>, End>)]
    pub(super) fn guest_entry(&mut self, module: &str, symbol: &Symbol) -> Result<Option<u32>, End> {
        let Some(name) = in_guest(module, symbol) else { return Ok(None) };
        self.export(USERLAND, &Symbol::Name(name.to_owned())).map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::{IN_GUEST, USERLAND};
    use crate::win::api::{Dll, find};

    /// ゲストの中で動くどの関数も kernelbase.dll が export し、互換層の kernel32 の表には無い (二つの実装が
    /// 食い違わない)。
    #[test]
    fn every_userland_function_is_exported_by_kernelbase_and_not_by_the_tables() {
        let bytes = super::super::modules::runtime(USERLAND).unwrap();
        let image = crate::pe::parse_dll_with_export_names(bytes, &[]).unwrap();
        for name in IN_GUEST {
            assert!(image.exports.by_name(name).is_some(), "{name} を kernelbase.dll が export しない");
            assert!(find(Dll::Kernel32, name).is_none(), "{name} が互換層の kernel32 の表にもある");
        }
    }
}
