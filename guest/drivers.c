/*
 * ドライバーの関数 (DefDriverProc・CloseDriver・GetDriverModuleHandle) の、開いたドライバーが無いときの答えを測るゲスト。
 */
#include "winmm.h"
#include "out.h"

typedef void *HDRV;
typedef long LONG_PTR;

IMPORT LONG_PTR WINAPI DefDriverProc(DWORD_PTR id, HDRV driver, UINT message, LONG_PTR first, LONG_PTR second);
IMPORT LONG_PTR WINAPI CloseDriver(HDRV driver, LONG_PTR first, LONG_PTR second);
IMPORT void *WINAPI GetDriverModuleHandle(HDRV driver);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

static void row(const char *label, DWORD value, DWORD result) {
    put(label);
    put(" value=");
    put_hex(value);
    put(" result=");
    put_hex(result);
    put(" error=");
    put_hex(GetLastError());
    put("\r\n");
}

void entry(void) {
    static const DWORD messages[] = {0,  1,  2,  3,  4,  5,  6,  7,  8,  9,  10, 11, 12, 13, 14, 15,
                                     16, 0x800, 0x801, 0x4000, 0x4001, 0x4002, 0x5000, 0x6000, 0xFFFFFFFF};
    static const DWORD handles[] = {0, 1, 0x1234, 0xFFFFFFFF};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);

    for (i = 0; i < sizeof messages / sizeof messages[0]; i++) {
        SetLastError(1234);
        row("def.zero", messages[i], (DWORD)DefDriverProc(0, 0, messages[i], 0, 0));
        SetLastError(1234);
        row("def.args", messages[i], (DWORD)DefDriverProc(0x11, (HDRV)(DWORD_PTR)0x22, messages[i], 0x33, 0x44));
    }
    for (i = 0; i < sizeof handles / sizeof handles[0]; i++) {
        SetLastError(1234);
        row("close", handles[i], (DWORD)CloseDriver((HDRV)(DWORD_PTR)handles[i], 0, 0));
    }
    for (i = 0; i < sizeof handles / sizeof handles[0]; i++) {
        SetLastError(1234);
        row("module", handles[i], (DWORD)(DWORD_PTR)GetDriverModuleHandle((HDRV)(DWORD_PTR)handles[i]));
    }
    ExitProcess(42);
}
