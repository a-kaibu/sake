/*
 * ビデオメモリの面の間の転送の、キーの読み方と、同じ面の中の重なる転送。
 *
 * 転送元が A4R4G4B4 か 8 ビットの色表の、キー付きの転送は測らない: 808 の表示装置 (RTX 2080 Ti) が障害を起こして止まり、面が失われる。
 */
#include "ddmake.h"

typedef HRESULT(WINAPI *BLT)(void *self, DWORD *to, void *source, DWORD *from, DWORD flags, DWORD *fx);
typedef HRESULT(WINAPI *LOCK)(void *self, DWORD *rect, DWORD *desc, DWORD flags, HANDLE event);

struct form {
    const char *name;
    DWORD format[7];
};

#define TARGET_COUNT 7
static const struct form TARGETS[TARGET_COUNT] = {
    {"rgb565", {0x40, 0, 16, 0xf800, 0x7e0, 0x1f, 0}},
    {"rgb555", {0x40, 0, 16, 0x7c00, 0x3e0, 0x1f, 0}},
    {"a1rgb5", {0x41, 0, 16, 0x7c00, 0x3e0, 0x1f, 0x8000}},
    {"rgb32", {0x40, 0, 32, 0xff0000, 0xff00, 0xff, 0}},
    {"argb32", {0x41, 0, 32, 0xff0000, 0xff00, 0xff, 0xff000000}},
    {"a4rgb4", {0x41, 0, 16, 0xf00, 0xf0, 0xf, 0xf000}},
    {"pal8", {0x60, 0, 8, 0, 0, 0, 0}},
};

static DWORD got[31];

static BYTE *open_pixels(void *surface) {
    DWORD i;
    for (i = 0; i < 31; i++) {
        got[i] = 0;
    }
    got[0] = 0x7c;
    if (((LOCK)SLOT(surface, 25))(surface, NULL, got, 1, NULL) != 0) {
        /* 面が失われた。後の測定は表示装置に触れるので、ここで終える。 */
        put(" unlocked\r\n");
        ExitProcess(1);
    }
    return (BYTE *)got[9];
}

static void close_pixels(void *surface) {
    ((CALL2)SLOT(surface, 32))(surface, NULL);
}

static void *made(const struct form *form, DWORD caps, DWORD width, DWORD height) {
    struct wanted wanted = {HAS_CAPS | HAS_SIZE | HAS_FORMAT, 0, 0, 0, {caps, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0}};
    void *surface;
    DWORD i;
    wanted.width = width;
    wanted.height = height;
    for (i = 0; i < 7; i++) {
        wanted.format[i] = form->format[i];
    }
    if (make(0, &wanted, &surface) != 0) {
        return NULL;
    }
    return surface;
}

static void store(BYTE *at, DWORD bytes, DWORD value) {
    if (bytes == 4) {
        *(DWORD *)at = value;
    } else if (bytes == 2) {
        *(WORD *)at = (WORD)value;
    } else {
        *at = (BYTE)value;
    }
}

static DWORD load(const BYTE *at, DWORD bytes) {
    return bytes == 4 ? *(const DWORD *)at : bytes == 2 ? *(const WORD *)at : *at;
}

/* 二桁の 16 進。 */
static void digits(DWORD value) {
    char text[3] = {0, 0, 0};
    text[0] = "0123456789abcdef"[value >> 4 & 15];
    text[1] = "0123456789abcdef"[value & 15];
    put(text);
}

/* 形式の `channel` 番目の色のマスクと、その一番下のビット。 */
static DWORD low_bit(DWORD mask) {
    return mask & (0u - mask);
}

/*
 * 色 `channel` だけのキーを `as` の形式の全ての値にし、転送元の色 `channel` だけの全ての値のうち透けたものを書く。
 * 透けたものが無いキーは書かない。
 */
static void keyed(const struct form *from, const struct form *to, const struct form *as, DWORD channel) {
    DWORD in = from->format[2] / 8;
    DWORD bytes = to->format[2] / 8;
    DWORD mask = from->format[3 + channel];
    DWORD unit = low_bit(mask);
    DWORD count = mask / unit + 1;
    DWORD key_mask = as->format[3 + channel];
    DWORD key_unit = low_bit(key_mask);
    DWORD ends[8] = {0, 0, 0, 1, 0, 0, 0, 1};
    void *source = made(from, PLAIN | VIDEO, 256, 1);
    void *target = made(to, PLAIN | VIDEO, 256, 1);
    DWORD key;
    BYTE *pixels;
    DWORD i;
    put(from->name);
    put(" ");
    put(to->name);
    word("channel", channel);
    pixels = open_pixels(source);
    for (i = 0; i < count; i++) {
        store(pixels + i * in, in, i * unit | from->format[6]);
    }
    close_pixels(source);
    ends[2] = ends[6] = count;
    for (key = 0; key <= key_mask / key_unit; key++) {
        DWORD keys[2];
        DWORD first = 1;
        HRESULT hr;
        pixels = open_pixels(target);
        for (i = 0; i < count; i++) {
            store(pixels + i * bytes, bytes, 0x12481248u);
        }
        close_pixels(target);
        keys[0] = keys[1] = key * key_unit;
        ((CALL3)SLOT(source, 29))(source, (void *)8, keys);
        hr = ((BLT)SLOT(target, 5))(target, ends, source, ends + 4, 0x1008000, NULL);
        if (hr != 0) {
            word("hr", (DWORD)hr);
        }
        pixels = open_pixels(target);
        for (i = 0; i < count; i++) {
            if (load(pixels + i * bytes, bytes) == (bytes == 4 ? 0x12481248u : 0x1248u)) {
                if (first != 0) {
                    put(" ");
                    digits(key);
                    put(":");
                } else {
                    put(",");
                }
                first = 0;
                digits(i);
            }
        }
        close_pixels(target);
    }
    put("\r\n");
    release(target);
    release(source);
}

/* 32×6 の面の中の重なる転送。画素は番号で、行 1 から 4 を書く。 */
static void overlapped(const struct form *form) {
    static const DWORD MOVES[][8] = {
        {9, 1, 25, 5, 8, 1, 24, 5},
        {10, 1, 26, 5, 8, 1, 24, 5},
        {11, 1, 27, 5, 8, 1, 24, 5},
        {13, 1, 29, 5, 8, 1, 24, 5},
        {7, 1, 23, 5, 8, 1, 24, 5},
        {5, 1, 21, 5, 8, 1, 24, 5},
        {8, 2, 24, 6, 8, 1, 24, 5},
        {8, 0, 24, 4, 8, 1, 24, 5},
        {9, 2, 25, 6, 8, 1, 24, 5},
        {4, 0, 28, 6, 8, 1, 20, 4},
        {8, 1, 20, 4, 4, 0, 28, 6},
    };
    DWORD bytes = form->format[2] / 8;
    void *surface = made(form, PLAIN | VIDEO, 32, 6);
    DWORD i;
    DWORD x;
    DWORD y;
    for (i = 0; i < sizeof MOVES / sizeof MOVES[0]; i++) {
        DWORD ends[8];
        HRESULT hr;
        BYTE *pixels = open_pixels(surface);
        for (x = 0; x < 8; x++) {
            ends[x] = MOVES[i][x];
        }
        for (y = 0; y < 6; y++) {
            for (x = 0; x < 32; x++) {
                store(pixels + y * got[4] + x * bytes, bytes, y * 32 + x);
            }
        }
        close_pixels(surface);
        hr = ((BLT)SLOT(surface, 5))(surface, ends, surface, ends + 4, 0x1000000, NULL);
        put(form->name);
        word("move", i);
        word("hr", (DWORD)hr);
        pixels = open_pixels(surface);
        for (y = 0; y < 6; y++) {
            put(" ");
            for (x = 0; x < 32; x++) {
                DWORD value = load(pixels + y * got[4] + x * bytes, bytes);
                digits(value);
            }
        }
        close_pixels(surface);
        put("\r\n");
    }
    release(surface);
}

void entry(void) {
    DWORD k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddkeyed: start\r\n");
    open_all(EX);
    for (k = 0; k < 3; k++) {
        keyed(&TARGETS[0], &TARGETS[3], &TARGETS[3], k);
        keyed(&TARGETS[1], &TARGETS[3], &TARGETS[3], k);
        keyed(&TARGETS[2], &TARGETS[4], &TARGETS[3], k);
        keyed(&TARGETS[3], &TARGETS[0], &TARGETS[0], k);
        keyed(&TARGETS[4], &TARGETS[2], &TARGETS[0], k);
        keyed(&TARGETS[1], &TARGETS[1], &TARGETS[0], k);
        keyed(&TARGETS[2], &TARGETS[0], &TARGETS[0], k);
        keyed(&TARGETS[0], &TARGETS[1], &TARGETS[0], k);
    }
    overlapped(&TARGETS[6]);
    overlapped(&TARGETS[0]);
    overlapped(&TARGETS[3]);
    end_all();
    put("ddkeyed: exit\r\n");
    ExitProcess(42);
}
