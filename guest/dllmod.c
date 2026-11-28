/*
 * DLL の縦断シナリオの上の DLL (dllmod.dll)。dllbase.dll を import し、関数・データ・序数だけの
 * export・別の DLL への転送を見せる。dllbase.dll と同じ基底を望むので、どちらかは再配置される。
 */
#include "out.h"

void note(DWORD who, DWORD reason);
IMPORT DWORD log_count(void);

/* データの export。 */
DWORD dll_value = 0x5A5A0001u;

static DWORD triple(DWORD x) {
    return x * 3u;
}

/* 絶対アドレスで関数を指す表 (再配置で直る)。 */
static DWORD (*const table[1])(DWORD) = {triple};

DWORD call_table(DWORD x) {
    return table[0](x);
}

/* 序数だけで export する関数。 */
DWORD by_ordinal(void) {
    return 0x0D0Du;
}

/* 初期化の関数の時点で dllbase.dll の記録が幾つあったか (dllbase.dll が先に初期化されていれば 1 以上)。 */
static DWORD seen_at_attach;

DWORD mod_seen(void) {
    return seen_at_attach;
}

BOOL WINAPI DllMain(LPVOID base, DWORD reason, LPVOID reserved) {
    (void)base;
    if (reason == 1) {
        seen_at_attach = log_count();
    }
    if (reason == 0) {
        out = GetStdHandle(STD_OUTPUT_HANDLE);
        line("detach.dllmod", reason);
        line("detach.dllmod.reserved", reserved != NULL);
    } else {
        note('M', reason);
    }
    return TRUE;
}
