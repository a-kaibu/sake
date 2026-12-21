/*
 * 実行中に読み込む DLL の一番上の DLL (plugwide.dll)。plugtop.dll、plugside.dll の順に import する (plugtop.dll は
 * plugbase.dll を import するので、放したときの終わりの知らせが初期化の逆か、import を辿る順かが出る)。guest/loadplug.c が資源から書き出して読み込む。
 */
#include "plug.h"

IMPORT DWORD plug_top(void);
IMPORT DWORD plug_side(void);

DWORD plug_wide(void) {
    return plug_top() + plug_side();
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    notice("plugwide", reason, reserved, 0x8484u);
    return TRUE;
}
