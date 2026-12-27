/*
 * 模した太字と斜体の書体 (GetFirstMatchingFont が返すもの) の輪郭と字の寸法。MS Gothic で、模さない書体と比べる。
 *
 * 座標は float のビットの並びで書く。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsink.h"

typedef HRESULT(WINAPI *OUTLINEFN)(void *self, DWORD em, const unsigned short *glyphs, const DWORD *advances, const void *offsets, DWORD count, BOOL sideways, BOOL right_to_left, void *sink);
typedef HRESULT(WINAPI *INDICESFN)(void *self, const DWORD *points, DWORD count, unsigned short *glyphs);
typedef HRESULT(WINAPI *DESIGNFN)(void *self, const unsigned short *glyphs, DWORD count, DWORD *metrics, BOOL sideways);
typedef HRESULT(WINAPI *MATCHFN)(void *self, DWORD weight, DWORD stretch, DWORD style, void **font);
typedef DWORD(WINAPI *NUMBERFN)(void *self);

static const WCHAR NAMES[2][16] = {
    {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0},
    {'L', 'u', 'c', 'i', 'd', 'a', ' ', 'C', 'o', 'n', 's', 'o', 'l', 'e', 0},
};

static void measured(void *made, DWORD outlines) {
    static const DWORD POINTS[] = {0x41, 0x3042, 0x4E00};
    static const DWORD SIZES[] = {0x41800000u, 0x43800000u};
    DWORD i, k;
    add_field("simulations=", SLOT(made, 6, NUMBERFN)(made));
    flush();
    for (i = 0; i < COUNT(POINTS); i++) {
        unsigned short glyph = 0;
        DWORD metrics[7];
        SLOT(made, 11, INDICESFN)(made, &POINTS[i], 1, &glyph);
        add_field("glyph ", glyph);
        SLOT(made, 10, DESIGNFN)(made, &glyph, 1, metrics, 0);
        for (k = 0; k < 7; k++) {
            add(" ");
            add_hex(metrics[k], 8);
        }
        flush();
        for (k = 0; outlines && k < COUNT(SIZES); k++) {
            add_field("size ", k);
            flush();
            SLOT(made, 14, OUTLINEFN)(made, SIZES[k], &glyph, NULL, NULL, 1, 0, 0, (void *)&sink);
        }
    }
}

void entry(void) {
    DWORD which, simulations;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwsimoutline");
    for (which = 0; which < 2; which++) {
        void *family = NULL;
        DWORD index = 0;
        BOOL exists = 0;
        SLOT(collection, 5, FINDFN)(collection, NAMES[which], &index, &exists);
        add_field("family ", which);
        add_field(" exists=", exists);
        flush();
        SLOT(collection, 4, ATFN)(collection, index, &family);
        for (simulations = 0; simulations < 4; simulations++) {
            void *font = NULL, *made = NULL;
            /* 太さ 700 で太字、斜体 (2) で斜めに模した書体が返る。 */
            DWORD hr = (DWORD)SLOT(family, 7, MATCHFN)(family, simulations & 1 ? 700 : 400, 5, simulations & 2 ? 2 : 0, &font);
            add_field("made ", simulations);
            add_field(" hr=", hr);
            flush();
            SLOT(font, 13, OUTFN)(font, &made);
            /* 太字の模倣の輪郭の規則は分かっていないので、寸法だけを比べる。 */
            measured(made, !(simulations & 1));
            release(made);
            release(font);
        }
        release(family);
    }
    put("dwsimoutline: done\r\n");
    ExitProcess(42);
}
