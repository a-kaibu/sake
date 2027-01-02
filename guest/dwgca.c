/*
 * IDWriteFontFace1 の GDI に合わせた送り幅 (縦書きでない向き) と寸法。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef unsigned short GLYPH;
typedef HRESULT(WINAPI *GOTFN)(void *self, void **got);
typedef HRESULT(WINAPI *INDEXFN)(void *self, const DWORD *points, DWORD count, GLYPH *glyphs);
typedef HRESULT(WINAPI *ADVANCESFN)(void *self, float em, float ratio, const float *matrix, BOOL natural, BOOL sideways, DWORD count, const GLYPH *glyphs, int *advances);
typedef HRESULT(WINAPI *SNAPPEDFN)(void *self, float em, float ratio, const float *matrix, int *metrics);

static void words(const int *values, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        add(" ");
        add_hex((DWORD)values[i], 8);
    }
    flush();
}

#define GLYPHS 6

static void asked(void *face, const GLYPH *glyphs, float em, float ratio, const float *matrix, BOOL natural, BOOL sideways, DWORD count) {
    static int advances[GLYPHS + 1];
    DWORD i;
    HRESULT hr;
    for (i = 0; i < GLYPHS + 1; i++) {
        advances[i] = 0x5a5a;
    }
    /* 最後のエラーは、書体の表を初めて読んだ呼び出しかで変わるので出さない。 */
    hr = SLOT(face, 24, ADVANCESFN)(face, em, ratio, matrix, natural, sideways, count, glyphs, advances);
    add_field("hr=", (DWORD)hr);
    for (i = 0; i < GLYPHS; i++) {
        add_field(" ", (DWORD)advances[i]);
    }
    flush();
}

static void snapped(void *face, float em, float ratio, const float *matrix) {
    static int metrics[13];
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 13; i++) {
        metrics[i] = 0x5a5a5a5a;
    }
    SetLastError(1234);
    hr = SLOT(face, 19, SNAPPEDFN)(face, em, ratio, matrix, metrics);
    add_field("snapped hr=", (DWORD)hr);
    add_field(" error=", GetLastError());
    flush();
    words(metrics, 13);
}

static void of_font(const char *name, const WCHAR *family_name, DWORD weight, DWORD style) {
    static const DWORD points[GLYPHS] = {'A', 'g', ' ', 'W', 0x3042, 0x4E00};
    static const float sizes[6] = {8.0f, 9.0f, 12.0f, 13.5f, 20.0f, 40.0f};
    static const float sheared[6] = {1.5f, 0.0f, 0.0f, 2.0f, 3.0f, 4.0f};
    static const float tilted[6] = {1.2f, 0.9f, 0.3f, 1.0f, 0.0f, 0.0f};
    static const float flipped[6] = {-1.5f, 0.0f, 0.0f, -2.0f, 0.0f, 0.0f};
    DWORD index = 0, i, natural;
    BOOL exists = 0;
    void *family = NULL, *font = NULL, *face = NULL;
    GLYPH glyphs[GLYPHS];
    float nan = 0.0f;
    *(DWORD *)&nan = 0x7fc00000u;
    add(name);
    flush();
    SLOT(collection, 5, FINDFN)(collection, family_name, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 7, MATCHFN)(family, weight, 5, style, &font);
    SLOT(font, 13, GOTFN)(font, &face);
    SLOT(face, 11, INDEXFN)(face, points, GLYPHS, glyphs);
    for (i = 0; i < 6; i++) {
        for (natural = 0; natural < 2; natural++) {
            add_field("size=", i);
            add_field(" natural=", natural);
            flush();
            asked(face, glyphs, sizes[i], 1.0f, NULL, natural, 0, GLYPHS);
            asked(face, glyphs, sizes[i], 1.25f, NULL, natural, 0, GLYPHS);
        }
        snapped(face, sizes[i], 1.0f, NULL);
        snapped(face, sizes[i], 1.25f, NULL);
    }
    add("matrices");
    flush();
    asked(face, glyphs, 12.0f, 1.0f, sheared, 0, 0, GLYPHS);
    asked(face, glyphs, 12.0f, 1.0f, flipped, 0, 0, GLYPHS);
    snapped(face, 12.0f, 1.0f, sheared);
    snapped(face, 12.0f, 1.0f, tilted);
    add("edges");
    flush();
    asked(face, glyphs, 0.0f, 1.0f, NULL, 0, 0, GLYPHS);
    asked(face, glyphs, -12.0f, 1.0f, NULL, 0, 0, GLYPHS);
    asked(face, glyphs, nan, 1.0f, NULL, 0, 0, GLYPHS);
    asked(face, glyphs, 12.0f, 0.0f, NULL, 0, 0, GLYPHS);
    asked(face, glyphs, 12.0f, -1.0f, NULL, 0, 0, GLYPHS);
    asked(face, glyphs, 0.4f, 1.0f, NULL, 0, 0, GLYPHS);
    asked(face, glyphs, 12.0f, 1.0f, NULL, 0, 0, 0);
    asked(face, NULL, 12.0f, 1.0f, NULL, 0, 0, GLYPHS);
    asked(face, NULL, 12.0f, 1.0f, NULL, 0, 0, 0);
    snapped(face, 0.0f, 1.0f, NULL);
    snapped(face, -12.0f, 1.0f, NULL);
    snapped(face, 12.0f, 0.0f, NULL);
    release(face);
    release(font);
    release(family);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwgca");
    of_font("segoe", L"Segoe UI", 400, 0);
    of_font("verdana", L"Verdana", 400, 0);
    of_font("gothic", L"MS Gothic", 400, 0);
    of_font("pgothic", L"MS PGothic", 400, 0);
    of_font("gothic simulated", L"MS Gothic", 700, 2);
    of_font("sans", L"Microsoft Sans Serif", 400, 0);
    put("dwgca: done\r\n");
    ExitProcess(42);
}
