/*
 * 模した太字と斜体の書体 (IDWriteFactory::CreateFontFace の simulations) の輪郭と字の寸法。MS Gothic で、模さない書体と比べる。
 *
 * 座標は float のビットの並びで書く。同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwsink.h"

typedef HRESULT(WINAPI *OUTLINEFN)(void *self, DWORD em, const unsigned short *glyphs, const DWORD *advances, const void *offsets, DWORD count, BOOL sideways, BOOL right_to_left, void *sink);
typedef HRESULT(WINAPI *INDICESFN)(void *self, const DWORD *points, DWORD count, unsigned short *glyphs);
typedef HRESULT(WINAPI *DESIGNFN)(void *self, const unsigned short *glyphs, DWORD count, DWORD *metrics, BOOL sideways);
typedef HRESULT(WINAPI *FILESFN)(void *self, DWORD *count, void **files);
typedef HRESULT(WINAPI *MAKEFACEFN)(void *self, DWORD kind, DWORD count, void *const *files, DWORD index, DWORD simulations, void **face);
typedef DWORD(WINAPI *NUMBERFN)(void *self);

static const WCHAR NAME[] = {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0};

static void measured(void *made) {
    static const DWORD POINTS[] = {0x41, 0x3042, 0x4E00};
    static const DWORD SIZES[] = {0x41800000u, 0x43800000u};
    DWORD i, k;
    add_field("simulations=", SLOT(made, 9, NUMBERFN)(made));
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
        for (k = 0; k < COUNT(SIZES); k++) {
            add_field("size ", k);
            flush();
            SLOT(made, 14, OUTLINEFN)(made, SIZES[k], &glyph, NULL, NULL, 1, 0, 0, (void *)&sink);
        }
    }
}

void entry(void) {
    void *family = NULL, *font = NULL, *face = NULL, *file = NULL;
    DWORD index = 0, count = 1, simulations;
    BOOL exists = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwsimoutline");
    SLOT(collection, 5, FINDFN)(collection, NAME, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 5, ATFN)(family, 0, &font);
    SLOT(font, 13, OUTFN)(font, &face);
    add_field("files hr=", (DWORD)SLOT(face, 4, FILESFN)(face, &count, &file));
    flush();
    for (simulations = 0; simulations < 4; simulations++) {
        void *made = NULL;
        DWORD hr = (DWORD)SLOT(factory, 9, MAKEFACEFN)(factory, SLOT(face, 3, NUMBERFN)(face), 1, &file, SLOT(face, 5, NUMBERFN)(face), simulations, &made);
        add_field("made ", simulations);
        add_field(" hr=", hr);
        flush();
        if (made != NULL) {
            measured(made);
            release(made);
        }
    }
    release(file);
    release(face);
    release(font);
    release(family);
    put("dwsimoutline: done\r\n");
    ExitProcess(42);
}
