/*
 * 製品の種類 (kernel32 の GetProductInfo)。版の組ごとに、答え、書かれた種類が 0 か、元の値のままか、最後のエラーを書く。
 * 種類そのものは機械で違うので書かない。
 */
#include "answer.h"

IMPORT BOOL WINAPI GetProductInfo(DWORD major, DWORD minor, DWORD sp_major, DWORD sp_minor, DWORD *type);

static void asked(const char *name, DWORD major, DWORD minor, DWORD sp_major, DWORD sp_minor) {
    DWORD type = 0xABABABABu;
    BOOL ok;
    SetLastError(1234);
    ok = GetProductInfo(major, minor, sp_major, sp_minor, &type);
    put(name);
    put("\r\n");
    line("  ok", (DWORD)ok);
    line("  zero", type == 0);
    line("  kept", type == 0xABABABABu);
    line("  error", GetLastError());
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    asked("6.2", 6, 2, 0, 0);
    asked("6.0", 6, 0, 0, 0);
    asked("10.0", 10, 0, 0, 0);
    asked("99.99", 99, 99, 99, 99);
    asked("5.1", 5, 1, 0, 0);
    asked("0.0", 0, 0, 0, 0);
    ExitProcess(42);
}
