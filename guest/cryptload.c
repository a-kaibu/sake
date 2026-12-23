/*
 * crypt32.dll の読み込みの縦断シナリオ (kernel32 の LoadLibraryA・FreeLibrary)。名前だけで初めて読み込み、もう一度読み込み、二度放す。
 *
 * 各呼び出しの前に最後のエラーを 1234 にし、答えが NULL でないことと最後のエラーを書く。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);
IMPORT HANDLE WINAPI GetModuleHandleA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

#define MARK 1234u

static void result(const char *label, DWORD answer) {
    DWORD error = GetLastError();
    put(label);
    put("=");
    put_hex(answer);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(MARK);
}

void entry(void) {
    static const char *const names[] = {"CryptBinaryToStringA", "CryptBinaryToStringW", "CryptStringToBinaryA", "CryptStringToBinaryW", "CryptNoSuchName"};
    HANDLE module, again;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("cryptload: start\r\n");
    SetLastError(MARK);
    module = GetModuleHandleA("crypt32.dll");
    result("before", module != NULL);
    module = LoadLibraryA("crypt32.dll");
    result("load", module != NULL);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        void *got = GetProcAddress(module, names[i]);
        result(names[i], got != NULL);
    }
    again = LoadLibraryA("crypt32");
    result("again", again == module);
    result("free", (DWORD)FreeLibrary(again));
    result("free.last", (DWORD)FreeLibrary(module));
    put("cryptload: end\r\n");
    ExitProcess(42);
}
