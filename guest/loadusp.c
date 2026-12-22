/*
 * usp10.dll の読み込みの縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary)。体験版 4907 は usp10.dll を
 * C:\Windows\system32\usp10.dll の完全な名前と名前だけの両方で読み込み、ScriptStringAnalyse などを GetProcAddress で引く。
 *
 * 名前だけで初めて読み込み、放し、完全な名前で読み込み直す。各呼び出しの前に最後のエラーを 1234 にし、答え・最後のエラー・
 * GetModuleFileNameA の書くパス・読み込んだ前と後と放した後に usp10.dll がハンドルを持つかを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static void present(const char *label) {
    HANDLE got;
    SetLastError(MARK);
    got = GetModuleHandleA("usp10.dll");
    put(label);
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

static void drop(HANDLE module) {
    BOOL done;
    SetLastError(MARK);
    done = FreeLibrary(module);
    put("free=");
    put_hex((DWORD)done);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

static void entry_of(HANDLE module, const char *name) {
    void *got;
    SetLastError(MARK);
    got = GetProcAddress(module, name);
    put(name);
    put("=");
    put_hex((DWORD)(got != NULL));
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    static const char *const names[] = {
        "ScriptItemize", "ScriptShape", "ScriptPlace", "ScriptBreak", "ScriptJustify", "ScriptTextOut", "ScriptGetProperties",
        "ScriptFreeCache", "ScriptRecordDigitSubstitution", "ScriptApplyDigitSubstitution", "ScriptGetFontProperties",
        "ScriptStringAnalyse", "ScriptStringOut", "ScriptStringFree", "ScriptStringCPtoX", "ScriptStringXtoCP",
        "ScriptString_pSize", "ScriptString_pLogAttr", "ScriptString_pcOutChars", "ScriptNoSuchName",
    };
    HANDLE got;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("loadusp: start\r\n");
    present("before");
    got = load("bare", "usp10.dll");
    present("after");
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        entry_of(got, names[i]);
    }
    drop(got);
    present("freed");
    got = load("full", "C:\\Windows\\system32\\usp10.dll");
    load("again", "C:\\Windows\\system32\\usp10.dll");
    load("bare_again", "usp10.dll");
    entry_of(got, "ScriptItemize");
    entry_of(got, "ScriptShape");
    drop(got);
    drop(got);
    present("one_left");
    drop(got);
    present("freed");
    put("loadusp: end\r\n");
    ExitProcess(42);
}
