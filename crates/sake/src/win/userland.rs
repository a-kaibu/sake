//! ユーザーモードだけで済む関数 (kernel32 のクリティカルセクションの出入り・最後のエラー・スレッドとプロセスの
//! 番号・TLS の値と、user32 の PeekMessageA の「列が空」の答え)。Windows では ntdll・kernelbase・user32 が
//! システムコールなしで済ませる関数で、sake ではゲストの中で動く C の DLL (sake-crt の kernelbase.dll、
//! guest/crt/kernelbase.c) が持つ。互換層の境界を出ないので、呼び出しに翻訳したコードの出入りも互換層の処理も
//! 要らない。
//!
//! これらの名前は、import・転送・GetProcAddress のどれでも kernelbase.dll の同じ名前の export に結びつける
//! (互換層の関数の表には無い)。プロセスの初めに、実行ファイルの依存より先に kernelbase.dll を読む。

use crate::end::End;
use crate::pe::Symbol;

use super::Windows;
use super::api::Dll;

/// ゲストの中で動く関数を持つ DLL。
pub(super) const USERLAND: &str = "kernelbase.dll";

/// kernelbase.dll の同じ名前の export に結びつける関数 (DLL と名前)。
pub(super) const IN_GUEST: [(Dll, &str); 11] = [
    (Dll::Kernel32, "EnterCriticalSection"),
    (Dll::Kernel32, "TryEnterCriticalSection"),
    (Dll::Kernel32, "LeaveCriticalSection"),
    (Dll::Kernel32, "GetLastError"),
    (Dll::Kernel32, "SetLastError"),
    (Dll::Kernel32, "GetCurrentThreadId"),
    (Dll::Kernel32, "GetCurrentProcessId"),
    (Dll::Kernel32, "IsDebuggerPresent"),
    (Dll::Kernel32, "TlsGetValue"),
    (Dll::Kernel32, "TlsSetValue"),
    (Dll::User32, "PeekMessageA"),
];

/// モジュール `module` の `symbol` が kernelbase.dll の関数なら、その名前。
///
/// # 契約
/// - 拒む: DLL と名前の組が IN_GUEST に無ければ `None` @test(every_userland_function_is_exported_by_kernelbase_and_not_by_the_tables)
/// - 後: IN_GUEST の同じ名前
#[flux_rs::sig(fn(&str, &Symbol) -> Option<&str>)]
fn in_guest(module: &str, symbol: &Symbol) -> Option<&'static str> {
    let Symbol::Name(name) = symbol else { return None };
    let dll = Dll::named(module)?;
    for (owner, known) in IN_GUEST {
        if owner == dll && known == name {
            return Some(known);
        }
    }
    None
}

impl Windows {
    /// `module` の `symbol` がゲストの中で動く関数なら、kernelbase.dll のその export のアドレス。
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
    use crate::win::api::find;

    /// ゲストの中で動くどの関数も kernelbase.dll が export し、互換層のその DLL の表には無い (二つの実装が
    /// 食い違わない)。
    #[test]
    fn every_userland_function_is_exported_by_kernelbase_and_not_by_the_tables() {
        let bytes = super::super::modules::runtime(USERLAND).unwrap();
        let image = crate::pe::parse_dll_with_export_names(bytes, &[]).unwrap();
        for (dll, name) in IN_GUEST {
            assert!(image.exports.by_name(name).is_some(), "{name} を kernelbase.dll が export しない");
            assert!(find(dll, name).is_none(), "{name} が互換層の {dll:?} の表にもある");
        }
    }
}
