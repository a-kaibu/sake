/*
 * DirectWrite の書体の実体 (IDWriteFontFace) の寸法と字の番号。機械のフォント msgothic.ttc の三つの書体で確かめる。
 *
 * - face.*: 種類・番号・模倣・字の数・設計の寸法 (10 語)。
 * - glyph.*: 文字の番号から字の番号 (無い文字は 0)、NULL と 0 の数の答え。
 * - design.*: GetDesignGlyphMetrics の 7 語 (横と縦)、字の数を超える番号。
 * - gdi.*: GetGdiCompatibleMetrics の寸法。
 * - gdiglyph.*: GetGdiCompatibleGlyphMetrics の 7 語。
 * - table.*: TryGetFontTable の大きさと初めの 8 バイト。
 * - files.*: GetFiles の数の約束。
 *
 * 同じ実行ファイルを Windows 実機と sake で動かし、標準出力と終了コードを比べる。
 */
#include "dwfonts.h"

typedef HRESULT(WINAPI *INDICESFN)(void *self, const DWORD *points, DWORD count, unsigned short *glyphs);
typedef HRESULT(WINAPI *DESIGNFN)(void *self, const unsigned short *glyphs, DWORD count, int *metrics, BOOL sideways);
typedef HRESULT(WINAPI *TABLEFN)(void *self, DWORD tag, const void **data, DWORD *size, void **context, BOOL *exists);
typedef void(WINAPI *RELEASETABLEFN)(void *self, void *context);
typedef HRESULT(WINAPI *GDIFN)(void *self, DWORD em, DWORD ppd, const void *transform, unsigned short *metrics);
typedef HRESULT(WINAPI *GDIGLYPHFN)(void *self, DWORD em, DWORD ppd, const void *transform, BOOL natural, const unsigned short *glyphs, DWORD count, int *metrics, BOOL sideways);
typedef HRESULT(WINAPI *MODEFN)(void *self, DWORD em, DWORD ppd, DWORD measuring, void *params, DWORD *mode);

static const WCHAR NAMES[3][16] = {
    {'M', 'S', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0},
    {'M', 'S', ' ', 'P', 'G', 'o', 't', 'h', 'i', 'c', 0},
    {'M', 'S', ' ', 'U', 'I', ' ', 'G', 'o', 't', 'h', 'i', 'c', 0},
};
static const DWORD POINTS[] = {0, 0x20, 0x21, 0x41, 0x57, 0x69, 0x6A, 0x7E, 0xA0, 0xA5, 0xE9, 0x3001, 0x3042, 0x30A2, 0x4E00, 0x9F8D, 0xFF21, 0xFF71, 0xD800, 0xFFFF, 0x10000, 0x2000B, 0x110000, 0xffffffffu};

static void *face;
static DWORD which;
static unsigned short glyphs[64];
static int metrics[64][7];

static void tag_row(const char *name) {
    add(name);
    add_number(which);
    add(" ");
}
static void status(HRESULT hr) {
    add(" hr=");
    add_hex((DWORD)hr, 8);
    add_field(" error=", GetLastError());
    SetLastError(MARK);
}
static void add_words(const unsigned short *words, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        add(i == 0 ? " " : ",");
        add_hex(words[i], 4);
    }
}
static void add_signed(int value) {
    if (value < 0) {
        add_char('-');
        value = -value;
    }
    add_number((DWORD)value);
}
static void add_glyph(const int *m) {
    DWORD k;
    for (k = 0; k < 7; k++) {
        add(k == 0 ? " " : ",");
        add_signed(m[k]);
    }
}

static void face_row(void) {
    unsigned short words[10];
    DWORD i;
    tag_row("face.");
    add_field("type=", SLOT(face, 3, GETFN)(face));
    add_field(" index=", SLOT(face, 5, GETFN)(face));
    add_field(" sim=", SLOT(face, 6, GETFN)(face));
    add_field(" sym=", SLOT(face, 7, GETFN)(face));
    add_field(" glyphs=", SLOT(face, 9, GETFN)(face) & 0xFFFFu);
    for (i = 0; i < 10; i++) {
        words[i] = 0;
    }
    SLOT(face, 8, METRICSFN)(face, words);
    add_words(words, 10);
    flush();
}

static void glyph_rows(void) {
    DWORD i;
    HRESULT hr;
    SetLastError(MARK);
    hr = SLOT(face, 11, INDICESFN)(face, POINTS, COUNT(POINTS), glyphs);
    tag_row("glyph.");
    status(hr);
    for (i = 0; i < COUNT(POINTS); i++) {
        add(i == 0 ? " " : ",");
        add_number(glyphs[i]);
    }
    flush();
    tag_row("glyph.");
    add("none");
    status(SLOT(face, 11, INDICESFN)(face, NULL, 0, NULL));
    flush();
}

static void design_rows(void) {
    static const unsigned short BEYOND[2] = {1, 0xFFFF};
    DWORD side, i;
    for (side = 0; side < 2; side++) {
        HRESULT hr;
        SetLastError(MARK);
        hr = SLOT(face, 10, DESIGNFN)(face, glyphs, COUNT(POINTS), &metrics[0][0], (BOOL)side);
        for (i = 0; i < COUNT(POINTS); i++) {
            tag_row("design.");
            add_number(side);
            add_field(" glyph=", glyphs[i]);
            add_glyph(metrics[i]);
            flush();
        }
        tag_row("design.");
        add_number(side);
        status(hr);
        flush();
    }
    metrics[0][0] = -1;
    metrics[1][0] = -1;
    tag_row("design.");
    add("beyond");
    status(SLOT(face, 10, DESIGNFN)(face, BEYOND, 2, &metrics[0][0], 0));
    add_glyph(metrics[0]);
    add_glyph(metrics[1]);
    flush();
    tag_row("design.");
    add("none");
    status(SLOT(face, 10, DESIGNFN)(face, NULL, 0, NULL, 0));
    flush();
}

/* 大きさ: 1, 8, 9, 12, 12.5, 13, 16, 20.25, 24, 48, 96, 300 と、誤りの 0・-1・NaN・無限大。 */
static const DWORD SIZES[] = {F_ONE, 0x41000000u, 0x41100000u, 0x41400000u, 0x41480000u, 0x41500000u, 0x41800000u, 0x41a20000u, 0x41c00000u, 0x42400000u, 0x42c00000u, 0x43960000u, 0u, F_NEG_ONE, F_NAN, F_INF};

static void gdi_rows(void) {
    static const DWORD PPDS[] = {F_ONE, 0x3fa00000u, 0x3fc00000u, 0u, F_NEG_ONE};
    DWORD i, k;
    for (i = 0; i < COUNT(SIZES); i++) {
        for (k = 0; k < COUNT(PPDS); k++) {
            unsigned short words[10];
            DWORD j;
            HRESULT hr;
            for (j = 0; j < 10; j++) {
                words[j] = 0x7777;
            }
            SetLastError(MARK);
            hr = SLOT(face, 16, GDIFN)(face, SIZES[i], PPDS[k], NULL, words);
            tag_row("gdi.");
            add_hex(SIZES[i], 8);
            add(" ");
            add_hex(PPDS[k], 8);
            status(hr);
            add_words(words, 10);
            flush();
        }
    }
}

static void gdi_glyph_rows(void) {
    DWORD i, k, j;
    for (i = 0; i < COUNT(SIZES); i++) {
        for (k = 0; k < 4; k++) {
            HRESULT hr;
            for (j = 0; j < 12; j++) {
                metrics[j][0] = -1;
            }
            SetLastError(MARK);
            hr = SLOT(face, 17, GDIGLYPHFN)(face, SIZES[i], F_ONE, NULL, (BOOL)(k & 1u), &glyphs[1], 12, &metrics[0][0], (BOOL)(k >> 1));
            tag_row("gdiglyph.");
            add_hex(SIZES[i], 8);
            add_field(" ", k);
            status(hr);
            for (j = 0; j < 12 && hr == 0; j++) {
                add_glyph(metrics[j]);
            }
            flush();
        }
    }
}

static void table_rows(void) {
    static const DWORD TAGS[] = {0x64616568u, 0x61656868u, 0x322f534fu, 0x70616d63u, 0x656d616eu, 0x54444245u, 0x46464323u, 0x66637474u, 0u};
    DWORD i;
    for (i = 0; i < COUNT(TAGS); i++) {
        const void *data = (const void *)MARK;
        void *context = (void *)MARK;
        DWORD size = MARK, k;
        BOOL exists = 9;
        HRESULT hr;
        SetLastError(MARK);
        hr = SLOT(face, 12, TABLEFN)(face, TAGS[i], &data, &size, &context, &exists);
        tag_row("table.");
        add_hex(TAGS[i], 8);
        status(hr);
        add_field(" exists=", (DWORD)exists);
        add_field(" size=", size);
        add_field(" data=", kind_of(data));
        if (hr == 0 && exists) {
            add(" ");
            for (k = 0; k < 8 && k < size; k++) {
                add_hex(((const unsigned char *)data)[k], 2);
            }
            SLOT(face, 13, RELEASETABLEFN)(face, context);
        }
        flush();
    }
}

static void file_rows(void) {
    void *files[2];
    DWORD count;
    for (count = 0; count <= 2; count++) {
        DWORD given = count;
        HRESULT hr;
        files[0] = (void *)MARK;
        files[1] = (void *)MARK;
        SetLastError(MARK);
        hr = SLOT(face, 4, FILESFN)(face, &given, files);
        tag_row("files.");
        add_number(count);
        status(hr);
        add_field(" count=", given);
        add_field(" first=", kind_of(files[0]));
        add_field(" second=", kind_of(files[1]));
        flush();
        if (hr == 0) {
            release(files[0]);
        }
        given = count;
        tag_row("files.");
        add_number(count);
        add(" null");
        status(SLOT(face, 4, FILESFN)(face, &given, NULL));
        add_field(" count=", given);
        flush();
    }
}

static void mode_rows(void) {
    DWORD i, k;
    void *params = NULL;
    SLOT(factory, 10, OUTFN)(factory, &params);
    for (i = 0; i < COUNT(SIZES); i++) {
        for (k = 0; k <= 3; k++) {
            DWORD mode = MARK;
            HRESULT hr;
            SetLastError(MARK);
            hr = SLOT(face, 15, MODEFN)(face, SIZES[i], F_ONE, k, params, &mode);
            tag_row("mode.");
            add_hex(SIZES[i], 8);
            add_field(" ", k);
            status(hr);
            add_field(" mode=", mode);
            flush();
        }
    }
    release(params);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    begin_fonts("dwface");
    for (which = 0; which < 3; which++) {
        void *family = NULL;
        void *font = NULL;
        DWORD index = 0;
        BOOL exists = 0;
        SLOT(collection, 5, FINDFN)(collection, NAMES[which], &index, &exists);
        SLOT(collection, 4, ATFN)(collection, index, &family);
        SLOT(family, 5, ATFN)(family, 0, &font);
        SLOT(font, 13, OUTFN)(font, &face);
        face_row();
        glyph_rows();
        design_rows();
        gdi_rows();
        gdi_glyph_rows();
        table_rows();
        file_rows();
        mode_rows();
        line("face release", release(face));
        release(font);
        release(family);
    }
    put("dwface: done\r\n");
    ExitProcess(42);
}
