/*
 * DirectWrite の文字のレイアウトの、字と結合する記号のまとまりの幅。書体は MS ゴシック。
 *
 * - 行: 基の字の番号と、記号を一つずつ (three は二つずつ) 付けて並べた文字列の、まとまりの長さと幅 (1/2 画素の単位)。
 *   合成した一つの字で書くまとまりは字の幅のまま、別々に書くまとまりは記号の幅だけ広い。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

/* MS ゴシックが持つ、仮名に付ける濁点と半濁点の他の、結合する記号。 */
static const WCHAR MARKS[] = {0x0300, 0x0301, 0x0302, 0x0303, 0x0304, 0x0306, 0x0308, 0x030B, 0x030C, 0x030F, 0x0318, 0x0319, 0x031A, 0x031C, 0x031D, 0x031E, 0x031F, 0x0320, 0x0324,
                              0x0325, 0x0329, 0x032A, 0x032C, 0x032F, 0x0330, 0x0334, 0x0339, 0x033A, 0x033B, 0x033C, 0x033D, 0x0483, 0x0484, 0x0485, 0x0486, 0x20E3};
static const WCHAR VOICINGS[] = {0x3099, 0x309A};
static const WCHAR SECONDS[] = {0x0300, 0x0301, 0x0304, 0x0308, 0x030C, 0xFE00};
static const WCHAR BASES[] = {'A', 'E', 'I', 'O', 'U', 'Y', 'a', 'e', 'i', 'n', 'o', 'u', 'y', 'z', 0x00A8, 0x00DC, 0x00E9, 0x00FC, 0x0391, 0x03B1, 0x03B9, 0x03C5, 0x03C9, 0x0415, 0x0418, 0x0435, 0x0438, 0x3042, 0x4E00};

/* 基の字 `base` に、記号 `marks` の一つずつと、`second` (0 なら無い) を付けた並び。 */
static void put_base(void *format, WCHAR base, const WCHAR *marks, DWORD count, WCHAR second) {
    static WCHAR units[128];
    static DWORD found[128][2];
    void *layout = NULL;
    DWORD i, length = 0, got = 0;
    for (i = 0; i < count; i++) {
        units[length++] = base;
        units[length++] = marks[i];
        if (second != 0) units[length++] = second;
    }
    SLOT(factory, 18, LAYOUTFN)(factory, units, length, format, 0x461c4000u, 0x42c80000u, &layout);
    SLOT(layout, 62, ITEMSFN)(layout, found, COUNT(found), &got);
    add_hex(base, 4);
    if (second != 0) add_hex(second, 5);
    for (i = 0; i < got; i++) {
        add_field(i == 0 ? " " : ",", found[i][1] & 0xFFFF);
        add("/");
        add_field("", (DWORD)(int)(*(float *)&found[i][0] * 2.0f));
    }
    flush();
    release(layout);
}

void entry(void) {
    static const WCHAR RANGES[][2] = {{'A', 'Z'}, {'a', 'z'}, {0x00C0, 0x00FF}, {0x0391, 0x03A1}, {0x03A3, 0x03C9}, {0x0410, 0x044F}};
    static const WCHAR KANA[][2] = {{0x3041, 0x3094}, {0x30A1, 0x30F6}};
    void *format;
    DWORD i, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwcluster");
    format = gothic(0x41800000u);
    for (i = 0; i < COUNT(RANGES); i++) {
        for (k = RANGES[i][0]; k <= RANGES[i][1]; k++) put_base(format, (WCHAR)k, MARKS, COUNT(MARKS), 0);
    }
    for (i = 0; i < COUNT(KANA); i++) {
        for (k = KANA[i][0]; k <= KANA[i][1]; k++) put_base(format, (WCHAR)k, VOICINGS, COUNT(VOICINGS), 0);
    }
    put("three\r\n");
    for (i = 0; i < COUNT(BASES); i++) {
        for (k = 0; k < COUNT(SECONDS); k++) put_base(format, BASES[i], MARKS, COUNT(MARKS), SECONDS[k]);
    }
    release(format);
    put("dwcluster: done\r\n");
    ExitProcess(42);
}
