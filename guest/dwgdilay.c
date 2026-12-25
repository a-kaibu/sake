/*
 * GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の寸法。書体は MS ゴシックと MS P ゴシック。
 * MS P ゴシックの自然な測り方は、埋め込みビットマップのある 22 画素まで (それより大きいと字の命令を実行して決まる)。
 *
 * - <書体> <大きさ> <画素の比> <自然な測り方>: 全体の寸法の語と、行の寸法と、まとまりの幅と印の語。
 * - each <書体> <大きさ> <自然な測り方>: 画素の比 1 で大きさを 1 画素ずつ変えた、まとまりの幅の語。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *GDIFN)(void *self, const WCHAR *string, DWORD length, void *format, DWORD width, DWORD height, DWORD pixels_per_dip, const DWORD *transform, DWORD natural, void **layout);

static const WCHAR TEXT[] = {'W', 'i', 'i', ' ', 'a', 'b', 0xe9, ' ', '1', '.', '-', ' ', 0x3042, 0x6f22, 'M', 'l'};
static const WCHAR PGOTHIC[] = {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0};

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

/* ギリシャ文字、全角の空白、罫線、ひらがな、ラテン文字。 */
static const WCHAR KINDS[] = {0x3b1, 0x410, 0x3000, 0x2500, 0x2460, 0x3044, 'a'};

/* 画素の比 1 のまとまりの幅。 */
static void widths(const char *name, const WCHAR *family, const WCHAR *text, DWORD length, DWORD size, DWORD natural) {
    void *format = face_of(family, size), *layout = NULL;
    HRESULT hr = SLOT(factory, 19, GDIFN)(factory, text, length, format, 0x43960000u, 0x43480000u, 0x3f800000u, NULL, natural, &layout);
    release(format);
    add("each ");
    add(name);
    add_field(" ", size);
    add_field(" natural=", natural);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    flush();
    if (layout != NULL) {
        clusters(name, layout);
        release(layout);
    }
}

/* 8 から 40 画素の整数と、その間の端数の大きさ。 */
static void each(const char *name, const WCHAR *family, float limit) {
    static const DWORD ODD[] = {0x41080000u, 0x41280000u, 0x412c0000u, 0x41340000u, 0x414c0000u, 0x41540000u, 0x41580000u, 0x416c0000u,
                              0x41740000u, 0x41840000u, 0x41860000u, 0x41a20000u, 0x41b40000u, 0x41c60000u, 0x420b0000u};
    DWORD natural, i;
    for (natural = 0; natural < 2; natural++) {
        for (i = 8; i <= 40; i++) {
            float size = (float)i;
            if (natural != 0 && size > limit) {
                continue;
            }
            widths(name, family, TEXT, COUNT(TEXT), *(DWORD *)&size, natural);
        }
        for (i = 0; i < COUNT(ODD); i++) {
            if (natural != 0 && *(const float *)&ODD[i] > limit) {
                continue;
            }
            widths(name, family, TEXT, COUNT(TEXT), ODD[i], natural);
        }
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
        const WCHAR *family = f == 0 ? GOTHIC : PGOTHIC;
        const char *name = f == 0 ? "gothic" : "pgothic";
        for (i = 0; i < COUNT(SIZES); i++) {
            for (k = 0; k < COUNT(PIXELS); k++) {
                for (natural = 0; natural < 2; natural++) {
                    if (f == 1 && natural != 0 && *(const float *)&SIZES[i] * *(const float *)&PIXELS[k] > 22.0f) {
                        continue;
                    }
                    shown(name, family, SIZES[i], PIXELS[k], NULL, natural);
                }
            }
        }
        for (natural = 0; natural < 2; natural++) {
            if (f == 0 || natural == 0) {
                shown(name, family, SIZES[1], PIXELS[0], SCALED, natural);
            }
            if (f == 0) {
                shown(name, family, SIZES[1], PIXELS[0], SKEWED, natural);
            }
            for (k = 0; k < COUNT(BAD); k++) {
                shown(name, family, SIZES[1], BAD[k], NULL, natural);
            }
        }
    }
    each("gothic", GOTHIC, 40.0f);
    each("pgothic", PGOTHIC, 22.0f);
    for (natural = 0; natural < 2; natural++) {
        for (i = 9; i <= 25; i += 2) {
            float size = (float)i;
            widths("gothic", GOTHIC, KINDS, COUNT(KINDS), *(DWORD *)&size, natural);
        }
    }
    ExitProcess(42);
}
