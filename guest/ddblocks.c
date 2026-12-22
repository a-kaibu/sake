/*
 * 画素ごとに番地の無い形式 (4 ビット以下・YUV・DXT) と、色でない形式の面の、Lock・Blt・BltFast・塗り・GetDC と、深度の塗り。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *BLT)(void *self, DWORD *to, void *source, DWORD *from, DWORD flags, DWORD *fx);
typedef HRESULT(WINAPI *FAST)(void *self, DWORD x, DWORD y, void *source, DWORD *from, DWORD flags);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD *rect, DWORD *desc, DWORD flags, HANDLE event);

struct form {
    const char *name;
    DWORD format[7];
    DWORD bytes;
};

/* 形式と、16×8 の面の全体のバイト数。 */
static const struct form FORMS[] = {
    {"dxt1", {0x4, 0x31545844, 0, 0, 0, 0, 0}, 64},
    {"dxt2", {0x4, 0x32545844, 0, 0, 0, 0, 0}, 128},
    {"dxt3", {0x4, 0x33545844, 0, 0, 0, 0, 0}, 128},
    {"dxt5", {0x4, 0x35545844, 0, 0, 0, 0, 0}, 128},
    {"yuy2", {0x4, 0x32595559, 0, 0, 0, 0, 0}, 256},
    {"uyvy", {0x4, 0x59565955, 0, 0, 0, 0, 0}, 256},
    {"pal4", {0x48, 0, 4, 0, 0, 0, 0}, 64},
    {"pal2", {0x1040, 0, 2, 0, 0, 0, 0}, 32},
    {"pal1", {0x840, 0, 1, 0, 0, 0, 0}, 16},
    {"a8", {0x2, 0, 8, 0, 0, 0, 0}, 128},
    {"l8", {0x20000, 0, 8, 0xff, 0, 0, 0}, 128},
    {"a8l8", {0x20001, 0, 16, 0xff, 0, 0, 0xff00}, 256},
    {"v8u8", {0x80000, 0, 16, 0xff, 0xff00, 0, 0}, 256},
    {"a1rgb5", {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000}, 256},
    {"a4rgb4", {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000}, 256},
    {"r3g3b2", {0x40, 0, 8, 0xe0, 0x1c, 0x3, 0}, 128},
    {"rgb24", {0x40, 0, 24, 0xff0000, 0xff00, 0xff, 0}, 384},
    {"a8p8", {0x61, 0, 16, 0, 0, 0, 0xff00}, 256},
    {"a8rgb332", {0x41, 0, 16, 0xe0, 0x1c, 0x3, 0xff00}, 256},
    {"a4l4", {0x20001, 0, 8, 0xf, 0, 0, 0xf0}, 128},
    {"v5u5l6", {0xc0000, 0, 16, 0x1f, 0x3e0, 0xfc00, 0}, 256},
    {"v8u8l8", {0xc0000, 0, 32, 0xff, 0xff00, 0xff0000, 0}, 512},
    {"rgb444", {0x40, 0, 16, 0xf00, 0xf0, 0xf, 0}, 256},
    {"bgr24", {0x40, 0, 24, 0xff, 0xff00, 0xff0000, 0}, 384},
    {"bgr32", {0x40, 0, 32, 0xff, 0xff00, 0xff0000, 0}, 512},
    {"abgr32", {0x41, 0, 32, 0xff, 0xff00, 0xff0000, 0xff000000}, 512},
    {"premul", {0x8041, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}, 512},
    {"pal8", {0x60, 0, 8, 0, 0, 0, 0}, 128},
    {"argb32", {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}, 512},
    {"rgb555", {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0}, 256},
    {"rgb565", {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}, 256},
    {"rgb32", {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}, 512},
};
#define FORM_COUNT (sizeof FORMS / sizeof FORMS[0])

static DWORD got[31];

static HRESULT lock(void *surface) {
    DWORD i;
    for (i = 0; i < 31; i++) {
        got[i] = 0;
    }
    got[0] = 0x7c;
    return ((LOCK)SLOT(surface, 25))(surface, NULL, got, 1, NULL);
}

static DWORD unlock(void *surface) {
    return (DWORD)((CALL2)SLOT(surface, 32))(surface, NULL);
}

/* 行ごとに、面の行の幅のうち中身のある分だけを触る。 */
static DWORD rows_of(const struct form *form) {
    return (form->format[0] & 4) != 0 && (form->format[1] & 0xffffff) == 0x545844 ? 2 : 8;
}

static void fill(void *surface, const struct form *form, DWORD seed) {
    DWORD rows = rows_of(form);
    DWORD width = form->bytes / rows;
    DWORD pitch;
    DWORD y;
    DWORD x;
    if (lock(surface) != 0) {
        return;
    }
    pitch = (got[1] & 0x80000) != 0 ? width : got[4];
    for (y = 0; y < rows; y++) {
        for (x = 0; x < width; x++) {
            ((BYTE *)got[9])[y * pitch + x] = (BYTE)(seed + 7 * x + 31 * y + x * y);
        }
    }
    unlock(surface);
}

static void digest(void *surface, const struct form *form) {
    DWORD rows = rows_of(form);
    DWORD width = form->bytes / rows;
    DWORD sum = 0x811c9dc5u;
    DWORD pitch;
    DWORD y;
    DWORD x;
    HRESULT hr = lock(surface);
    word("lock", (DWORD)hr);
    if (hr != 0) {
        return;
    }
    pitch = (got[1] & 0x80000) != 0 ? width : got[4];
    for (y = 0; y < rows; y++) {
        for (x = 0; x < width; x++) {
            sum = (sum ^ ((BYTE *)got[9])[y * pitch + x]) * 0x01000193u;
        }
    }
    word("sum", sum);
    unlock(surface);
}

static HRESULT made(const struct form *form, DWORD caps, void **surface) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 16, 8, 0, {0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    DWORD i;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = form->format[i];
    }
    wanted.caps[0] = caps;
    return make(0, &wanted, surface);
}

static void one(const struct form *form, DWORD caps) {
    static const DWORD PARTS[][8] = {
        {0, 0, 16, 8, 0, 0, 16, 8},
        {0, 0, 8, 4, 8, 4, 16, 8},
        {4, 4, 8, 8, 0, 0, 4, 4},
        {2, 2, 6, 6, 1, 1, 5, 5},
        {1, 1, 4, 4, 2, 2, 5, 5},
        {0, 0, 16, 8, 0, 0, 8, 4},
        {0, 0, 8, 4, 0, 0, 16, 8},
    };
    static const DWORD FILLS[][4] = {{0, 0, 16, 8}, {4, 4, 8, 8}, {1, 1, 6, 6}};
    void *to;
    void *from;
    DWORD fx[25];
    DWORD i;
    DWORD k;
    HANDLE dc = NULL;
    HRESULT hr = made(form, caps, &to);
    put(form->name);
    word("caps", caps);
    word("make", (DWORD)hr);
    put("\r\n");
    if (hr != 0) {
        return;
    }
    made(form, caps, &from);
    fill(to, form, 3);
    put("  lock");
    digest(to, form);
    word("flags", got[1]);
    word("pitch", got[4]);
    put("\r\n");
    for (i = 0; i < sizeof PARTS / sizeof PARTS[0]; i++) {
        DWORD rects[8];
        for (k = 0; k < 8; k++) {
            rects[k] = PARTS[i][k];
        }
        fill(to, form, 3);
        fill(from, form, 101);
        put("  blt");
        word("part", i);
        word("hr", (DWORD)((BLT)SLOT(to, 5))(to, rects, from, rects + 4, 0x1000000, NULL));
        digest(to, form);
        fill(to, form, 3);
        word("fast", (DWORD)((FAST)SLOT(to, 7))(to, rects[0], rects[1], from, rects + 4, 0x10));
        digest(to, form);
        put("\r\n");
    }
    for (i = 0; i < sizeof FILLS / sizeof FILLS[0]; i++) {
        DWORD rect[4];
        for (k = 0; k < 4; k++) {
            rect[k] = FILLS[i][k];
        }
        for (k = 0; k < 25; k++) {
            fx[k] = 0;
        }
        fx[0] = 100;
        fx[20] = 0x12345678;
        fill(to, form, 3);
        put("  fill");
        word("part", i);
        word("hr", (DWORD)((BLT)SLOT(to, 5))(to, rect, NULL, NULL, 0x1000400, fx));
        digest(to, form);
        put("\r\n");
    }
    hr = ((CALL2)SLOT(to, 17))(to, &dc);
    put("  getdc");
    word("hr", (DWORD)hr);
    if (hr == 0) {
        word("release", (DWORD)((CALL2)SLOT(to, 26))(to, dc));
    }
    put("\r\n");
    release(from);
    release(to);
}

/* 形式の違う面の間の転送。 */
static void across(DWORD caps, DWORD plain) {
    static const struct form *const PLAINS[] = {&FORMS[FORM_COUNT - 5], &FORMS[FORM_COUNT - 4], &FORMS[FORM_COUNT - 3], &FORMS[FORM_COUNT - 2], &FORMS[FORM_COUNT - 1]};
    DWORD i;
    DWORD k;
    for (i = 0; i < FORM_COUNT; i++) {
        void *odd;
        if (made(&FORMS[i], caps, &odd) != 0) {
            continue;
        }
        for (k = 0; k < 5; k++) {
            void *usual;
            if (made(PLAINS[k], plain, &usual) != 0) {
                continue;
            }
            put(FORMS[i].name);
            put(" ");
            put(PLAINS[k]->name);
            word("caps", caps);
            word("plain", plain);
            fill(odd, &FORMS[i], 3);
            fill(usual, PLAINS[k], 101);
            word("in", (DWORD)((BLT)SLOT(odd, 5))(odd, NULL, usual, NULL, 0x1000000, NULL));
            digest(odd, &FORMS[i]);
            fill(odd, &FORMS[i], 3);
            word("out", (DWORD)((BLT)SLOT(usual, 5))(usual, NULL, odd, NULL, 0x1000000, NULL));
            digest(usual, PLAINS[k]);
            put("\r\n");
            release(usual);
        }
        release(odd);
    }
}

/* 深度の面の塗りと、転送元のある塗り。 */
static void depth(DWORD place) {
    static const struct form Z16 = {"z16", {0x400, 0, 16, 0, 0xffff, 0, 0}, 256};
    static const DWORD FLAGS[] = {0x2000000, 0x2000400, 0x400, 0x2000200, 0};
    void *to;
    void *from;
    void *color;
    DWORD i;
    DWORD k;
    DWORD fx[25];
    if (made(&Z16, ZBUFFER | place, &to) != 0 || made(&Z16, ZBUFFER | place, &from) != 0 || made(&FORMS[FORM_COUNT - 2], PLAIN | place, &color) != 0) {
        put("no depth\r\n");
        return;
    }
    for (i = 0; i < sizeof FLAGS / sizeof FLAGS[0]; i++) {
        void *sources[3];
        DWORD which;
        sources[0] = NULL;
        sources[1] = from;
        sources[2] = color;
        for (which = 0; which < 3; which++) {
            for (k = 0; k < 25; k++) {
                fx[k] = 0;
            }
            fx[0] = 100;
            fx[20] = 0x12345678;
            fill(to, &Z16, 3);
            fill(from, &Z16, 101);
            put("depth");
            word("place", place);
            word("flags", FLAGS[i]);
            word("source", which);
            word("hr", (DWORD)((BLT)SLOT(to, 5))(to, NULL, sources[which], NULL, 0x1000000 | FLAGS[i], fx));
            digest(to, &Z16);
            word("back", (DWORD)((BLT)SLOT(color, 5))(color, NULL, sources[which], NULL, 0x1000000 | FLAGS[i], fx));
            put("\r\n");
        }
    }
    release(color);
    release(from);
    release(to);
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddblocks: start\r\n");
    open_all(EX);
    for (i = 0; i < FORM_COUNT; i++) {
        one(&FORMS[i], TEXTURE | SYSTEM);
        one(&FORMS[i], PLAIN | SYSTEM);
        one(&FORMS[i], PLAIN | VIDEO);
    }
    across(TEXTURE | SYSTEM, PLAIN | SYSTEM);
    across(PLAIN | VIDEO, PLAIN | VIDEO);
    depth(SYSTEM);
    depth(VIDEO);
    end_all();
    put("ddblocks: exit\r\n");
    ExitProcess(42);
}
