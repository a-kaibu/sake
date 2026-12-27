/*
 * IDWriteFactory::CreateTextLayout と CreateGdiCompatibleTextLayout、作ったレイアウトの測る方法と範囲の方法。32 ビットと x64 の両方から
 * 呼ぶ。DWRITE_TEXT_RANGE は値で渡すので、32 ビットは二語、x64 は一つのレジスタになる。
 */
#include "answer.h"

typedef struct {
    DWORD first;
    DWORD length;
} RANGE;

typedef DWORD(WINAPI *COUNTFN)(void *self);
typedef float(WINAPI *GETFLOATFN)(void *self);
typedef DWORD(WINAPI *SETFLOATFN)(void *self, float value);
typedef DWORD(WINAPI *CREATEFORMAT)(void *self, const unsigned short *family, void *collection, DWORD weight, DWORD style, DWORD stretch, float size, const unsigned short *locale, void **got);
typedef DWORD(WINAPI *CREATELAYOUT)(void *self, const unsigned short *text, DWORD length, void *format, float width, float height, void **got);
typedef DWORD(WINAPI *CREATEGDI)(void *self, const unsigned short *text, DWORD length, void *format, float width, float height, float pixels, const float *matrix, DWORD natural, void **got);
typedef DWORD(WINAPI *SETWORD)(void *self, DWORD value, RANGE range);
typedef DWORD(WINAPI *SETNAME)(void *self, const unsigned short *name, RANGE range);
typedef DWORD(WINAPI *SETOBJECT)(void *self, void *object, RANGE range);
typedef DWORD(WINAPI *SETSIZE)(void *self, float size, RANGE range);
typedef DWORD(WINAPI *SETGAPS)(void *self, float leading, float trailing, float least, RANGE range);
typedef DWORD(WINAPI *GETWORD)(void *self, DWORD at, DWORD *value, RANGE *range);
typedef DWORD(WINAPI *GETOBJECT)(void *self, DWORD at, void **got, RANGE *range);
typedef DWORD(WINAPI *GETNAME)(void *self, DWORD at, unsigned short *name, DWORD size, RANGE *range);
typedef DWORD(WINAPI *GETGAPS)(void *self, DWORD at, float *leading, float *trailing, float *least, RANGE *range);
typedef DWORD(WINAPI *METRICSFN)(void *self, DWORD *metrics);
typedef DWORD(WINAPI *ITEMSFN)(void *self, DWORD *items, DWORD room, DWORD *total);

IMPORT DWORD WINAPI DWriteCreateFactory(DWORD type, const DWORD *iid, void **factory);

#define SLOT(object, at, type) ((type)(*(void ***)(object))[at])
#define UNTOUCHED ((void *)0xCCCCCCCCu)

static const DWORD factory_iid[4] = {0xB859EE5Au, 0x4B5BD838u, 0xDC1AE8A2u, 0x48DB937Du};
static const unsigned short FAMILY[] = {'V', 'e', 'r', 'd', 'a', 'n', 'a', 0};
static const unsigned short OTHER[] = {'S', 'e', 'g', 'o', 'e', ' ', 'U', 'I', 0};
static const unsigned short LOCALE[] = {'e', 'n', '-', 'U', 'S', 0};
static const unsigned short JAPANESE[] = {'j', 'a', '-', 'J', 'P', 0};
static const unsigned short TEXT[] = {'H', 'e', 'l', 'l', 'o', ' ', 'w', 'o', 'r', 'l', 'd', '\n', 'a', 'b', 'c', 0};
#define UNITS 15
static void *factory;
/* 小数を使うゲストの求める名前。 */
int _fltused = 0;

static DWORD float_bits(float value) {
    union {
        float value;
        DWORD bits;
    } u;
    u.value = value;
    return u.bits;
}

static RANGE range_of(DWORD first, DWORD length) {
    RANGE range;
    range.first = first;
    range.length = length;
    return range;
}

static void range_line(const RANGE *range) {
    line("  first", range->first);
    line("  length", range->length);
}

static void word_at(const char *name, void *layout, int slot, DWORD at) {
    DWORD value = 7;
    RANGE range = {7, 7};
    answered(name, SLOT(layout, slot, GETWORD)(layout, at, &value, &range));
    line("  value", value);
    range_line(&range);
}

static void object_at(const char *name, void *layout, int slot, DWORD at) {
    void *got = UNTOUCHED;
    RANGE range = {7, 7};
    answered(name, SLOT(layout, slot, GETOBJECT)(layout, at, &got, &range));
    line("  null", got == NULL);
    if (got != NULL && got != UNTOUCHED) {
        line("  release", SLOT(got, 2, COUNTFN)(got) != 0);
    }
    range_line(&range);
}

static void name_at(const char *name, void *layout, int slot, DWORD at) {
    unsigned short text[16];
    DWORD units[8];
    DWORD count = 7;
    RANGE range = {7, 7};
    DWORD i;
    for (i = 0; i < 16; i++) {
        text[i] = 0;
    }
    answered(name, SLOT(layout, slot - 1, GETWORD)(layout, at, &count, &range));
    line("  count", count);
    answered("  copy", SLOT(layout, slot, GETNAME)(layout, at, text, 16, &range));
    for (i = 0; i < 8; i++) {
        units[i] = text[i];
    }
    words("  units", units, 8);
    range_line(&range);
}

static void items(const char *name, void *layout, int slot, DWORD width) {
    DWORD got[64];
    DWORD total = 7;
    DWORD i;
    for (i = 0; i < 64; i++) {
        got[i] = 0;
    }
    answered(name, SLOT(layout, slot, ITEMSFN)(layout, got, 1, &total));
    line("  total", total);
    answered("  all", SLOT(layout, slot, ITEMSFN)(layout, got, 64 / width, &total));
    for (i = 0; i < total && (i + 1) * width <= 64; i++) {
        words("  item", got + i * width, width);
    }
}

static void measured(void *layout) {
    DWORD metrics[10];
    DWORD i;
    for (i = 0; i < 10; i++) {
        metrics[i] = 7;
    }
    answered("metrics", SLOT(layout, 60, METRICSFN)(layout, metrics));
    words("  words", metrics, 9);
    answered("metrics 1", SLOT(layout, 71, METRICSFN)(layout, metrics));
    words("  words", metrics, 10);
    items("lines", layout, 59, 6);
    items("lines 1", layout, 83, 8);
    items("clusters", layout, 62, 2);
}

static void styles(void *layout) {
    float leading = 7.0f;
    float trailing = 7.0f;
    float least = 7.0f;
    RANGE range = {7, 7};
    answered("collection", SLOT(layout, 30, SETOBJECT)(layout, NULL, range_of(0, 3)));
    answered("family", SLOT(layout, 31, SETNAME)(layout, OTHER, range_of(1, 4)));
    answered("weight", SLOT(layout, 32, SETWORD)(layout, 400, range_of(2, 4)));
    answered("bad weight", SLOT(layout, 32, SETWORD)(layout, 1000, range_of(2, 4)));
    answered("style", SLOT(layout, 33, SETWORD)(layout, 0, range_of(3, 4)));
    answered("stretch", SLOT(layout, 34, SETWORD)(layout, 5, range_of(4, 4)));
    answered("size", SLOT(layout, 35, SETSIZE)(layout, 20.5f, range_of(5, 4)));
    answered("underline", SLOT(layout, 36, SETWORD)(layout, 1, range_of(6, 4)));
    answered("strikethrough", SLOT(layout, 37, SETWORD)(layout, 1, range_of(7, 4)));
    answered("effect", SLOT(layout, 38, SETOBJECT)(layout, NULL, range_of(0, 2)));
    answered("inline", SLOT(layout, 39, SETOBJECT)(layout, NULL, range_of(0, 2)));
    answered("typography", SLOT(layout, 40, SETOBJECT)(layout, NULL, range_of(0, 2)));
    answered("locale", SLOT(layout, 41, SETNAME)(layout, JAPANESE, range_of(8, 4)));
    answered("gaps", SLOT(layout, 69, SETGAPS)(layout, 1.5f, 2.5f, 0.5f, range_of(9, 4)));
    answered("overflow", SLOT(layout, 32, SETWORD)(layout, 400, range_of(0xFFFFFFFFu, 2)));
    object_at("get collection", layout, 44, 1);
    name_at("get family", layout, 46, 2);
    word_at("get weight", layout, 47, 3);
    word_at("get style", layout, 48, 4);
    word_at("get stretch", layout, 49, 5);
    word_at("get size", layout, 50, 6);
    word_at("get underline", layout, 51, 7);
    word_at("get strikethrough", layout, 52, 8);
    object_at("get effect", layout, 53, 1);
    object_at("get inline", layout, 54, 1);
    object_at("get typography", layout, 55, 1);
    name_at("get locale", layout, 57, 9);
    answered("get gaps", SLOT(layout, 70, GETGAPS)(layout, 10, &leading, &trailing, &least, &range));
    line("  leading", float_bits(leading));
    line("  trailing", float_bits(trailing));
    line("  least", float_bits(least));
    range_line(&range);
}

static void exercise(void *layout) {
    measured(layout);
    styles(layout);
    answered("max width", SLOT(layout, 28, SETFLOATFN)(layout, 60.5f));
    answered("max height", SLOT(layout, 29, SETFLOATFN)(layout, 90.25f));
    answered("bad width", SLOT(layout, 28, SETFLOATFN)(layout, -1.0f));
    line("  width", float_bits(SLOT(layout, 42, GETFLOATFN)(layout)));
    line("  height", float_bits(SLOT(layout, 43, GETFLOATFN)(layout)));
    measured(layout);
    line("release", SLOT(layout, 2, COUNTFN)(layout));
}

static void *made(const char *name, DWORD hr, void *got) {
    answered(name, hr);
    line("  null", got == NULL);
    line("  untouched", got == UNTOUCHED);
    return hr == 0 ? got : NULL;
}

void entry(void) {
    void *format = NULL;
    void *layout = UNTOUCHED;
    void *gdi = UNTOUCHED;
    void *none = UNTOUCHED;
    DWORD hr;
    static const float MATRIX[6] = {1.5f, 0.0f, 0.0f, 1.5f, 0.0f, 0.0f};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("factory", DWriteCreateFactory(0, factory_iid, &factory));
    answered("format", SLOT(factory, 15, CREATEFORMAT)(factory, FAMILY, NULL, 400, 0, 5, 14.0f, LOCALE, &format));
    hr = SLOT(factory, 18, CREATELAYOUT)(factory, TEXT, UNITS, NULL, 200.0f, 100.0f, &none);
    made("no format", hr, none);
    hr = SLOT(factory, 18, CREATELAYOUT)(factory, TEXT, UNITS, format, -1.0f, 100.0f, &none);
    made("negative", hr, none);
    hr = SLOT(factory, 18, CREATELAYOUT)(factory, TEXT, UNITS, format, 200.0f, 100.0f, &layout);
    if (made("layout", hr, layout) != NULL) {
        exercise(layout);
    }
    hr = SLOT(factory, 19, CREATEGDI)(factory, TEXT, UNITS, format, 200.0f, 100.0f, 1.25f, MATRIX, 0, &gdi);
    if (made("gdi compatible", hr, gdi) != NULL) {
        measured(gdi);
        line("release", SLOT(gdi, 2, COUNTFN)(gdi));
    }
    line("format release", SLOT(format, 2, COUNTFN)(format));
    line("factory release", SLOT(factory, 2, COUNTFN)(factory));
    ExitProcess(42);
}
