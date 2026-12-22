/*
 * 実行中に読み込む DLL の上の DLL (plugfail.dll)。plugbase.dll と plugside.dll をこの順に import し、初めの知らせには FALSE を
 * 返す (終わりの知らせが、放したときと同じ深さ優先の順かが出る)。
 * guest/loadplug.c が資源から書き出して読み込む。
 */
#include "plug.h"

IMPORT DWORD plug_base(void);
IMPORT DWORD plug_side(void);

DWORD plug_fail(void) {
    return plug_base() + plug_side();
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    notice("plugfail", reason, reserved, 0x6262u);
    return reason != 1;
}
