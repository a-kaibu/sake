/*
 * WIC の物が、ゲストの作った源 (IWICBitmapSource) をいつどう呼ぶかの測定。源は 13x19 の gray8 と 24 ビットの絵で、呼ばれた方法と
 * 引数を順に書く。源が IWICBitmapSourceTransform も持つときの、縮めて読む頼み方も書く。
 */
#include "wic.h"

static const GUID IID_TRANSFORM = {0x3b16811b, 0x6a43, 0x4ec9, {0xb7, 0x13, 0x3d, 0x5a, 0x0c, 0x13, 0xb9, 0x40}};
#define WIDE 13
#define HIGH 19

static void *wic;
static DWORD refs, quiet, able, bits;
static unsigned char pixels[16384];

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

static void copies(void *made, DWORD w, DWORD h) {
    WICRECT rects[5];
    DWORD i;
    fill(rects, 0, sizeof rects);
    rects[0].w = (int)w;
    rects[0].h = (int)h;
    rects[1].w = (int)w;
    rects[1].h = 1;
    rects[2].y = (int)h - 1;
    rects[2].w = 1;
    rects[2].h = 1;
    rects[3].x = (int)w / 2;
    rects[3].y = (int)h / 2;
    rects[3].w = (int)w - rects[3].x;
    rects[3].h = (int)h - rects[3].y;
    rects[4] = rects[1];
    for (i = 0; i < 5; i++) {
        put("   rect ");
        put_hex((DWORD)rects[i].x);
        put(",");
        put_hex((DWORD)rects[i].y);
        put(",");
        put_hex((DWORD)rects[i].w);
        put(",");
        put_hex((DWORD)rects[i].h);
        put("\r\n");
        fill(pixels, 0xcc, sizeof pixels);
        show("   copy", CALL4(made, COPY_PIXELS, &rects[i], 256, 256u * h, pixels));
        {
            DWORD hash = 2166136261u, k;
            for (k = 0; k < 256u * h; k++) {
                hash = (hash ^ pixels[k]) * 16777619u;
            }
            line("   hash", hash);
        }
    }
}

static void wraps(void) {
    static const DWORD sizes[][2] = {{1, 1}, {3, 4}, {7, 10}, {12, 19}, {13, 19}, {30, 40}};
    static const DWORD turns[] = {0, 1, 2, 3, 8, 16};
    DWORD i, mode;
    void *made;
    for (mode = 0; mode < 5; mode++) {
        for (i = 0; i < sizeof sizes / sizeof *sizes; i++) {
            put("  scaler ");
            put_hex(mode);
            put(" ");
            put_hex(sizes[i][0]);
            put(",");
            put_hex(sizes[i][1]);
            put("\r\n");
            made = NULL;
            CALL1(wic, NEW_SCALER, &made);
            show("   made", CALL4(made, INITIALIZE, &source, sizes[i][0], sizes[i][1], mode));
            line("   refs", refs);
            copies(made, sizes[i][0], sizes[i][1]);
            RELEASE(made);
        }
    }
    for (i = 0; i < sizeof turns / sizeof *turns; i++) {
        line("  turn", turns[i]);
        made = NULL;
        CALL1(wic, NEW_FLIP, &made);
        show("   made", CALL2(made, INITIALIZE, &source, turns[i]));
        line("   refs", refs);
        copies(made, turns[i] & 1 ? HIGH : WIDE, turns[i] & 1 ? WIDE : HIGH);
        RELEASE(made);
    }
}

void entry(void) {
    DWORD i, option;
    void *made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    source.table = source_table;
    transform.table = transform_table;
    wic = factory();
    for (i = 0; i < 4; i++) {
        WICRECT part = {2, 3, 9, 13};
        able = i & 1;
        bits = i < 2 ? 8 : 24;
        refs = 1;
        line("able", able);
        line("bits", bits);
        wraps();
        put("  clipper\r\n");
        CALL1(wic, NEW_CLIPPER, &made);
        show("   made", CALL2(made, INITIALIZE, &source, &part));
        line("   refs", refs);
        copies(made, 9, 13);
        RELEASE(made);
        for (option = 0; option < FORMATS; option++) {
            if (!named(formats[option].name, "bgr24") && !named(formats[option].name, "bgra32") && !named(formats[option].name, "gray8")) {
                continue;
            }
            put("  converter ");
            put(formats[option].name);
            put("\r\n");
            CALL1(wic, NEW_CONVERTER, &made);
            show("   made", CALL7(made, INITIALIZE, &source, &formats[option].guid, 0, NULL, 0, 0, 0));
            line("   refs", refs);
            copies(made, WIDE, HIGH);
            RELEASE(made);
        }
        for (option = 0; option < 3; option++) {
            line("  bitmap", option);
            made = NULL;
            show("   made", CALL3(wic, NEW_BITMAP_SOURCE, &source, option, &made));
            line("   refs", refs);
            copies(made, WIDE, HIGH);
            RELEASE(made);
            line("   refs", refs);
        }
        line("refs", refs);
    }
    RELEASE(wic);
    ExitProcess(42);
}
