/*
 * DirectWrite の文字のレイアウトの、行の間隔 (DWRITE_LINE_SPACING) と行の寸法 (GetLineMetrics の新しい版と GetMetrics の新しい版)。
 *
 * - <家族> <方法> <高さ> <基線> <前に置く割合> <書体の間隔の使い方>: 設定の答え、行ごとの 8 語、全体の 10 語。
 * - low <高さ> <切り詰め>: 行の入りきらない高さのレイアウト。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *NAMEDFN)(void *self, const WCHAR *name, DWORD start, DWORD length);
typedef HRESULT(WINAPI *RANGEDFN)(void *self, DWORD value, DWORD start, DWORD length);
typedef HRESULT(WINAPI *TRIMFN)(void *self, const DWORD *trimming, void *sign);

static const WCHAR ARIAL[] = {'A', 'r', 'i', 'a', 'l', 0};
static const WCHAR CALIBRI[] = {'C', 'a', 'l', 'i', 'b', 'r', 'i', 0};
static const WCHAR *const FAMILIES[] = {GOTHIC, ARIAL, CALIBRI};
static const char *const NAMES[] = {"gothic", "arial", "calibri"};

static void rows(void *layout) {
    static DWORD found[16][8];
    DWORD count = MARK, i, whole[10];
    HRESULT hr;
    for (i = 0; i < COUNT(whole); i++) {
        whole[i] = MARK;
    }
    hr = SLOT(layout, 71, OUTFN)(layout, whole);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add(" ");
    add_words(whole, COUNT(whole));
    hr = SLOT(layout, 83, ITEMSFN)(layout, found, COUNT(found), &count);
    add(" lines hr=");
    add_hex((DWORD)hr, 8);
    add_field(" count=", count);
    for (i = 0; hr == 0 && i < count; i++) {
        add(" ");
        add_words(found[i], 8);
    }
    flush();
}
/* MS ゴシックは単語の並び、他の書体は改行だけの並び。 */
static void *mixed(const WCHAR *family, DWORD height) {
    static const WCHAR BREAKS[COUNT(S_WORDS)] = {'\n', '\r', '\n', '\r', '\n', '\n', '\r', '\r', '\r', '\n', '\n', '\r', '\n', '\r', '\n'};
    void *format = gothic(0x41800000u), *layout = NULL;
    SLOT(factory, 18, LAYOUTFN)(factory, family == GOTHIC ? S_WORDS : BREAKS, COUNT(S_WORDS), format, 0x42480000u, height, &layout);
    release(format);
    SLOT(layout, 31, NAMEDFN)(layout, family, 0, 100);
    SLOT(layout, 35, RANGEDFN)(layout, 0x41c00000u, 7, 2);
    return layout;
}

void entry(void) {
    static const DWORD SPACINGS[][5] = {
        {0, 0, 0, 0, 0}, {0, 0x41f00000u, 0x41a00000u, 0x3f000000u, 1}, {0, 0, 0, 0, 1}, {0, 0, 0, 0x3f000000u, 2}, {0, 0, 0, 0x3f000000u, 0},
        {1, 0x41f00000u, 0x41a00000u, 0, 0}, {1, 0x41f00000u, 0x41a00000u, 0x3f000000u, 1}, {1, 0x41f00000u, 0x41a00000u, F_ONE, 2}, {1, 0x40a00000u, 0x40800000u, 0, 0},
        {2, 0x40000000u, F_ONE, 0, 0}, {2, 0x40000000u, F_ONE, 0x3f000000u, 0}, {2, 0x40000000u, F_ONE, F_ONE, 1}, {2, F_ONE, F_ONE, 0, 2}, {2, F_ONE, F_ONE, 0x3e800000u, 1}, {2, 0x3f000000u, 0x3f400000u, 0x3f000000u, 2}, {2, 0, 0, 0, 0},
        {3, 0, 0, 0, 0}, {2, F_ONE, F_ONE, 0x40000000u, 0}, {2, F_ONE, F_ONE, 0, 3}, {1, F_NEG_ONE, F_ONE, 0, 0}, {1, F_ONE, F_NEG_ONE, 0, 0}, {2, F_NAN, F_ONE, 0, 0},
    };
    static const DWORD HEIGHTS[] = {0, F_ONE, 0x41700000u, 0x41800000u, 0x41c00000u, 0x42000000u, 0x42480000u, 0x42800000u};
    static const DWORD TRIM[] = {1, 0, 0};
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwspacing");
    for (i = 0; i < COUNT(FAMILIES); i++) {
        for (k = 0; k < COUNT(SPACINGS); k++) {
            void *layout = mixed(FAMILIES[i], 0x42c80000u);
            add(NAMES[i]);
            add(" ");
            add_words(SPACINGS[k], 5);
            add(" set=");
            add_hex((DWORD)SLOT(layout, 81, OUTFN)(layout, (void *)SPACINGS[k]), 8);
            rows(layout);
            release(layout);
        }
    }
    for (i = 0; i < COUNT(HEIGHTS) * 6; i++) {
        void *layout = mixed(GOTHIC, HEIGHTS[i / 6]);
        add("low ");
        add_hex(HEIGHTS[i / 6], 8);
        add_field(" ", i % 6);
        if (i % 2 == 1) {
            SLOT(layout, 9, TRIMFN)(layout, TRIM, NULL);
        }
        SLOT(layout, 4, SETFN)(layout, i % 6 / 2);
        rows(layout);
        release(layout);
    }
    put("dwspacing: done\r\n");
    ExitProcess(42);
}
