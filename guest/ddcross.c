/*
 * 置き場所と形式の違う面の間の、同じ大きさ・拡大・縮小・キー付きの Blt と BltFast。
 *
 * 転送元が A4R4G4B4 か 8 ビットの色表の、キー付きの転送は測らない: 808 の表示装置 (RTX 2080 Ti) が障害を起こして止まり、面が失われる。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *BLT)(void *self, DWORD *to, void *source, DWORD *from, DWORD flags, DWORD *fx);
typedef HRESULT(WINAPI *FAST)(void *self, DWORD x, DWORD y, void *source, DWORD *from, DWORD flags);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD *rect, DWORD *desc, DWORD flags, HANDLE event);
typedef HRESULT(WINAPI *PALETTE_MAKER)(void *self, DWORD flags, void *entries, void **made, void *outer);

struct form {
    const char *name;
    DWORD format[7];
};

static const struct form FORMS[] = {
    {"rgb555", {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0}},
    {"rgb565", {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
    {"a1rgb5", {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000}},
    {"a4rgb4", {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000}},
    {"rgb32", {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}},
    {"argb32", {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}},
    {"pal8", {0x60, 0, 8, 0, 0, 0, 0}},
};
#define FORM_COUNT (sizeof FORMS / sizeof FORMS[0])

static const DWORD PLACES[][2] = {{VIDEO, VIDEO}, {SYSTEM, VIDEO}, {VIDEO, SYSTEM}};
static const char *const MODES[] = {"same", "grow", "shrink", "key", "fast", "fastkey", "mirror"};

static DWORD got[31];

static BYTE *open_pixels(void *surface) {
    DWORD i;
    for (i = 0; i < 31; i++) {
        got[i] = 0;
    }
    got[0] = 0x7c;
    return ((LOCK)SLOT(surface, 25))(surface, NULL, got, 1, NULL) == 0 ? (BYTE *)got[9] : NULL;
}

static void close_pixels(void *surface) {
    ((CALL2)SLOT(surface, 32))(surface, NULL);
}

static DWORD pixel(DWORD bytes, DWORD x, DWORD y, DWORD seed) {
    DWORD value = ((x * 5 + y * 3 + seed) % 11) * 0x173b5d79u + seed * 0x01010101u;
    return bytes == 4 ? value : bytes == 2 ? value & 0xffff : value & 0xff;
}

static void fill(void *surface, DWORD bytes, DWORD seed) {
    BYTE *pixels = open_pixels(surface);
    DWORD x;
    DWORD y;
    DWORD i;
    if (pixels == NULL) {
        return;
    }
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 16; x++) {
            DWORD value = pixel(bytes, x, y, seed);
            for (i = 0; i < bytes; i++) {
                pixels[y * got[4] + x * bytes + i] = (BYTE)(value >> (8 * i));
            }
        }
    }
    close_pixels(surface);
}

static void digest(void *surface, DWORD bytes) {
    BYTE *pixels = open_pixels(surface);
    DWORD sum = 0x811c9dc5u;
    DWORD x;
    DWORD y;
    DWORD i;
    if (pixels == NULL) {
        /* 面が失われた。後の測定は表示装置に触れるので、ここで終える。 */
        put(" unlocked\r\n");
        ExitProcess(1);
    }
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 16 * bytes; x++) {
            sum = (sum ^ pixels[y * got[4] + x]) * 0x01000193u;
        }
    }
    word("sum", sum);
    for (x = 0; x < 3; x++) {
        DWORD value = 0;
        for (i = 0; i < bytes; i++) {
            value |= (DWORD)pixels[x * bytes + i] << (8 * i);
        }
        put(" ");
        put_hex(value);
    }
    close_pixels(surface);
}

static HRESULT made(const struct form *form, DWORD place, void **surface) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 8, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD i;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = form->format[i];
    }
    wanted.caps[0] = PLAIN | place;
    return make(0, &wanted, surface);
}

static void pair(DWORD place, const struct form *from, const struct form *to, void *palette) {
    static const DWORD RECTS[][8] = {
        {0, 0, 16, 8, 0, 0, 16, 8},
        {0, 0, 16, 8, 1, 1, 8, 5},
        {1, 1, 8, 5, 0, 0, 16, 8},
        {0, 0, 16, 8, 0, 0, 16, 8},
        {2, 1, 10, 6, 3, 2, 11, 7},
        {2, 1, 10, 6, 3, 2, 11, 7},
        {0, 0, 16, 8, 0, 0, 16, 8},
    };
    DWORD out_bytes = to->format[2] / 8;
    DWORD in_bytes = from->format[2] / 8;
    void *target;
    void *source;
    DWORD mode;
    DWORD i;
    DWORD key[2];
    if (made(from, PLACES[place][0], &source) != 0 || made(to, PLACES[place][1], &target) != 0) {
        put("unmade\r\n");
        ExitProcess(1);
    }
    if (palette != NULL) {
        ((CALL2)SLOT(source, 31))(source, palette);
    }
    key[0] = key[1] = pixel(in_bytes, 1, 0, 101);
    ((CALL3)SLOT(source, 29))(source, (void *)8, key);
    for (mode = 0; mode < sizeof MODES / sizeof MODES[0]; mode++) {
        DWORD rects[8];
        DWORD fx[25];
        HRESULT hr;
        if ((mode == 3 || mode == 5) && (from->format[2] == 8 || from->format[6] == 0xf000)) {
            continue;
        }
        for (i = 0; i < 25; i++) {
            fx[i] = 0;
        }
        fx[0] = 100;
        fx[1] = 2;
        for (i = 0; i < 8; i++) {
            rects[i] = RECTS[mode][i];
        }
        fill(source, in_bytes, 101);
        fill(target, out_bytes, 3);
        if (mode == 4 || mode == 5) {
            hr = ((FAST)SLOT(target, 7))(target, rects[0], rects[1], source, rects + 4, mode == 5 ? 0x11 : 0x10);
        } else {
            hr = ((BLT)SLOT(target, 5))(target, rects, source, rects + 4, 0x1000000 | (mode == 3 ? 0x8000 : mode == 6 ? 0x800 : 0), fx);
        }
        put(palette == NULL ? "" : "palette ");
        put(from->name);
        put(" ");
        put(to->name);
        word("place", place);
        put(" ");
        put(MODES[mode]);
        word("hr", (DWORD)hr);
        digest(target, out_bytes);
        put("\r\n");
    }
    release(target);
    release(source);
}

void entry(void) {
    static BYTE entries[1024];
    void *palette = NULL;
    DWORD place;
    DWORD from;
    DWORD to;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddcross: start\r\n");
    open_all(EX);
    for (i = 0; i < 1024; i++) {
        entries[i] = (BYTE)(i * 37 + i / 4 * 11);
    }
    line("palette", (DWORD)((PALETTE_MAKER)SLOT(dd[0], 5))(dd[0], 0x44, entries, &palette, NULL));
    for (place = 0; place < 3; place++) {
        for (from = 0; from < FORM_COUNT; from++) {
            for (to = 0; to < FORM_COUNT; to++) {
                pair(place, &FORMS[from], &FORMS[to], NULL);
            }
        }
        for (to = 0; to < FORM_COUNT; to++) {
            pair(place, &FORMS[FORM_COUNT - 1], &FORMS[to], palette);
        }
    }
    release(palette);
    end_all();
    put("ddcross: exit\r\n");
    ExitProcess(42);
}
