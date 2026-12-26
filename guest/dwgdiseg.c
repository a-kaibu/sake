/*
 * GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の、TrueType の命令を持つ書体 (Segoe UI) の送り幅。classic と自然な測り方 (useGdiNatural) の両方。
 * 後の行は、自然な測り方を測った他の書体と大きさ。
 *
 * - <大きさ> natural=<0 か 1>: 画素の比 1 の、印字できる ASCII の字の送り幅の画素の数 (16 進 2 桁)。整数でない幅は浮動小数点の語のまま。
 * - scaled <大きさ> <画素の比> natural=<0 か 1>: 画素の比を掛けたレイアウトのまとまりの幅の語。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *GDIFN)(void *self, const WCHAR *string, DWORD length, void *format, DWORD width, DWORD height, DWORD pixels_per_dip, const DWORD *transform, DWORD natural, void **layout);

static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const WCHAR SANS[] = {'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'a', 'n', 's', ' ', 'S', 'e', 'r', 'i', 'f', 0};
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};
static const WCHAR *family = SEGOE;
#define LETTERS 95

static void *layout_of(const WCHAR *string, DWORD length, DWORD size, DWORD pixels, DWORD natural) {
    void *format = NULL, *layout = NULL;
    HRESULT hr = SLOT(factory, 15, FORMATFN)(factory, family, NULL, 400, 0, 5, size, ENGLISH, &format);
    if (hr == 0) {
        hr = SLOT(factory, 19, GDIFN)(factory, string, length, format, 0x47000000u, 0x43480000u, pixels, NULL, natural, &layout);
        release(format);
    }
    add_field(" natural=", natural);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    return layout;
}

/* 送り幅の語 `bits` が 0 から 255 の整数ならその値、そうでなければ -1。 */
static int whole(DWORD bits) {
    float width = *(const float *)&bits;
    DWORD value;
    for (value = 0; value < 256; value++) {
        if (width == (float)value) {
            return (int)value;
        }
    }
    return -1;
}

static void widths(const WCHAR *string, DWORD size, DWORD natural) {
    static DWORD found[256][2];
    DWORD count = 0, i;
    void *layout;
    add_field("", size);
    layout = layout_of(string, LETTERS, size, 0x3f800000u, natural);
    if (layout != NULL) {
        HRESULT hr = SLOT(layout, 62, ITEMSFN)(layout, found, COUNT(found), &count);
        add_field(" count=", count);
        add(" ");
        for (i = 0; hr == 0 && i < count; i++) {
            int pixels = whole(found[i][0]);
            if (pixels < 0) {
                add("/");
                add_hex(found[i][0], 8);
                add("/");
            } else {
                add_hex((DWORD)pixels, 2);
            }
        }
        release(layout);
    }
    flush();
}

void entry(void) {
    static const DWORD ODD[] = {0x41080000u, 0x41280000u, 0x41340000u, 0x414c0000u, 0x41580000u, 0x41840000u, 0x41a20000u, 0x420b0000u};
    static const DWORD PIXELS[] = {0x3fa00000u, 0x3fc00000u, 0x40000000u};
    static const DWORD SIZES[] = {0x41400000u, 0x41700000u, 0x41c00000u};
    static WCHAR letters[LETTERS];
    DWORD i, k, natural;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwgdiseg");
    for (i = 0; i < LETTERS; i++) {
        letters[i] = (WCHAR)(' ' + i);
    }
    for (natural = 0; natural < 2; natural++) {
        for (i = 6; i <= 64; i++) {
            float size = (float)i;
            widths(letters, *(DWORD *)&size, natural);
        }
        for (i = 0; i < COUNT(ODD); i++) {
            widths(letters, ODD[i], natural);
        }
        for (i = 0; i < COUNT(SIZES); i++) {
            for (k = 0; k < COUNT(PIXELS); k++) {
                void *layout;
                add("scaled");
                add_field(" ", SIZES[i]);
                add_field(" ", PIXELS[k]);
                layout = layout_of(letters, 16, SIZES[i], PIXELS[k], natural);
                flush();
                if (layout != NULL) {
                    metrics_and_lines("scaled", layout);
                    clusters("scaled", layout);
                    release(layout);
                }
            }
        }
    }
    {
        /* 6, 9, 17, 28, 46, 72, 90, 128 と 1 (Microsoft Sans Serif)、1 から 5 と 65, 72, 128 (Segoe UI)、ビットマップの無い 6, 23, 30, 64 (MS PGothic)。 */
        static const DWORD SANS_AT[] = {0x3f800000u, 0x40c00000u, 0x41100000u, 0x41880000u, 0x41e00000u, 0x42380000u, 0x42900000u, 0x42b40000u, 0x43000000u};
        static const DWORD SEGOE_AT[] = {0x3f800000u, 0x40000000u, 0x40400000u, 0x40800000u, 0x40a00000u, 0x42820000u, 0x42900000u, 0x43000000u};
        static const DWORD PGOTHIC_AT[] = {0x40c00000u, 0x41b80000u, 0x41f00000u, 0x42800000u};
        static const DWORD KANA_AT[] = {0x40e00000u, 0x41100000u, 0x41500000u, 0x41b00000u, 0x41d00000u, 0x42140000u};
        static WCHAR kana[LETTERS];
        add("font Segoe UI");
        flush();
        for (i = 0; i < COUNT(SEGOE_AT); i++) {
            widths(letters, SEGOE_AT[i], 1);
        }
        family = SANS;
        add("font Microsoft Sans Serif");
        flush();
        for (i = 0; i < COUNT(SANS_AT); i++) {
            widths(letters, SANS_AT[i], 1);
        }
        family = PGOTHIC;
        add("font MS PGothic");
        flush();
        for (i = 0; i < COUNT(PGOTHIC_AT); i++) {
            widths(letters, PGOTHIC_AT[i], 1);
        }
        /* かなは、ビットマップのある 7, 9, 13, 22 と無い 26, 37 の大きさで、命令や像の幅が比例と違う字がある。 */
        for (i = 0; i < LETTERS; i++) {
            /* ひらがな 86 字と片仮名の初めの 9 字。 */
            kana[i] = (WCHAR)(i < 86 ? 0x3041 + i : 0x30A1 + i - 86);
        }
        for (natural = 0; natural < 2; natural++) {
            for (i = 0; i < COUNT(KANA_AT); i++) {
                widths(kana, KANA_AT[i], natural);
            }
        }
    }
    ExitProcess(42);
}
