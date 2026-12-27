/*
 * GDI に合わせたレイアウト (CreateGdiCompatibleTextLayout) の行の高さと基線。VDMX の表を持つ書体を含め、大きさ・画素の比・
 * 行列の組を変えて測る。行列は無し・縦横 1.5 倍・縦横 2 倍・縦だけ 1.5 倍・横だけ 1.5 倍の 5 つで、t の後の数はその順。レイアウトは縦横が同じ倍率の行列だけ測る。
 *
 * - <書体> <大きさ> <画素の比> t<変換>: 行の寸法の hr と、行の数と、初めの行の高さと基線の語。
 * - <書体> face <大きさ> <画素の比> t<変換>: 書体の実体の GetGdiCompatibleMetrics の hr と 10 語。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwlayout.h"

typedef HRESULT(WINAPI *MATCHFN)(void *self, DWORD weight, DWORD stretch, DWORD style, void **font);
typedef HRESULT(WINAPI *METRICFN)(void *self, DWORD em, DWORD pixels_per_dip, const DWORD *transform, unsigned short *metrics);
typedef HRESULT(WINAPI *GDIFN)(void *self, const WCHAR *string, DWORD length, void *format, DWORD width, DWORD height, DWORD pixels_per_dip, const DWORD *transform, DWORD natural, void **layout);

static const WCHAR TEXT[] = {'A', 'g'};
static const WCHAR VERDANA[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
static const WCHAR SEGOE[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const WCHAR SANS[] = {'M', 'i', 'c', 'r', 'o', 's', 'o', 'f', 't', ' ', 'S', 'a', 'n', 's', ' ', 'S', 'e', 'r', 'i', 'f', 0};

static const WCHAR GOTHIC_NAME[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};

static void shown(const char *name, const WCHAR *family, DWORD size, DWORD pixels, const DWORD *transform, DWORD which) {
    void *format = NULL, *layout = NULL;
    DWORD count = MARK;
    HRESULT hr;
    SLOT(factory, 15, FORMATFN)(factory, family, NULL, 400, 0, 5, size, ENGLISH, &format);
    hr = SLOT(factory, 19, GDIFN)(factory, TEXT, COUNT(TEXT), format, 0x43960000u, 0x43480000u, pixels, transform, 0, &layout);
    release(format);
    add(name);
    add_field(" ", size);
    add_field(" ", pixels);
    add_field(" t=", which);
    if (layout != NULL) {
        hr = SLOT(layout, 59, ITEMSFN)(layout, items, COUNT(items), &count);
        release(layout);
    }
    add(" hr=");
    add_hex((DWORD)hr, 8);
    if (hr == 0 && count > 0) {
        add_field(" height=", items[0][3]);
        add_field(" baseline=", items[0][4]);
    }
    flush();
}

static void faced(const char *name, void *face, DWORD size, DWORD pixels, const DWORD *transform, DWORD which) {
    unsigned short words[10] = {0};
    DWORD j;
    HRESULT hr = SLOT(face, 16, METRICFN)(face, size, pixels, transform, words);
    add(name);
    add(" face");
    add_field(" ", size);
    add_field(" ", pixels);
    add_field(" t=", which);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    for (j = 0; j < 10; j++) {
        add_field(" ", words[j]);
    }
    flush();
}

void entry(void) {
    static const DWORD PIXELS[] = {0x3f800000u, 0x3fa00000u, 0x3fc00000u};
    static const DWORD SIZES[] = {0x41000000u, 0x41100000u, 0x41200000u, 0x41300000u, 0x41400000u, 0x41500000u, 0x41800000u, 0x41880000u, 0x41900000u, 0x41980000u, 0x41c00000u};
    static const DWORD MATRICES[4][6] = {
        {0x3fc00000u, 0, 0, 0x3fc00000u, 0, 0},
        {0x40000000u, 0, 0, 0x40000000u, 0, 0},
        {0x3f800000u, 0, 0, 0x3fc00000u, 0, 0},
        {0x3fc00000u, 0, 0, 0x3f800000u, 0, 0},
    };
    static const DWORD UNIFORM = 2;
    const WCHAR *families[4] = {VERDANA, SEGOE, SANS, GOTHIC_NAME};
    static const char *NAMES[4] = {"verdana", "segoe", "sans", "gothic"};
    DWORD f, i, k, t;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwgdiline");
    for (f = 0; f < 4; f++) {
        void *family = NULL, *font = NULL, *face = NULL;
        DWORD index = MARK;
        BOOL exists = FALSE;
        SLOT(collection, 5, FINDFN)(collection, families[f], &index, &exists);
        SLOT(collection, 4, ATFN)(collection, index, &family);
        SLOT(family, 7, MATCHFN)(family, 400, 5, 0, &font);
        SLOT(font, 13, OUTFN)(font, &face);
        for (i = 0; i < COUNT(SIZES); i++) {
            for (k = 0; k < COUNT(PIXELS); k++) {
                for (t = 0; t <= COUNT(MATRICES); t++) {
                    const DWORD *matrix = t == 0 ? NULL : MATRICES[t - 1];
                    if (t <= UNIFORM) {
                        shown(NAMES[f], families[f], SIZES[i], PIXELS[k], matrix, t);
                    }
                    faced(NAMES[f], face, SIZES[i], PIXELS[k], matrix, t);
                }
            }
        }
    }
    ExitProcess(42);
}
