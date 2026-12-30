/*
 * x64 の sfc の SfcIsFileProtected。kernel32.dll は保護されたファイル、Windows の外の無いファイルは保護されていない。
 * 各行は答えと最後のエラー (前に 1234 にする)。
 */
#include "out.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef BOOL(WINAPI *PROTECTED)(HANDLE server, const unsigned short *name);

static unsigned short wide[260];

static void ask(PROTECTED protected_file, const char *path) {
    DWORD i = 0, error;
    BOOL result;
    do {
        wide[i] = (unsigned char)path[i];
    } while (path[i++] != 0);
    SetLastError(1234);
    result = protected_file(NULL, wide);
    error = GetLastError();
    put(path);
    put(" result=");
    put_hex((DWORD)result);
    put(" error=");
    put_hex(error);
    put("\r\n");
}

void entry(void) {
    PROTECTED protected_file;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("x64sfc: start\r\n");
    protected_file = (PROTECTED)GetProcAddress(LoadLibraryA("sfc.dll"), "SfcIsFileProtected");
    ask(protected_file, "C:\\Windows\\System32\\kernel32.dll");
    ask(protected_file, "C:\\sake-none\\missing.dll");
    put("x64sfc: exit\r\n");
    ExitProcess(42);
}
