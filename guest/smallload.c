/*
 * 小さい DLL (dnsapi・msdmo・imagehlp) を名前だけで読み込み、放したときの最後のエラー。
 *
 * - <DLL>.load・again: LoadLibraryA の答え (0 でなければ 1) と、変わった最後のエラー (`!<値>`)。again は二度目 (同じハンドルなら same)。
 * - <DLL>.free: 二度の FreeLibrary。最後の一度で DLL が終わる。
 */
#include "row.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT BOOL WINAPI FreeLibrary(HANDLE module);

static void answer(DWORD got) {
    DWORD error = GetLastError();
    add('=');
    add_number(got);
    add_error(error);
}

static void turn(const char *name) {
    HANDLE first, second;
    add_text(name);
    add_text(".load");
    SetLastError(MARK);
    first = LoadLibraryA(name);
    answer(first != NULL);
    add_text(" again");
    SetLastError(MARK);
    second = LoadLibraryA(name);
    answer(second != NULL);
    add_text(first == second ? " same" : " other");
    add_text(" free");
    SetLastError(MARK);
    answer((DWORD)FreeLibrary(first));
    add_text(" free");
    SetLastError(MARK);
    answer((DWORD)FreeLibrary(second));
    finish();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("smallload: start\r\n");
    turn("dnsapi.dll");
    turn("msdmo.dll");
    turn("imagehlp.dll");
    put("smallload: end\r\n");
    ExitProcess(42);
}
