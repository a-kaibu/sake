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

/* 保つ約束の汎用レジスタを全て使う: 始めに 8 つを積む。 */
DWORD parts_crowded(DWORD seed) {
    register DWORD a = seed, b = parts_add(seed, 1), c = parts_add(b, 2), d = parts_add(c, 3);
    DWORD e = parts_add(d, 4), f = parts_add(e, 5), g = parts_add(f, 6), h = parts_add(g, 7);
    if (seed & 1u) {
        return parts_add(a ^ b, c ^ d) + parts_add(e ^ f, g ^ h);
    }
    return parts_split(a, b, c, d, e, f) * g + h;
}

/* 保つ約束の XMM レジスタを使う: スタックに書いて退避する。 */
DWORD parts_waves(DWORD count) {
    double a = 1, b = 2, c = 3, d = 4, e = 5, f = 6, g = 7, h = 8, i = 9;
    DWORD at;
    for (at = 0; at < count; at++) {
        double by = (double)parts_add(at, 0);
        a += by * b; b -= by * c; c += by * d; d -= by * e;
        e += by * f; f -= by * g; g += by * h; h -= by * i; i += by * a;
    }
    return (DWORD)(int)(a + b + c + d + e + f + g + h + i);
}

/* 一ページに収まる大きなスタック (操作の欄が 2 つ要る)。 */
DWORD parts_deep(DWORD index) {
    volatile DWORD kept[600];
    kept[index % 600u] = parts_add(index, 0);
    return kept[(index + 1) % 600u] + kept[index % 600u];
}

/* 大きさを走らせてから決めるスタック: 枠のレジスタを使う。 */
DWORD parts_open(DWORD count) {
    volatile DWORD *kept = __builtin_alloca((count % 64u + 1) * 4);
    kept[count % 64u] = parts_add(count, 0);
    if (count & 2u) {
        kept = __builtin_alloca(64);
        kept[3] = parts_crowded(count);
        return kept[3];
    }
    return parts_split(kept[0], 1, 2, 3, 4, 5);
}

/* 別の関数へ移って終わる。 */
__attribute__((disable_tail_calls)) static DWORD parts_kept(DWORD a) { return parts_add(a, 1) + 1; }
DWORD parts_tail(DWORD a) {
    DWORD b = parts_kept(a);
    __attribute__((musttail)) return parts_deep(a ^ b);
}

/* 浮動小数点を使う印。リンカが探す名前。 */
int _fltused = 1;

BOOL WINAPI DllMain(HANDLE module, DWORD reason, LPVOID reserved) {
    (void)module;
    (void)reason;
    (void)reserved;
    return 1;
}
