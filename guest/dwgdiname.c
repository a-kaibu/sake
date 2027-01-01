/*
 * IDWriteGdiInterop の名前と太さの選び方: 集まりの全ての書体の LOGFONT への変換と、全ての GDI の書体名について太さ 0 から 1001 と傾きで
 * CreateFontFromLOGFONT が選ぶ書体が変わる所を出力する。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *LOGFONTFN)(void *self, const void *logfont, void **got);
typedef HRESULT(WINAPI *FROMFONTFN)(void *self, void *font, void *logfont, BOOL *system);
typedef HRESULT(WINAPI *FROMFACEFN)(void *self, void *face, void *logfont);
typedef HRESULT(WINAPI *INTEROPFN)(void *self, void **got);
typedef DWORD(WINAPI *COUNTFN)(void *self);
typedef HRESULT(WINAPI *COLLECTIONFN)(void *self, void **got, BOOL check);
typedef HRESULT(WINAPI *INDEXFN)(void *self, DWORD index, void **got);
typedef HRESULT(WINAPI *STRINGFN)(void *self, DWORD index, WCHAR *text, DWORD size);

typedef struct {
    long height, width, escapement, orientation, weight;
    unsigned char italic, underline, strike, charset, out, clip, quality, pitch;
    WCHAR face[32];
} LOGFONT;


static void *interop;

static void text_of(const WCHAR *text) {
    add(" \"");
    add_wide(text);
    add("\"");
}

static void zero(LOGFONT *log) {
    unsigned char *bytes = (unsigned char *)log;
    DWORD i;
    for (i = 0; i < sizeof(*log); i++) {
        bytes[i] = 0;
    }
}

typedef HRESULT(WINAPI *INFOFN)(void *self, DWORD id, void **strings, BOOL *exists);

#define NAMES 2000u
static WCHAR names[NAMES][64];
static DWORD named_count;

static BOOL same(const WCHAR *a, const WCHAR *b) {
    DWORD i;
    for (i = 0; i < 64; i++) {
        if (a[i] != b[i]) {
            return FALSE;
        }
        if (a[i] == 0) {
            return TRUE;
        }
    }
    return TRUE;
}

/* 書体の情報 id の、全ての地域の名前を、初めてなら覚える。 */
static void remember(void *font, DWORD id) {
    void *strings = NULL;
    BOOL exists = FALSE;
    WCHAR text[64];
    DWORD i, k, count;
    SLOT(font, 9, INFOFN)(font, id, &strings, &exists);
    if (strings == NULL) {
        return;
    }
    count = SLOT(strings, 3, GETFN)(strings);
    for (k = 0; k < count; k++) {
        for (i = 0; i < 64; i++) {
            text[i] = 0;
        }
        SLOT(strings, 8, STRINGFN)(strings, k, text, 64);
        for (i = 0; i < named_count; i++) {
            if (same(names[i], text)) {
                break;
            }
        }
        if (i == named_count && named_count < NAMES) {
            for (i = 0; i < 64; i++) {
                names[named_count][i] = text[i];
            }
            named_count++;
        }
    }
    release(strings);
}

static void gather(void) {
    void *collection = NULL;
    DWORD families, i, j;
    SLOT(factory, 3, COLLECTIONFN)(factory, &collection, FALSE);
    families = SLOT(collection, 3, COUNTFN)(collection);
    for (i = 0; i < families; i++) {
        void *family = NULL;
        DWORD fonts;
        SLOT(collection, 4, INDEXFN)(collection, i, &family);
        fonts = SLOT(family, 4, COUNTFN)(family);
        for (j = 0; j < fonts; j++) {
            void *font = NULL;
            SLOT(family, 5, INDEXFN)(family, j, &font);
            remember(font, 11);
            remember(font, 16);
            release(font);
        }
        release(family);
    }
    release(collection);
}

typedef struct {
    DWORD hr, weight, stretch, style, simulations, lf, italic;
    WCHAR family[64], face[64];
} Seen;

static void first_name(void *strings, WCHAR *text) {
    DWORD i;
    for (i = 0; i < 64; i++) {
        text[i] = 0;
    }
    SLOT(strings, 8, STRINGFN)(strings, 0, text, 64);
    release(strings);
}

/* 集まりの書体ごとの、LOGFONT への変換。 */
static void converted(void) {
    void *collection = NULL;
    DWORD families, i, j;
    SLOT(factory, 3, COLLECTIONFN)(factory, &collection, FALSE);
    families = SLOT(collection, 3, COUNTFN)(collection);
    for (i = 0; i < families; i++) {
        void *family = NULL;
        DWORD fonts;
        SLOT(collection, 4, INDEXFN)(collection, i, &family);
        fonts = SLOT(family, 4, COUNTFN)(family);
        for (j = 0; j < fonts; j++) {
            void *font = NULL;
            LOGFONT got;
            BOOL system = 0;
            HRESULT hr;
            SLOT(family, 5, INDEXFN)(family, j, &font);
            zero(&got);
            hr = SLOT(interop, 4, FROMFONTFN)(interop, font, &got, &system);
            add_field("font ", i);
            add_field(" ", j);
            add_field(" hr=", (DWORD)hr);
            add_field(" lf=", (DWORD)got.weight);
            add_field(" ", got.italic);
            text_of(got.face);
            flush();
            release(font);
        }
        release(family);
    }
    release(collection);
}

static void look(const WCHAR *name, DWORD weight, DWORD italic, Seen *seen) {
    LOGFONT log, got;
    void *font = NULL, *family = NULL, *strings = NULL;
    BOOL system = 0;
    DWORD i;
    zero(&log);
    log.weight = (long)weight;
    log.italic = (unsigned char)italic;
    log.charset = 1;
    for (i = 0; i < 31 && name[i] != 0; i++) {
        log.face[i] = name[i];
    }
    seen->hr = (DWORD)SLOT(interop, 3, LOGFONTFN)(interop, &log, &font);
    seen->weight = seen->stretch = seen->style = seen->simulations = seen->lf = seen->italic = 0;
    seen->family[0] = seen->face[0] = 0;
    if (seen->hr != 0) {
        return;
    }
    seen->weight = SLOT(font, 4, GETFN)(font);
    seen->stretch = SLOT(font, 5, GETFN)(font);
    seen->style = SLOT(font, 6, GETFN)(font);
    seen->simulations = SLOT(font, 10, GETFN)(font);
    SLOT(font, 3, OUTFN)(font, &family);
    SLOT(family, 6, OUTFN)(family, &strings);
    first_name(strings, seen->family);
    release(family);
    SLOT(font, 8, OUTFN)(font, &strings);
    first_name(strings, seen->face);
    zero(&got);
    SLOT(interop, 4, FROMFONTFN)(interop, font, &got, &system);
    seen->lf = (DWORD)got.weight;
    seen->italic = got.italic;
    release(font);
}

static BOOL alike(const Seen *a, const Seen *b) {
    return a->hr == b->hr && a->weight == b->weight && a->stretch == b->stretch && a->style == b->style && a->simulations == b->simulations
        && a->lf == b->lf && a->italic == b->italic && same(a->family, b->family) && same(a->face, b->face);
}

/* 太さ weight で選ぶ書体の実体の字の数。同じ名前の書体を分ける。 */
static DWORD glyphs_of(const WCHAR *name, DWORD weight, DWORD italic) {
    LOGFONT log;
    void *font = NULL, *face = NULL;
    DWORD i, count;
    zero(&log);
    log.weight = (long)weight;
    log.italic = (unsigned char)italic;
    log.charset = 1;
    for (i = 0; i < 31 && name[i] != 0; i++) {
        log.face[i] = name[i];
    }
    SLOT(interop, 3, LOGFONTFN)(interop, &log, &font);
    SLOT(font, 13, OUTFN)(font, &face);
    count = SLOT(face, 9, GETFN)(face) & 0xffffu;
    release(face);
    release(font);
    return count;
}

static void print(const WCHAR *name, DWORD from, DWORD italic, const Seen *seen) {
    add_field(" ", from);
    add_field(" ", italic);
    add_field(" hr=", seen->hr);
    if (seen->hr == 0) {
        add_field(" ", seen->weight);
        add_field(" ", seen->stretch);
        add_field(" ", seen->style);
        add_field(" ", seen->simulations);
        add_field(" lf=", seen->lf);
        add_field(" ", seen->italic);
        text_of(seen->family);
        text_of(seen->face);
        add_field(" glyphs=", glyphs_of(name, from, italic));
    }
    flush();
}

void entry(void) {
    DWORD i, w, italic;
    void *first = NULL;
    static Seen seen[2];
    DWORD at = 0;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwgdiname");
    SLOT(factory, 17, INTEROPFN)(factory, &first);
    interop = first;
    converted();
    gather();
    add_field("names ", named_count);
    flush();
    for (i = 0; i < named_count; i++) {
        add("name");
        text_of(names[i]);
        flush();
        for (italic = 0; italic < 2; italic++) {
            for (w = 0; w <= 1001; w++) {
                look(names[i], w, italic, &seen[at ^ 1]);
                if (w == 0 || !alike(&seen[at], &seen[at ^ 1])) {
                    print(names[i], w, italic, &seen[at ^ 1]);
                    at ^= 1;
                }
            }
        }
    }
    put("dwgdiname: done\r\n");
    ExitProcess(42);
}
