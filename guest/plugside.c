/*
 * 実行中に読み込む DLL (plugside.dll)。plugwide.dll が plugtop.dll の次に import する。guest/loadplug.c が資源から
 * 書き出して読み込む。
 */
#include "plug.h"

DWORD plug_side(void) {
    return 0x51DEu;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    notice("plugside", reason, reserved, 0x7373u);
    return TRUE;
}
