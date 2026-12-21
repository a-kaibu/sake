/*
 * 実行中に読み込む DLL の上の DLL (plugfail.dll)。plugbase.dll を import する。guest/loadplug.c が資源から
 * 書き出して読み込む。初期化の関数 (DllMain) が受けた知らせと、三つ目の引数が NULL でないか、その時点の最後のエラーを
 * 書き、初めの知らせには FALSE を返す。
 */
#include "out.h"

IMPORT DWORD plug_base(void);

DWORD plug_fail(void) {
    return plug_base() + 0x100u;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    DWORD error = GetLastError();
    (void)base;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("  plugfail reason=");
    put_hex(reason);
    put(" reserved=");
    put_hex(reserved != NULL);
    put(" error=");
    put_hex(error);
    put("\r\n");
    SetLastError(0x6262);
    return reason != 1;
}
