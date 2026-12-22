/*
 * 実行中に読み込む DLL の下の DLL (plugbase.dll)。guest/loadplug.c が資源から書き出して読み込む。
 */
#include "plug.h"

static DWORD attached;

DWORD plug_base(void) {
    return 0xBA5E0000u + attached;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    notice("plugbase", reason, reserved, 0x5151u);
    if (reason == 1) {
        attached++;
    }
    return TRUE;
}
