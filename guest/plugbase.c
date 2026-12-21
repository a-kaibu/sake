/*
 * 実行中に読み込む DLL の下の DLL (plugbase.dll)。guest/loadplug.c が資源から書き出して読み込む。
 * 初期化の関数 (DllMain) が受けた知らせと、三つ目の引数が NULL でないか、その時点の最後のエラーを書く。
 */
#include "out.h"

static DWORD attached;

DWORD plug_base(void) {
    return 0xBA5E0000u + attached;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    DWORD error = GetLastError();
    (void)base;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("  plugbase reason=");
    put_hex(reason);
    put(" reserved=");
    put_hex(reserved != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    if (reason == 1) {
        attached++;
    }
    SetLastError(0x5151);
    return TRUE;
}
