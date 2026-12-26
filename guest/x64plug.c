/*
 * x64 のプロセスが実行中に読み込む DLL (x64plug.dll)。guest/x64load.c が資源から書き出して読み込む。
 */
#include "plug.h"

static DWORD attached;

DWORD x64plug_value(DWORD add) {
    return 0x64000000u + attached + add;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    notice("x64plug", reason, reserved, 0x7373u);
    if (reason == 1) {
        attached++;
    }
    return TRUE;
}
