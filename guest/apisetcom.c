/*
 * API の集まりの名前で COM の DLL を読む縦断シナリオ (kernel32 の LoadLibraryExW・GetProcAddress)。新しい実行時の
 * ライブラリを使う体験版は、起動で LoadLibraryExW(L"api-ms-win-core-com-l1-1-1.dll", NULL, 0) を呼び、
 * RoActivateInstance などを探す。
 *
 * - load: 読んだ答えが NULL か、最後のエラー (前に 1234 にする)。
 * - same_combase・same_ole32: LoadLibraryA("combase.dll")・("ole32.dll") と同じハンドルか。
 * - proc.<名前>: GetProcAddress の答えが NULL か、最後のエラー。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryExW(const unsigned short *name, HANDLE file, DWORD flags);
IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static const unsigned short NAME[] = {'a','p','i','-','m','s','-','w','i','n','-','c','o','r','e','-','c','o','m','-','l','1','-','1','-','1','.','d','l','l',0};
static const char *const PROCS[] = {"RoActivateInstance", "RoGetActivationFactory", "RoInitialize", "CoInitializeEx", "CoCreateInstance", "CoTaskMemAlloc"};

static void row(const char *name, DWORD value, DWORD error) {
    put(name);
    put("=");
    put_hex(value);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    HANDLE module;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("apisetcom: start\r\n");
    SetLastError(MARK);
    module = LoadLibraryExW(NAME, NULL, 0);
    row("load", module == NULL, GetLastError());
    put("same_combase=");
    put_hex(module == LoadLibraryA("combase.dll"));
    put("\r\n");
    put("same_ole32=");
    put_hex(module == LoadLibraryA("ole32.dll"));
    put("\r\n");
    for (i = 0; i < sizeof PROCS / sizeof PROCS[0]; i++) {
        put("proc.");
        put(PROCS[i]);
        SetLastError(MARK);
        row("", GetProcAddress(module, PROCS[i]) == NULL, GetLastError());
    }
    put("apisetcom: exit\r\n");
    ExitProcess(42);
}
