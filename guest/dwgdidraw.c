/*
 * GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の描画が、描き手 (IDWriteTextRenderer) を呼ぶ順と引数。書体は MS ゴシックと MS P ゴシック。
 * MS P ゴシックの自然な測り方は、埋め込みビットマップのある 22 画素まで。
 *
 * - <書体> <大きさ> <画素の比> <自然な測り方>: 描き手の呼び出し。下線と取り消し線を一部に付ける。
 * - moved: 描き手の変換を変えた描画。loose: 画素に揃えない描き手の描画。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwrender.h"

typedef HRESULT(WINAPI *GDIFN)(void *self, const WCHAR *string, DWORD length, void *format, DWORD width, DWORD height, DWORD pixels_per_dip, const DWORD *transform, DWORD natural, void **layout);

static const WCHAR TEXT[] = {'W', 'i', 'i', ' ', 'a', 'b', 0xe9, ' ', '1', '.', '-', ' ', 0x3042, 0x6f22, 'M', 'l'};
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};

static void *gdi_laid(const WCHAR *family, DWORD size, DWORD pixels, const DWORD *matrix, DWORD natural, DWORD width) {
    void *format = NULL, *layout = NULL;
    SLOT(factory, 15, FORMATFN)(factory, family, NULL, 400, 0, 5, size, ENGLISH, &format);
    SLOT(factory, 19, GDIFN)(factory, TEXT, COUNT(TEXT), format, width, 0x43480000u, pixels, matrix, natural, &layout);
    release(format);
    return layout;
}

static void shown(const char *name, const WCHAR *family, DWORD size, DWORD pixels, DWORD natural) {
    void *layout = gdi_laid(family, size, pixels, NULL, natural, 0x43960000u);
    add(name);
    add_field(" ", size);
    add_field(" ", pixels);
    add_field(" natural=", natural);
    flush();
    if (layout != NULL) {
        SLOT(layout, 36, RANGEDFN)(layout, 1, 1, 3);
        SLOT(layout, 37, RANGEDFN)(layout, 1, 8, 5);
        draw(name, layout, 0x3e99999au, 0x3f333333u);
        release(layout);
    }
}

static void moved(void) {
    static const DWORD MATRICES[][6] = {
        {F_ONE, 0, 0, F_ONE, 0x3e800000u, 0x3e99999au},
        {0x40000000u, 0, 0, 0x40000000u, 0, 0},
        {F_ONE, 0x3f000000u, 0, F_ONE, 0, 0},
    };
    static const DWORD PLAIN[6] = {F_ONE, 0, 0, F_ONE, 0, 0};
    DWORD i, k;
    /* 幅の狭いレイアウトは行を折り返す。 */
    void *layout = gdi_laid(GOTHIC, 0x41500000u, F_ONE, NULL, 0, 0x42a00000u);
    SLOT(layout, 36, RANGEDFN)(layout, 1, 0, 16);
    draw("wrapped", layout, 0x3e99999au, 0x3f333333u);
    snapping_disabled = 1;
    draw("loose", layout, 0x3e99999au, 0x3f333333u);
    snapping_disabled = 0;
    pixels_per_dip = 0x3fa00000u;
    draw("scaled", layout, 0x3e99999au, 0x3f333333u);
    pixels_per_dip = F_ONE;
    for (i = 0; i < COUNT(MATRICES); i++) {
        for (k = 0; k < 6; k++) {
            transform[k] = MATRICES[i][k];
        }
        draw("moved", layout, 0x3e99999au, 0x3f333333u);
    }
    for (k = 0; k < 6; k++) {
        transform[k] = PLAIN[k];
    }
    release(layout);
}

void entry(void) {
    static const DWORD SIZES[] = {0x41300000u, 0x41400000u, 0x41500000u, 0x41840000u, 0x41c00000u};
    static const DWORD PIXELS[] = {0x3f800000u, 0x3fa00000u, 0x3fc00000u};
    DWORD f, i, k, natural;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwgdidraw");
    /* 描画の後の最後のエラーは、初めの描画だけ書体の読み込みで変わる。 */
    error_varies = 1;
    for (f = 0; f < 2; f++) {
        const WCHAR *family = f == 0 ? GOTHIC : PGOTHIC;
        const char *name = f == 0 ? "gothic" : "pgothic";
        for (i = 0; i < COUNT(SIZES); i++) {
            for (k = 0; k < COUNT(PIXELS); k++) {
                for (natural = 0; natural < 2; natural++) {
                    if (f == 1 && natural != 0 && *(const float *)&SIZES[i] * *(const float *)&PIXELS[k] > 22.0f) {
                        continue;
                    }
                    shown(name, family, SIZES[i], PIXELS[k], natural);
                }
            }
        }
    }
    moved();
    put("dwgdidraw: done\r\n");
    ExitProcess(42);
}
