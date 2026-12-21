/*
 * 実行中に読み込む DLL の上の DLL (plugfail.dll)。plugbase.dll を import し、初めの知らせには FALSE を返す。
 * guest/loadplug.c が資源から書き出して読み込む。
 */
#include "plug.h"

IMPORT DWORD plug_base(void);

DWORD plug_fail(void) {
    return plug_base() + 0x100u;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    notice("plugfail", reason, reserved, 0x6262u);
    return reason != 1;
}
