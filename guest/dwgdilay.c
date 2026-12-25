/*
 * GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の寸法。書体は MS ゴシックとメイリオ。
 *
 * - <書体> <大きさ> <画素の比> <自然な測り方>: 全体の寸法の語と、行の寸法と、まとまりの幅と印の語。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *GDIFN)(void *self, const WCHAR *string, DWORD length, void *format, DWORD width, DWORD height, DWORD pixels_per_dip, const DWORD *transform, DWORD natural, void **layout);

static const WCHAR TEXT[] = {'W', 'i', 'i', ' ', 'a', 'b', 0xe9, ' ', '1', '.', '-', ' ', 0x3042, 0x6f22, 'M', 'l'};
static const WCHAR MEIRYO[] = {'M', 'e', 'i', 'r', 'y', 'o', 0};

static void *face_of(const WCHAR *family, DWORD size) {
    void *got = NULL;
    SLOT(factory, 15, FORMATFN)(factory, family, NULL, 400, 0, 5, size, ENGLISH, &got);
    return got;
}

static void shown(const char *name, const WCHAR *family, DWORD size, DWORD pixels, const DWORD *transform, DWORD natural) {
    void *format = face_of(family, size), *layout = NULL;
    HRESULT hr = SLOT(factory, 19, GDIFN)(factory, TEXT, COUNT(TEXT), format, 0x43960000u, 0x43480000u, pixels, transform, natural, &layout);
    release(format);
    add(name);
    add_field(" ", size);
    add_field(" ", pixels);
    add_field(" natural=", natural);
    add_field(" transform=", transform != NULL);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    flush();
    if (layout != NULL) {
        metrics_and_lines(name, layout);
        clusters(name, layout);
        release(layout);
    }
}

void entry(void) {
    static const DWORD SIZES[] = {0x41300000u, 0x41400000u, 0x41500000u, 0x41800000u, 0x418c0000u, 0x41c00000u};
    static const DWORD PIXELS[] = {0x3f800000u, 0x3fa00000u, 0x3fc00000u, 0x40000000u};
    static const DWORD SCALED[6] = {0x40000000u, 0, 0, 0x40000000u, 0, 0};
    static const DWORD SKEWED[6] = {0x3f800000u, 0x3f000000u, 0, 0x3f800000u, 0, 0};
    static const DWORD BAD[] = {0, 0xbf800000u};
    DWORD f, i, k, natural;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwgdilay");
    for (f = 0; f < 2; f++) {
        const WCHAR *family = f == 0 ? GOTHIC : MEIRYO;
        const char *name = f == 0 ? "gothic" : "meiryo";
        for (i = 0; i < COUNT(SIZES); i++) {
            for (k = 0; k < COUNT(PIXELS); k++) {
                for (natural = 0; natural < 2; natural++) {
                    shown(name, family, SIZES[i], PIXELS[k], NULL, natural);
                }
            }
        }
        for (natural = 0; natural < 2; natural++) {
            shown(name, family, SIZES[1], PIXELS[0], SCALED, natural);
            shown(name, family, SIZES[1], PIXELS[0], SKEWED, natural);
            for (k = 0; k < COUNT(BAD); k++) {
                shown(name, family, SIZES[1], BAD[k], NULL, natural);
            }
        }
    }
    ExitProcess(42);
}
