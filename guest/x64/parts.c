/*
 * x64 (PE32+) の DLL: 名前と序数の export、転送の export、再配置の要る番地の表、スタックを使って巻き戻しの情報を持つ関数。
 */
#include "../win.h"

/* 再配置 (DIR64) の要る番地。 */
static DWORD numbers[4] = {3, 5, 7, 11};
DWORD *const table[4] = {&numbers[0], &numbers[1], &numbers[2], &numbers[3]};

DWORD parts_value = 0x64u;

DWORD parts_add(DWORD index, DWORD by) {
    return *table[index & 3u] + by;
}

/* 5 つ目からの引数はスタックで渡る。 */
DWORD parts_split(DWORD a, DWORD b, DWORD c, DWORD d, DWORD e, DWORD f) {
    volatile DWORD kept[6] = {a, b, c, d, e, f};
    DWORD sum = 0;
    int i;
    for (i = 0; i < 6; i++) {
        sum = sum * 10u + parts_add(kept[i], 0);
    }
    return sum;
}

DWORD parts_by_ordinal(void) {
    return parts_split(0, 1, 2, 3, 0, 1);
}

BOOL WINAPI DllMain(HANDLE module, DWORD reason, LPVOID reserved) {
    (void)module;
    (void)reason;
    (void)reserved;
    return 1;
}
