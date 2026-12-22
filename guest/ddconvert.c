/*
 * ビデオメモリの色の形式の違う面の間の、同じ大きさの Blt が画素をどう直すか。
 *
 * 転送元の画素は、四つの欄のどれも番号の上のビットにしたもの (gray) と、欄ごとに別の番号にしたもの (mixed)。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *BLT)(void *self, DWORD *to, void *source, DWORD *from, DWORD flags, DWORD *fx);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD *rect, DWORD *desc, DWORD flags, HANDLE event);

struct form {
    const char *name;
    DWORD format[7];
    /* 赤・緑・青・α の欄の幅と位置。 */
    BYTE width[4];
    BYTE shift[4];
};

static const struct form FORMS[] = {
    {"rgb555", {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0}, {5, 5, 5, 0}, {10, 5, 0, 0}},
    {"rgb565", {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}, {5, 6, 5, 0}, {11, 5, 0, 0}},
    {"a1rgb5", {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000}, {5, 5, 5, 1}, {10, 5, 0, 15}},
    {"a4rgb4", {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000}, {4, 4, 4, 4}, {8, 4, 0, 12}},
    {"rgb32", {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}, {8, 8, 8, 0}, {16, 8, 0, 0}},
    {"argb32", {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}, {8, 8, 8, 8}, {16, 8, 0, 24}},
};
#define FORM_COUNT (sizeof FORMS / sizeof FORMS[0])

static DWORD got[31];

static DWORD pixel(const struct form *form, DWORD at, DWORD mixed) {
    DWORD value = 0;
    DWORD i;
    for (i = 0; i < 4; i++) {
        DWORD level = mixed != 0 ? (at * (2 * i + 3) + 40 * i) & 0xff : at;
        value |= (level >> (8 - form->width[i])) << form->shift[i];
    }
    return value;
}

static void *open_pixels(void *surface) {
    DWORD i;
    for (i = 0; i < 31; i++) {
        got[i] = 0;
    }
    got[0] = 0x7c;
    if (((LOCK)SLOT(surface, 25))(surface, NULL, got, 1, NULL) != 0) {
        return NULL;
    }
    return (void *)got[9];
}

static DWORD load(const struct form *form, void *pixels, DWORD at) {
    return form->format[2] == 16 ? ((WORD *)pixels)[at] : ((DWORD *)pixels)[at];
}

static void pair(const struct form *from, const struct form *to, DWORD mixed) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 256, 1, 0, {PLAIN | VIDEO, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *source;
    void *target;
    void *pixels;
    DWORD i;
    HRESULT hr;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = from->format[i];
    }
    make(0, &wanted, &source);
    for (i = 0; i < 7; i++) {
        wanted.format[i] = to->format[i];
    }
    make(0, &wanted, &target);
    pixels = open_pixels(source);
    for (i = 0; i < 256; i++) {
        DWORD value = pixel(from, i, mixed);
        if (from->format[2] == 16) {
            ((WORD *)pixels)[i] = (WORD)(value | (from->width[3] == 0 && from->width[1] == 5 ? 0x8000u : 0));
        } else {
            /* X の欄には 0 でない値を入れる。 */
            ((DWORD *)pixels)[i] = value | (from->width[3] == 0 ? 0x5a000000u : 0);
        }
    }
    ((CALL2)SLOT(source, 32))(source, NULL);
    hr = ((BLT)SLOT(target, 5))(target, NULL, source, NULL, 0x1000000, NULL);
    put(from->name);
    put(" ");
    put(to->name);
    word("mixed", mixed);
    word("hr", (DWORD)hr);
    put("\r\n");
    pixels = open_pixels(target);
    /* 断られた転送の転送先は、作ったときに決まらない中身のまま。 */
    for (i = 0; i < (hr == 0 ? 256u : 0u); i++) {
        put(" ");
        put_hex(load(to, pixels, i));
        if (i % 16 == 15) {
            put("\r\n");
        }
    }
    ((CALL2)SLOT(target, 32))(target, NULL);
    release(target);
    release(source);
}

void entry(void) {
    DWORD from;
    DWORD to;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddconvert: start\r\n");
    open_all(EX);
    for (from = 0; from < FORM_COUNT; from++) {
        for (to = 0; to < FORM_COUNT; to++) {
            pair(&FORMS[from], &FORMS[to], 0);
            pair(&FORMS[from], &FORMS[to], 1);
        }
    }
    end_all();
    put("ddconvert: exit\r\n");
    ExitProcess(42);
}
