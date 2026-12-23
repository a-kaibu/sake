/*
 * 大きさの変換が、源をどの順にどの矩形で読むかの測定。源はゲストの作った 13x19 の gray8 の絵 (二回目は縮めて読む
 * IWICBitmapSourceTransform も持つ)。続けて頼む矩形ごとに、頼んだ矩形・源の読まれた矩形・答えの画素のハッシュを書く。
 */
#include "wic.h"

static const GUID IID_TRANSFORM = {0x3b16811b, 0x6a43, 0x4ec9, {0xb7, 0x13, 0x3d, 0x5a, 0x0c, 0x13, 0xb9, 0x40}};
#define WIDE 13
#define HIGH 19

static void *wic;
static DWORD refs, quiet, able, bits;
static unsigned char pixels[16384];
static int short_form;

static void put_number(DWORD value) {
    char text[12];
    int at = 11;
    text[at] = 0;
    do {
        text[--at] = (char)('0' + value % 10);
        value /= 10;
    } while (value != 0);
    put(text + at);
}

typedef struct {
    const void *const *table;
} FACE;
static FACE source, transform;

static void say(const char *name) {
    if (!quiet) {
        put("    ");
        put(name);
    }
}

static void words(DWORD count, const DWORD *values) {
    DWORD i;
    if (quiet) {
        return;
    }
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(values[i]);
    }
    put("\r\n");
}

static int named(const char *a, const char *b) {
    while (*a != 0 && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static HRESULT WINAPI my_query(void *this, const GUID *iid, void **got) {
    DWORD shown[4];
    (void)this;
    say("query");
    shown[0] = iid->data1;
    shown[1] = able;
    words(1, shown);
    *got = NULL;
    if (same_guid(iid, &IID_UNKNOWN) || same_guid(iid, &IID_SOURCE)) {
        *got = &source;
    } else if (able && same_guid(iid, &IID_TRANSFORM)) {
        *got = &transform;
    } else {
        return (HRESULT)0x80004002;
    }
    refs++;
    return 0;
}

static DWORD WINAPI my_add(void *this) {
    (void)this;
    return ++refs;
}

static DWORD WINAPI my_release(void *this) {
    (void)this;
    return --refs;
}

static HRESULT WINAPI my_size(void *this, UINT *w, UINT *h) {
    (void)this;
    say("size\r\n");
    *w = WIDE;
    *h = HIGH;
    return 0;
}

static HRESULT WINAPI my_format(void *this, GUID *format) {
    int i;
    (void)this;
    say("format\r\n");
    for (i = 0; i < FORMATS; i++) {
        if (formats[i].bits == bits && (bits != 24 || named(formats[i].name, "bgr24")) && (bits != 8 || named(formats[i].name, "gray8"))) {
            *format = formats[i].guid;
            return 0;
        }
    }
    return (HRESULT)0x80004005;
}

static HRESULT WINAPI my_resolution(void *this, DWORD *x, DWORD *y) {
    (void)this;
    say("resolution\r\n");
    x[0] = y[0] = 0;
    x[1] = y[1] = 0x40520000;
    return 0;
}

static HRESULT WINAPI my_palette(void *this, void *palette) {
    (void)this;
    (void)palette;
    say("palette\r\n");
    return (HRESULT)0x88982f45;
}

static void paint(DWORD x, DWORD y, DWORD w, DWORD h, DWORD stride, unsigned char *to) {
    DWORD row, i;
    for (row = 0; row < h; row++) {
        for (i = 0; i < w * bits / 8; i++) {
            to[row * stride + i] = (unsigned char)((x * bits / 8 + i) * 7 + (y + row) * 13);
        }
    }
}

static HRESULT WINAPI my_copy(void *this, const WICRECT *rect, UINT stride, UINT size, unsigned char *to) {
    DWORD shown[7];
    (void)this;
    if (short_form) {
        put(" ");
        put_number((DWORD)rect->x);
        put(",");
        put_number((DWORD)rect->y);
        put(",");
        put_number((DWORD)rect->w);
        put(",");
        put_number((DWORD)rect->h);
        paint((DWORD)rect->x, (DWORD)rect->y, (DWORD)rect->w, (DWORD)rect->h, stride, to);
        return 0;
    }
    say("copy");
    shown[0] = rect != NULL;
    shown[1] = rect == NULL ? 0 : (DWORD)rect->x;
    shown[2] = rect == NULL ? 0 : (DWORD)rect->y;
    shown[3] = rect == NULL ? WIDE : (DWORD)rect->w;
    shown[4] = rect == NULL ? HIGH : (DWORD)rect->h;
    shown[5] = stride;
    shown[6] = size;
    words(7, shown);
    paint(shown[1], shown[2], shown[3], shown[4], stride, to);
    return 0;
}

static HRESULT WINAPI my_transform(void *this, const WICRECT *rect, UINT w, UINT h, const GUID *format, UINT turn, UINT stride, UINT size, unsigned char *to) {
    DWORD shown[9];
    (void)this;
    (void)format;
    if (short_form) {
        put(" t");
        put_number((DWORD)rect->x);
        put(",");
        put_number((DWORD)rect->y);
        put(",");
        put_number((DWORD)rect->w);
        put(",");
        put_number((DWORD)rect->h);
        paint((DWORD)rect->x, (DWORD)rect->y, (DWORD)rect->w, (DWORD)rect->h, stride, to);
        return 0;
    }
    say("transform");
    shown[0] = rect == NULL ? 0 : (DWORD)rect->x;
    shown[1] = rect == NULL ? 0 : (DWORD)rect->y;
    shown[2] = rect == NULL ? FILLED : (DWORD)rect->w;
    shown[3] = rect == NULL ? FILLED : (DWORD)rect->h;
    shown[4] = w;
    shown[5] = h;
    shown[6] = turn;
    shown[7] = stride;
    shown[8] = size;
    words(9, shown);
    paint(shown[0], shown[1], rect == NULL ? w : (DWORD)rect->w, rect == NULL ? h : (DWORD)rect->h, stride, to);
    return 0;
}

static HRESULT WINAPI my_closest_size(void *this, UINT *w, UINT *h) {
    DWORD shown[2];
    UINT by = 8;
    (void)this;
    say("closest size");
    shown[0] = *w;
    shown[1] = *h;
    words(2, shown);
    while (by > 1 && ((WIDE + by - 1) / by < *w || (HIGH + by - 1) / by < *h)) {
        by /= 2;
    }
    *w = (WIDE + by - 1) / by;
    *h = (HIGH + by - 1) / by;
    return 0;
}

static HRESULT WINAPI my_closest_format(void *this, GUID *format) {
    (void)this;
    say("closest format\r\n");
    quiet++;
    my_format(this, format);
    quiet--;
    return 0;
}

static HRESULT WINAPI my_supports(void *this, UINT turn, int *yes) {
    (void)this;
    say("supports");
    words(1, (const DWORD *)&turn);
    *yes = turn == 0;
    return 0;
}

static const void *const source_table[] = {my_query, my_add, my_release, my_size, my_format, my_resolution, my_palette, my_copy};
static const void *const transform_table[] = {my_query, my_add, my_release, my_transform, my_closest_size, my_closest_format, my_supports};

static DWORD seed = 1;

static DWORD below(DWORD top) {
    seed = seed * 1103515245u + 12345u;
    return (seed >> 16) % top;
}

void entry(void) {
    static const DWORD sizes[][2] = {{13, 19}, {13, 10}, {7, 19}, {7, 10}, {6, 4}, {5, 7}, {4, 5}, {4, 11}, {3, 6}, {2, 8}, {2, 3}, {1, 3}, {1, 1}, {20, 14}, {9, 30}, {26, 38}, {3, 1}, {13, 5}};
    DWORD i, mode, k;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    transform.table = transform_table;
    wic = factory();
    bits = 8;
    quiet = 1;
    for (able = 0; able < 2; able++) {
        for (mode = 0; mode < 5; mode++) {
            for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
                void *made = NULL;
                DWORD w = sizes[i][0], h = sizes[i][1];
                WICRECT rect = {0, 0, 0, 0};
                refs = 1;
                put("scaler ");
                put_number(able);
                put(" ");
                put_number(mode);
                put(" ");
                put_number(w);
                put(",");
                put_number(h);
                put("\r\n");
                CALL1(wic, NEW_SCALER, &made);
                CALL4(made, INITIALIZE, &source, w, h, mode);
                for (k = 0; k < 22; k++) {
                    if (k == 0 || k == 1 || k == 11) {
                        rect.x = rect.y = 0;
                        rect.w = (int)w;
                        rect.h = (int)h;
                    } else if (k % 5 == 4) {
                        /* 前と同じ矩形。 */
                    } else {
                        rect.x = k & 1 ? 0 : (int)below(w);
                        rect.y = (int)below(h);
                        rect.w = k & 1 ? (int)w : 1 + (int)below(w - (DWORD)rect.x);
                        rect.h = k % 3 ? 1 : 1 + (int)below(h - (DWORD)rect.y);
                    }
                    put(" ");
                    put_number((DWORD)rect.x);
                    put(",");
                    put_number((DWORD)rect.y);
                    put(",");
                    put_number((DWORD)rect.w);
                    put(",");
                    put_number((DWORD)rect.h);
                    put(":");
                    short_form = 1;
                    fill(pixels, 0xcc, 256u * (DWORD)rect.h);
                    CALL4(made, COPY_PIXELS, &rect, 256, 256u * (DWORD)rect.h, pixels);
                    short_form = 0;
                    if (!able && mode == 3 && rect.x > 0 && (DWORD)(rect.x + rect.w) == w && WIDE > 5 * w) {
                        /* Windows の面積の平均は、ここで書いていない置き場を読み、答えが実行ごとに違う。 */
                        put(" unsettled");
                    } else {
                        DWORD hash = 2166136261u, j;
                        for (j = 0; j < 256u * (DWORD)rect.h; j++) {
                            hash = (hash ^ pixels[j]) * 16777619u;
                        }
                        put(" ");
                        put_hex(hash);
                    }
                    put("\r\n");
                }
                RELEASE(made);
            }
        }
    }
    RELEASE(wic);
    ExitProcess(42);
}
