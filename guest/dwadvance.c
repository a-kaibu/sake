/*
 * IDWriteFontFace1 の送り幅と字詰め (GetDesignGlyphAdvances・GetKerningPairAdjustments・HasKerningPairs) と、設計の寸法。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef unsigned short WORD;

typedef DWORD(WINAPI *NUMBERFN)(void *self);
typedef HRESULT(WINAPI *GOTFN)(void *self, void **got);
typedef HRESULT(WINAPI *ADVANCEFN)(void *self, DWORD count, const WORD *glyphs, int *advances, BOOL sideways);
typedef HRESULT(WINAPI *KERNFN)(void *self, DWORD count, const WORD *glyphs, int *adjustments);
typedef HRESULT(WINAPI *INDICESFN)(void *self, const DWORD *codes, DWORD count, WORD *glyphs);

static void say(const char *what, DWORD value) {
    add(what);
    add_field("=", value);
    flush();
}

typedef HRESULT(WINAPI *DESIGNFN)(void *self, const WORD *glyphs, DWORD count, void *metrics, BOOL sideways);

static const WORD GLYPHS[8] = {0, 1, 3, 36, 57, 74, 92, 65535};
static int values[16];

static void fill(void) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        values[i] = 0x5a5a5a5a;
    }
}

/* 最後のエラーを書く呼び出しは字詰めだけ: 送りと寸法の呼び出しの最後のエラーは、Windows の書体の読み込みの順で変わる。 */
static void shown(const char *what, HRESULT hr, DWORD count, BOOL with_error) {
    DWORD i;
    DWORD error = GetLastError();
    add(what);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    for (i = 0; i < count; i++) {
        add(" ");
        add_hex((DWORD)values[i], 8);
    }
    if (with_error) {
        add_field(" error=", error);
    }
    flush();
}

static void advances(void *face, const char *what, DWORD count, const WORD *glyphs, int *out_values, BOOL sideways) {
    HRESULT hr;
    fill();
    SetLastError(1234);
    hr = SLOT(face, 23, ADVANCEFN)(face, count, glyphs, out_values, sideways);
    shown(what, hr, 9, 0);
}

static void kerning(void *face, const char *what, DWORD count, const WORD *glyphs, int *out_values) {
    HRESULT hr;
    fill();
    SetLastError(1234);
    hr = SLOT(face, 25, KERNFN)(face, count, glyphs, out_values);
    shown(what, hr, 9, 1);
}

static void designs(void *face, const char *what, BOOL sideways) {
    static int metrics[7 * 8 + 1];
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 7 * 8 + 1; i++) {
        metrics[i] = 0x5a5a5a5a;
    }
    SetLastError(1234);
    hr = SLOT(face, 10, DESIGNFN)(face, GLYPHS, 8, metrics, sideways);
    add(what);
    add(" hr=");
    add_hex((DWORD)hr, 8);
    flush();
    for (i = 0; i < 8; i++) {
        DWORD k;
        add_field("glyph ", i);
        for (k = 0; k < 7; k++) {
            add(" ");
            add_hex((DWORD)metrics[i * 7 + k], 8);
        }
        flush();
    }
}

static void of_family(const char *name, const WCHAR *family_name, DWORD weight, DWORD style) {
    static const DWORD CODES[16] = {'A', 'V', 'A', 'T', 'o', 'W', 'a', ' ', 'L', 'Y', 'f', 'f', '.', 'r', ',', 'P'};
    static WORD pairs[16];
    DWORD index = 0;
    BOOL exists = 0;
    void *family = NULL, *font = NULL, *face = NULL;
    add(name);
    add_field(" weight=", weight);
    add_field(" style=", style);
    flush();
    SLOT(collection, 5, FINDFN)(collection, family_name, &index, &exists);
    SLOT(collection, 4, ATFN)(collection, index, &family);
    SLOT(family, 7, MATCHFN)(family, weight, 5, style, &font);
    SLOT(font, 13, GOTFN)(font, &face);
    advances(face, "advances", 8, GLYPHS, values, 0);
    advances(face, "sideways", 8, GLYPHS, values, 1);
    advances(face, "advances again", 8, GLYPHS, values, 0);
    advances(face, "advances none", 0, GLYPHS, values, 0);
    advances(face, "advances null none", 0, NULL, NULL, 0);
    advances(face, "advances null glyphs", 2, NULL, values, 0);
    designs(face, "design", 0);
    designs(face, "design sideways", 1);
    say("kerned", (DWORD)SLOT(face, 26, NUMBERFN)(face));
    SetLastError(1234);
    say("indices", (DWORD)SLOT(face, 11, INDICESFN)(face, CODES, 16, pairs));
    say("error", GetLastError());
    kerning(face, "kerning", 8, pairs, values);
    kerning(face, "kerning rest", 8, pairs + 8, values);
    kerning(face, "kerning none", 0, pairs, values);
    kerning(face, "kerning one", 1, pairs, values);
    kerning(face, "kerning null none", 0, NULL, NULL);
    kerning(face, "kerning null glyphs", 2, NULL, values);
    kerning(face, "kerning unknown", 1, GLYPHS + 7, values);
    release(face);
    release(font);
    release(family);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwadvance");
    of_family("segoe", L"Segoe UI", 400, 0);
    of_family("segoe italic", L"Segoe UI", 700, 2);
    of_family("verdana", L"Verdana", 400, 0);
    of_family("gothic", L"MS Gothic", 400, 0);
    of_family("gothic", L"MS Gothic", 700, 0);
    of_family("gothic", L"MS Gothic", 400, 2);
    of_family("gothic", L"MS Gothic", 700, 2);
    of_family("pgothic", L"MS PGothic", 700, 2);
    of_family("yugothic", L"Yu Gothic UI", 400, 0);
    put("dwadvance: done\r\n");
    ExitProcess(42);
}
