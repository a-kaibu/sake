/*
 * sfc.dll を完全な名前で読み込む縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary)。体験版 c02c の Inno Setup は、写すファイルが
 * 守られているかを調べるために C:\Windows\system32\sfc.dll を完全な名前で読み込む。
 *
 * 完全な名前で初めて読み込み、読み込んだまま完全な名前と名前だけで読み込む。各呼び出しの前に最後のエラーを 1234 にし、答え・最後のエラー・
 * GetModuleFileNameA の書くパス・読み込む前に sfc.dll がハンドルを持つか・SfcIsFileProtected を引けるかを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static void present(const char *name) {
    HANDLE got;
    SetLastError(MARK);
    got = GetModuleHandleA(name);
    put(name);
    put("=");
    put_hex((DWORD)(got != NULL));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static HANDLE load(const char *label, const char *name) {
    char path[300];
    HANDLE got;
    DWORD error, len;
    SetLastError(MARK);
    got = LoadLibraryA(name);
    error = GetLastError();
    put(label);
    put(" null=");
    put_hex((DWORD)(got == NULL));
    put(" error=");
    put_hex(error);
    len = got == NULL ? 0 : GetModuleFileNameA(got, path, sizeof path);
    if (len != 0 && len < sizeof path) {
        path[len] = 0;
        put(" path=");
        put(path);
    }
    put("\r\n");
    return got;
}

void entry(void) {
    HANDLE module;
    void *entry;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadsfc: start\r\n");
    present("sfc.dll");
    module = load("full", "C:\\Windows\\system32\\sfc.dll");
    present("sfc.dll");
    SetLastError(MARK);
    entry = GetProcAddress(module, "SfcIsFileProtected");
    put("SfcIsFileProtected=");
    put_hex((DWORD)(entry != NULL));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
    load("again", "C:\\Windows\\system32\\sfc.dll");
    load("bare", "sfc.dll");
    put("loadsfc: end\r\n");
    ExitProcess(42);
}
