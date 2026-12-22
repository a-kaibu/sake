#include "out.h"
#include "crt.h"
IMPORT int _XcptFilter(DWORD code, void *pointers);
IMPORT void WINAPI RaiseException(DWORD code, DWORD flags, DWORD count, const DWORD *arguments);
static void __cdecl on_signal(int number, int detail) { (void)detail; line("signal", (DWORD)number); }
static int seen(void *pointers) {
    const DWORD *record = *(const DWORD *const *)pointers;
    DWORD i;
    line("code", record[0]);
    line("address", record[3]);
    for (i = 0; i < record[4]; i++) line("param", record[5 + i]);
    return 1;
}
static void one(int number, DWORD code) {
    int k;
    for (k = 0; k < 2; k++) {
    signal(number, (void(__cdecl *)(int))(void *)on_signal);
    line("raise", (DWORD)raise(number));
    if (k == 1) line("signal.old", (DWORD)signal(number, (void(__cdecl *)(int))0));
    __try { line("filter", (DWORD)_XcptFilter(code, NULL)); } __except (seen(_exception_info())) { put("caught\r\n"); }
    line("signal.old", (DWORD)signal(number, (void(__cdecl *)(int))0));
    }
}
void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    one(4, 0xC000001Du); one(11, 0xC0000005u); one(8, 0xC000008Du); one(8, 0xC0000093u);
    ExitProcess(42);
}
