/*
 * IDWriteFactory::CreateTextFormat と、作った形式の据える方法・読む方法。32 ビットと x64 の両方から呼ぶので、ポインタはポインタの型で、
 * 小数は float で渡す。
 */
#include "answer.h"

typedef DWORD(WINAPI *GETFN)(void *self);
typedef float(WINAPI *GETFLOATFN)(void *self);
typedef DWORD(WINAPI *SETFN)(void *self, DWORD value);
typedef DWORD(WINAPI *SETFLOATFN)(void *self, float value);
typedef DWORD(WINAPI *OUTFN)(void *self, void **got);
typedef DWORD(WINAPI *CREATEFORMAT)(void *self, const unsigned short *family, void *collection, DWORD weight, DWORD style, DWORD stretch, float size, const unsigned short *locale, void **got);
typedef DWORD(WINAPI *SETSPACING)(void *self, DWORD method, float height, float baseline);
typedef DWORD(WINAPI *GETSPACING)(void *self, DWORD *method, float *height, float *baseline);
typedef DWORD(WINAPI *SETTRIMMING)(void *self, const DWORD *options, void *sign);
typedef DWORD(WINAPI *GETTRIMMING)(void *self, DWORD *options, void **sign);
typedef DWORD(WINAPI *NAMEFN)(void *self, unsigned short *name, DWORD size);

IMPORT DWORD WINAPI DWriteCreateFactory(DWORD type, const DWORD *iid, void **factory);

#define SLOT(object, at, type) ((type)(*(void ***)(object))[at])
#define UNTOUCHED ((void *)0xCCCCCCCCu)

static const DWORD factory_iid[4] = {0xB859EE5Au, 0x4B5BD838u, 0xDC1AE8A2u, 0x48DB937Du};
static const unsigned short FAMILY[] = {'A', 'r', 'i', 'a', 'l', 0};
static const unsigned short LOCALE[] = {'e', 'n', '-', 'U', 'S', 0};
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

static void *create(const char *name, const unsigned short *family, float size) {
    void *got = UNTOUCHED;
    DWORD hr;
    SetLastError(MARK);
    hr = SLOT(factory, 15, CREATEFORMAT)(factory, family, NULL, 400, 0, 5, size, LOCALE, &got);
    answered(name, hr);
    line("  null", got == NULL);
    line("  untouched", got == UNTOUCHED);
    return hr == 0 ? got : NULL;
}

/* 単位の並びを一行で。 */
static void name_of(const char *name, void *format, int slot) {
    unsigned short text[16];
    DWORD units[8];
    DWORD i;
    for (i = 0; i < 16; i++) {
        text[i] = 0;
    }
    line(name, SLOT(format, slot - 1, GETFN)(format));
    answered("  copy", SLOT(format, slot, NAMEFN)(format, text, 16));
    for (i = 0; i < 8; i++) {
        units[i] = text[i];
    }
    words("  units", units, 8);
}

static void values(void *format) {
    static const int ENUMS[] = {11, 12, 13, 14, 15};
    DWORD spacing = 7;
    float height = 7.0f;
    float baseline = 7.0f;
    DWORD options[3] = {7, 7, 7};
    void *got = UNTOUCHED;
    DWORD i;
    for (i = 0; i < 5; i++) {
        line("  enum", SLOT(format, ENUMS[i], GETFN)(format));
    }
    line("  tab", float_bits(SLOT(format, 16, GETFLOATFN)(format)));
    line("  weight", SLOT(format, 22, GETFN)(format));
    line("  style", SLOT(format, 23, GETFN)(format));
    line("  stretch", SLOT(format, 24, GETFN)(format));
    line("  size", float_bits(SLOT(format, 25, GETFLOATFN)(format)));
    answered("  trimming", SLOT(format, 17, GETTRIMMING)(format, options, &got));
    words("  options", options, 3);
    line("  sign null", got == NULL);
    answered("  spacing", SLOT(format, 18, GETSPACING)(format, &spacing, &height, &baseline));
    line("  method", spacing);
    line("  height", float_bits(height));
    line("  baseline", float_bits(baseline));
    got = UNTOUCHED;
    answered("  collection", SLOT(format, 19, OUTFN)(format, &got));
    if (got != NULL && got != UNTOUCHED) {
        line("  release", SLOT(got, 2, GETFN)(got) != 0);
    }
    name_of("  family", format, 21);
    name_of("  locale", format, 27);
}

void entry(void) {
    void *format;
    static const DWORD CHARACTER[3] = {1, 0x2E, 1};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    line("factory", DWriteCreateFactory(0, factory_iid, &factory));
    create("zero size", FAMILY, 0.0f);
    create("null family", NULL, 12.0f);
    format = create("arial", FAMILY, 13.5f);
    if (format != NULL) {
        values(format);
        answered("alignment", SLOT(format, 3, SETFN)(format, 2));
        answered("paragraph", SLOT(format, 4, SETFN)(format, 1));
        answered("wrapping", SLOT(format, 5, SETFN)(format, 1));
        answered("reading", SLOT(format, 6, SETFN)(format, 1));
        answered("flow", SLOT(format, 7, SETFN)(format, 2));
        answered("tab stop", SLOT(format, 8, SETFLOATFN)(format, 40.5f));
        answered("trimming", SLOT(format, 9, SETTRIMMING)(format, CHARACTER, NULL));
        answered("line spacing", SLOT(format, 10, SETSPACING)(format, 1, 20.25f, 15.5f));
        answered("bad spacing", SLOT(format, 10, SETSPACING)(format, 1, -1.0f, 15.5f));
        values(format);
        line("release", SLOT(format, 2, GETFN)(format));
    }
    line("factory release", SLOT(factory, 2, GETFN)(factory));
    ExitProcess(42);
}
