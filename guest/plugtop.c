/*
 * 実行中に読み込む DLL の上の DLL (plugtop.dll)。plugbase.dll を import する。guest/loadplug.c が資源から
 * 書き出して読み込む。
 */
#include "plug.h"

IMPORT DWORD plug_base(void);

DWORD plug_top(void) {
    return plug_base() + 0x100u;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    notice("plugtop", reason, reserved, 0x6262u);
    return TRUE;
}
