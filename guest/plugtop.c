/*
 * 実行中に読み込む DLL の上の DLL (plugtop.dll)。plugbase.dll を import する。guest/loadplug.c が資源から
 * 書き出して読み込む。初期化の関数 (DllMain) が受けた知らせと、三つ目の引数が NULL でないか、その時点の最後のエラーを
 * 書き、TRUE を返す。
 */
#include "out.h"

IMPORT DWORD plug_base(void);

DWORD plug_top(void) {
    return plug_base() + 0x100u;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    DWORD error = GetLastError();
    (void)base;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("  plugtop reason=");
    put_hex(reason);
    put(" reserved=");
    put_hex(reserved != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(0x6262);
    return TRUE;
}
