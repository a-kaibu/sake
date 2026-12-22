/*
 * DirectWrite の文字の形式 (IDWriteTextFormat から IDWriteTextFormat3) の縦の測定: CreateTextFormat の引数の行列、既定の値、
 * 据える方法の受ける値と受けない値、名前の写し方。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "dwrite.h"

typedef HRESULT(WINAPI *CREATEFORMAT)(void *self, const WCHAR *family, void *collection, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **got);

static const Named FORMATS[] = {
    {"unknown", {0x00000000, 0x0000, 0x0000, {0xc0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46}}},
    {"format", {0x9c906818, 0x31d7, 0x4fd3, {0xa1, 0x51, 0x7c, 0x5e, 0x22, 0x5d, 0xb5, 0x5a}}},
    {"format1", {0x5f174b49, 0x0d8b, 0x4cfb, {0x8b, 0xca, 0xf1, 0xcc, 0xe9, 0xd0, 0x6c, 0x67}}},
    {"format2", {0xf67e0edd, 0x9e3d, 0x4ecc, {0x8c, 0x32, 0x41, 0x83, 0x25, 0x3d, 0xfe, 0x70}}},
    {"format3", {0x6d3b5641, 0xe550, 0x430d, {0xa8, 0x5b, 0xb7, 0xbf, 0x48, 0xa9, 0x34, 0x27}}},
    {"layout", {0x53737037, 0x6d14, 0x410b, {0x9b, 0xfe, 0x0b, 0x18, 0x2b, 0xb7, 0x09, 0x61}}},
    {"other", {0x12345678, 0x1234, 0x5678, {0x9a, 0xbc, 0xde, 0xf0, 0x11, 0x22, 0x33, 0x44}}},
};

static const DWORD FLOATS[] = {0u, F_NEG_ZERO, F_MIN, 0x00800000u, 0x3f000000u, F_ONE, 0x41200000u, F_NEG_ONE, 0x80000001u, F_MAX, F_INF, F_NEG_INF, F_NAN, 0xffc00000u};

static void *factory;
static void *format;
static WCHAR wide[400];

static const WCHAR *widen(const char *text) {
    DWORD i = 0;
    while (text[i] != 0) {
        wide[i] = (unsigned char)text[i];
        i++;
    }
    wide[i] = 0;
    return wide;
}

static HRESULT create(const WCHAR *family, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale, void **got) {
    *got = (void *)MARK;
    SetLastError(MARK);
    return SLOT(factory, 15, CREATEFORMAT)(factory, family, NULL, weight, style, stretch, size, locale, got);
}

/* 作れるかと、作れたものの太さ・傾き・幅・大きさ・タブの幅。 */
static void try_create(const char *name, DWORD value, const WCHAR *family, DWORD weight, DWORD style, DWORD stretch, DWORD size, const WCHAR *locale) {
    void *got;
    HRESULT hr;
    put(name);
    put(" ");
    put_hex(value);
    hr = create(family, weight, style, stretch, size, locale, &got);
    made(" create", hr, got);
    if (hr == 0) {
        line("  weight", SLOT(got, 22, GETFN)(got));
        line("  style", SLOT(got, 23, GETFN)(got));
        line("  stretch", SLOT(got, 24, GETFN)(got));
        line("  size", float_bits(SLOT(got, 25, GETFLOATFN)(got)));
        line("  tab", float_bits(SLOT(got, 16, GETFLOATFN)(got)));
        release(got);
    }
}

static void put_wide(const WCHAR *text, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        put(i == 0 ? "" : " ");
        put_hex(text[i]);
    }
    put("\r\n");
}

/* 名前の写し (方法の番号 slot、長さは slot の一つ前)。 */
static void names(const char *name, int slot) {
    static const int DELTAS[] = {-1, 0, 1, 2, 5};
    static const DWORD EDGES[] = {0, 0x7fffffffu, 0x80000000u, 0xffffffffu};
    WCHAR buffer[16];
    DWORD count = SLOT(format, slot - 1, GETFN)(format);
    DWORD i;
    DWORD k;
    line(name, count);
    for (i = 0; i < COUNT(DELTAS) + COUNT(EDGES); i++) {
        DWORD size = i < COUNT(DELTAS) ? (DWORD)((int)count + DELTAS[i]) : EDGES[i - COUNT(DELTAS)];
        for (k = 0; k < COUNT(buffer); k++) {
            buffer[k] = 0x5555;
        }
        line(" size", size);
        SetLastError(MARK);
        result("  copy", SLOT(format, slot, NAMEFN)(format, buffer, size));
        put("  ");
        put_wide(buffer, 10);
    }
}

/* 一つの値を据える方法と、読む方法。 */
static void choices(const char *name, int set, int get, DWORD last) {
    DWORD i;
    put(name);
    put("\r\n");
    line(" default", SLOT(format, get, GETFN)(format));
    for (i = 0; i <= last + 2; i++) {
        DWORD value = i == last + 2 ? 0xffffffffu : i;
        line(" set", value);
        SetLastError(MARK);
        result("  hr", SLOT(format, set, SETFN)(format, value));
        line("  now", SLOT(format, get, GETFN)(format));
    }
    SLOT(format, set, SETFN)(format, 0);
}

static void tabs(void) {
    DWORD i;
    line("tab default", float_bits(SLOT(format, 16, GETFLOATFN)(format)));
    for (i = 0; i < COUNT(FLOATS); i++) {
        line(" set", FLOATS[i]);
        SetLastError(MARK);
        result("  hr", SLOT(format, 8, SETFN)(format, FLOATS[i]));
        line("  now", float_bits(SLOT(format, 16, GETFLOATFN)(format)));
    }
}

typedef struct {
    DWORD method;
    DWORD height;
    DWORD baseline;
    DWORD leading;
    DWORD gap;
} Spacing;

static void put_spacing(void) {
    DWORD method = MARK;
    DWORD height = MARK;
    DWORD baseline = MARK;
    Spacing got = {MARK, MARK, MARK, MARK, MARK};
    SetLastError(MARK);
    result("  get", SLOT(format, 18, OUT3FN)(format, &method, &height, &baseline));
    line("   method", method);
    line("   height", height);
    line("   baseline", baseline);
    SetLastError(MARK);
    result("  get2", SLOT(format, 37, OUTFN)(format, &got));
    line("   method", got.method);
    line("   height", got.height);
    line("   baseline", got.baseline);
    line("   leading", got.leading);
    line("   gap", got.gap);
}

static void set_spacing(DWORD method, DWORD height, DWORD baseline) {
    line(" method", method);
    line(" height", height);
    line(" baseline", baseline);
    SetLastError(MARK);
    result("  hr", SLOT(format, 10, THREEFN)(format, method, height, baseline));
    put_spacing();
}

static void set_spacing2(DWORD method, DWORD height, DWORD baseline, DWORD leading, DWORD gap) {
    Spacing given = {method, height, baseline, leading, gap};
    line(" method", method);
    line(" height", height);
    line(" baseline", baseline);
    line(" leading", leading);
    line(" gap", gap);
    SetLastError(MARK);
    result("  hr", SLOT(format, 36, OUTFN)(format, &given));
    put_spacing();
}

static void spacing(void) {
    DWORD i;
    put("spacing\r\n");
    put_spacing();
    for (i = 0; i <= 4; i++) {
        set_spacing(i == 4 ? 0xffffffffu : i, 0x41a00000u, 0x41800000u);
    }
    for (i = 0; i < COUNT(FLOATS); i++) {
        set_spacing(1, FLOATS[i], 0x41800000u);
        set_spacing(1, 0x41a00000u, FLOATS[i]);
        set_spacing(0, FLOATS[i], FLOATS[i]);
        set_spacing(2, FLOATS[i], 0x3f400000u);
    }
    put("spacing2\r\n");
    for (i = 0; i <= 4; i++) {
        set_spacing2(i == 4 ? 0xffffffffu : i, 0x41a00000u, 0x41800000u, 0x3f000000u, 0);
        set_spacing2(1, 0x41a00000u, 0x41800000u, 0x3e800000u, i == 4 ? 0xffffffffu : i);
    }
    for (i = 0; i < COUNT(FLOATS); i++) {
        set_spacing2(1, 0x41a00000u, 0x41800000u, FLOATS[i], 1);
        set_spacing2(0, 0x41a00000u, 0x41800000u, FLOATS[i], 2);
    }
    set_spacing2(1, 0x41a00000u, 0x41800000u, 0x3fc00000u, 0);
    /* 三つの引数の方は、前に据えた leading と gap を残すか。 */
    set_spacing2(1, 0x41a00000u, 0x41800000u, 0x3e800000u, 2);
    set_spacing(1, 0x41200000u, 0x41000000u);
}

typedef struct {
    DWORD granularity;
    DWORD delimiter;
    DWORD count;
} Trimming;

static void put_trimming(void) {
    Trimming got = {MARK, MARK, MARK};
    void *sign = (void *)MARK;
    SetLastError(MARK);
    result("  get", SLOT(format, 17, TWOFN)(format, &got, &sign));
    line("   granularity", got.granularity);
    line("   delimiter", got.delimiter);
    line("   count", got.count);
    line("   sign", kind_of(sign));
}

static void trimming(void) {
    static const DWORD DELIMITERS[] = {0, 0x20u, 0x2fu, 0xffffu, 0x10000u, 0x10ffffu, 0x110000u, 0xffffffffu, 0xd800u};
    static const DWORD COUNTS[] = {0, 1, 2, 0xffffffffu};
    DWORD i;
    Trimming given;
    put("trimming\r\n");
    put_trimming();
    for (i = 0; i <= 4; i++) {
        given.granularity = i == 4 ? 0xffffffffu : i;
        given.delimiter = 0x2fu;
        given.count = 1;
        line(" granularity", given.granularity);
        SetLastError(MARK);
        result("  hr", SLOT(format, 9, TWOFN)(format, &given, NULL));
        put_trimming();
    }
    for (i = 0; i < COUNT(DELIMITERS); i++) {
        given.granularity = 1;
        given.delimiter = DELIMITERS[i];
        given.count = 1;
        line(" delimiter", given.delimiter);
        SetLastError(MARK);
        result("  hr", SLOT(format, 9, TWOFN)(format, &given, NULL));
        put_trimming();
    }
    for (i = 0; i < COUNT(COUNTS); i++) {
        given.granularity = 2;
        given.delimiter = 0;
        given.count = COUNTS[i];
        line(" count", given.count);
        SetLastError(MARK);
        result("  hr", SLOT(format, 9, TWOFN)(format, &given, NULL));
        put_trimming();
    }
}

/* NULL の引数。 */
static void null_family(void) {
    void *got;
    HRESULT hr = create(NULL, 400, 0, 5, 0x41800000u, widen("ja-jp"), &got);
    made("null family", hr, got);
}
static void null_locale(void) {
    void *got;
    HRESULT hr = create(widen("Arial"), 400, 0, 5, 0x41800000u, NULL, &got);
    made("null locale", hr, got);
}
static void null_out(void) {
    SetLastError(MARK);
    result("null out", SLOT(factory, 15, CREATEFORMAT)(factory, widen("Arial"), NULL, 400, 0, 5, 0x41800000u, widen("a"), NULL));
}
static void null_out_bad(void) {
    SetLastError(MARK);
    result("null out bad", SLOT(factory, 15, CREATEFORMAT)(factory, widen("Arial"), NULL, 0, 0, 5, 0x41800000u, widen("a"), NULL));
}
static void null_trimming(void) {
    SetLastError(MARK);
    result("null trimming", SLOT(format, 9, TWOFN)(format, NULL, NULL));
}
static void null_get_trimming(void) {
    SetLastError(MARK);
    result("null get trimming", SLOT(format, 17, TWOFN)(format, NULL, NULL));
}
static void null_get_spacing(void) {
    SetLastError(MARK);
    result("null get spacing", SLOT(format, 18, OUT3FN)(format, NULL, NULL, NULL));
}
static void null_spacing(void) {
    SetLastError(MARK);
    result("null spacing", SLOT(format, 36, OUTFN)(format, NULL));
}
static void null_get_spacing2(void) {
    SetLastError(MARK);
    result("null get spacing2", SLOT(format, 37, OUTFN)(format, NULL));
}
static void null_name(void) {
    SetLastError(MARK);
    result("null name", SLOT(format, 21, NAMEFN)(format, NULL, 32));
}
static void null_name_empty(void) {
    SetLastError(MARK);
    result("null name empty", SLOT(format, 21, NAMEFN)(format, NULL, 0));
}

void entry(void) {
    static const DWORD WEIGHTS[] = {0, 1, 2, 399, 400, 700, 950, 998, 999, 1000, 0xffffffffu, 0x7fffffffu};
    static const DWORD SIZES[] = {0u, F_NEG_ZERO, F_MIN, 0x00800000u, 0x33d6bf95u, 0x3dcccccdu, F_ONE, 0x41400000u, 0x41480000u, 0x42c80000u, 0x46fffe00u, 0x47000000u, 0x4b800000u, 0x7e000000u, 0x7e800000u, 0x7effffffu, 0x7f000000u, F_MAX, F_NEG_ONE, F_INF, F_NEG_INF, F_NAN};
    static const char *const LOCALES[] = {"", "ja-jp", "JA-JP", "en-US", "xx", "not a locale", "ja_JP", "a b"};
    static WCHAR other[400];
    void *got;
    HRESULT hr;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("dwformat: start\r\n");
    line("factory", (DWORD)DWriteCreateFactory(1, &IID_FACTORY, &factory));
    other[0] = 'j';
    other[1] = 'A';
    other[2] = 0;

    for (i = 0; i < COUNT(WEIGHTS); i++) {
        try_create("weight", WEIGHTS[i], widen("Arial"), WEIGHTS[i], 0, 5, 0x41800000u, other);
    }
    for (i = 0; i <= 4; i++) {
        DWORD value = i == 4 ? 0xffffffffu : i;
        try_create("style", value, widen("Arial"), 400, value, 5, 0x41800000u, other);
    }
    for (i = 0; i <= 11; i++) {
        DWORD value = i == 11 ? 0xffffffffu : i;
        try_create("stretch", value, widen("Arial"), 400, 0, value, 0x41800000u, other);
    }
    for (i = 0; i < COUNT(SIZES); i++) {
        try_create("size", SIZES[i], widen("Arial"), 400, 0, 5, SIZES[i], other);
    }
    /* 名前: 空、無い書体、長い名前。 */
    try_create("family empty", 0, widen(""), 400, 0, 5, 0x41800000u, other);
    try_create("family missing", 0, widen("No Such Font"), 400, 0, 5, 0x41800000u, other);
    for (i = 0; i < 300; i++) {
        wide[i] = 'x';
    }
    wide[300] = 0;
    try_create("family long", 300, wide, 400, 0, 5, 0x41800000u, other);

    /* ロケールの名前の写し。 */
    for (i = 0; i < COUNT(LOCALES); i++) {
        DWORD k = 0;
        while (LOCALES[i][k] != 0) {
            other[k] = (unsigned char)LOCALES[i][k];
            k++;
        }
        other[k] = 0;
        hr = create(widen("mS gOTHIC"), 400, 0, 5, 0x41800000u, other, &got);
        put("locale ");
        put(LOCALES[i]);
        made("", hr, got);
        if (hr == 0) {
            format = got;
            names(" locale", 27);
            release(got);
        }
    }
    for (i = 80; i <= 90; i++) {
        DWORD k;
        for (k = 0; k < i; k++) {
            other[k] = 'q';
        }
        other[i] = 0;
        hr = create(widen("Arial"), 400, 0, 5, 0x41800000u, other, &got);
        line("locale length", i);
        made("  create", hr, got);
        if (hr == 0) {
            line("  length", SLOT(got, 26, GETFN)(got));
            release(got);
        }
    }

    other[0] = 'j';
    other[1] = 'A';
    other[2] = 0;
    line("create", (DWORD)create(widen("mS gOTHIC"), 400, 0, 5, 0x41480000u, other, &format));
    line(" add", add_ref(format));
    line(" release", release(format));
    query_all(format, FORMATS, COUNT(FORMATS));
    names("family", 21);
    choices("text alignment", 3, 11, 3);
    choices("paragraph alignment", 4, 12, 2);
    choices("word wrapping", 5, 13, 4);
    choices("reading direction", 6, 14, 3);
    choices("flow direction", 7, 15, 3);
    choices("vertical glyph orientation", 28, 29, 1);
    choices("last line wrapping", 30, 31, 1);
    choices("optical alignment", 32, 33, 1);
    choices("automatic font axes", 42, 41, 3);
    tabs();
    spacing();
    trimming();
    got = (void *)MARK;
    SetLastError(MARK);
    hr = SLOT(format, 35, OUTFN)(format, &got);
    made("fallback", hr, got);
    SetLastError(MARK);
    result("set fallback", SLOT(format, 34, OUTFN)(format, NULL));
    line("axis count", SLOT(format, 39, GETFN)(format));

    guarded("null family", null_family);
    guarded("null locale", null_locale);
    guarded("null out", null_out);
    guarded("null out bad", null_out_bad);
    guarded("null trimming", null_trimming);
    guarded("null get trimming", null_get_trimming);
    guarded("null get spacing", null_get_spacing);
    guarded("null spacing", null_spacing);
    guarded("null get spacing2", null_get_spacing2);
    guarded("null name", null_name);
    guarded("null name empty", null_name_empty);

    /* 工場を先に放しても、形式は残る。 */
    line("factory release", release(factory));
    line("weight", SLOT(format, 22, GETFN)(format));
    line("release", release(format));
    put("dwformat: done\r\n");
    ExitProcess(42);
}
