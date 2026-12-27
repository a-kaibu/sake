/*
 * WIC の絵の源から Direct2D のビットマップを作る縦断シナリオ (ID2D1RenderTarget::CreateBitmapFromWicBitmap)。
 *
 * ゲストの作った源 (IWICBitmapSource) で、呼ばれる方法の順と引数、受ける形式と記述の組の答え、点の数、大きさ、源の失敗の
 * 伝わり方を書き、作ったビットマップをウィンドウの描画先へ描いて画素を読む。
 */
#include "d2dpaint.h"

IMPORT DWORD WINAPI CoInitialize(void *reserved);
IMPORT DWORD WINAPI CoCreateInstance(const DWORD *clsid, void *outer, DWORD context, const DWORD *iid, void **made);

typedef struct {
    DWORD data1;
    WORD data2, data3;
    BYTE data4[8];
} FORMAT;

#define WIC_FORMAT(last) {0x6FDDC324u, 0x4E03, 0x4BFE, {0xB1, 0x85, 0x3D, 0x77, 0x76, 0x8D, 0xC9, last}}

enum { PBGRA, BGRA32, BGR32, PRGBA, RGBA32, RGB32, BGR24, RGB24, GRAY8, ALPHA8, INDEXED8, PBGRA64, UNKNOWN_FORMAT, FORMATS };

static const FORMAT formats[FORMATS] = {
    WIC_FORMAT(0x10),
    WIC_FORMAT(0x0F),
    WIC_FORMAT(0x0E),
    {0x3CC4A650u, 0xA527, 0x4D37, {0xA9, 0x16, 0x31, 0x42, 0xC7, 0xEB, 0xED, 0xBA}},
    {0xF5C7AD2Du, 0x6A8D, 0x43DD, {0xA7, 0xA8, 0xA2, 0x99, 0x35, 0x26, 0x1A, 0xE9}},
    {0xD98C6B95u, 0x3EFE, 0x47D6, {0xBB, 0x25, 0xEB, 0x17, 0x48, 0xAB, 0x0C, 0xF1}},
    WIC_FORMAT(0x0C),
    WIC_FORMAT(0x0D),
    WIC_FORMAT(0x08),
    {0xE6CD0116u, 0xEEBA, 0x4161, {0xAA, 0x85, 0x27, 0xDD, 0x9F, 0xB3, 0xA8, 0x95}},
    WIC_FORMAT(0x04),
    WIC_FORMAT(0x17),
    {0x12345678u, 0x1234, 0x5678, {1, 2, 3, 4, 5, 6, 7, 8}},
};

/* 源の方法の番号。失敗させる方法を選ぶ。 */
enum { NEVER, SIZED, FORMATTED, RESOLVED, COLORED, COPIED };

static struct {
    const void *const *table;
    DWORD refs, format, wide, high, fail;
    double across, down;
} source;

#define ODD 0x80041234u
#define COPY_HEIGHT 2

static HRESULT answered(DWORD method) {
    return source.fail == method ? (HRESULT)ODD : 0;
}

/* 1 なら IWICBitmap の照会に答える。 */
static DWORD answers_bitmap;

static HRESULT WINAPI my_query(void *this, const DWORD *iid, void **got) {
    DWORD i;
    put(" query:");
    for (i = 0; i < 4; i++) {
        put_hex(iid[i]);
    }
    *got = NULL;
    if (answers_bitmap && iid[0] == 0x00000121u) {
        *got = this;
        source.refs++;
        return 0;
    }
    return (HRESULT)0x80004002u;
}

static DWORD WINAPI my_add(void *this) {
    (void)this;
    put(" addref");
    return ++source.refs;
}

static DWORD WINAPI my_release(void *this) {
    (void)this;
    put(" release");
    return --source.refs;
}

static HRESULT WINAPI my_size(void *this, DWORD *wide, DWORD *high) {
    (void)this;
    put(" size");
    *wide = source.wide;
    *high = source.high;
    return answered(SIZED);
}

static HRESULT WINAPI my_format(void *this, FORMAT *format) {
    (void)this;
    put(" format");
    *format = formats[source.format];
    return answered(FORMATTED);
}

static HRESULT WINAPI my_resolution(void *this, double *across, double *down) {
    (void)this;
    put(" resolution");
    *across = source.across;
    *down = source.down;
    return answered(RESOLVED);
}

static HRESULT WINAPI my_palette(void *this, void *palette) {
    (void)this;
    (void)palette;
    put(" palette");
    return answered(COLORED);
}

static DWORD bytes_of(DWORD format) {
    switch (format) {
    case BGR24:
    case RGB24:
        return 3;
    case GRAY8:
    case ALPHA8:
    case INDEXED8:
        return 1;
    case PBGRA64:
        return 8;
    default:
        return 4;
    }
}

/* 行ごとに、位置から決まるバイトを書く。色が透けより大きい画素と、透けが 0 と 255 の画素を含む。 */
static HRESULT WINAPI my_copy(void *this, const int *rect, DWORD stride, DWORD size, BYTE *out_bytes) {
    static const BYTE four[8][4] = {{10, 20, 30, 255}, {200, 100, 50, 128}, {255, 255, 255, 0}, {40, 80, 120, 64},
                                    {0, 0, 0, 255},    {250, 0, 0, 255},    {0, 250, 0, 254},   {0, 0, 250, 1}};
    DWORD x, y, k, width = bytes_of(source.format);
    (void)this;
    put(" copy");
    if (rect == NULL) {
        put(" all");
    } else {
        for (k = 0; k < 4; k++) {
            put(" ");
            put_hex((DWORD)rect[k]);
        }
    }
    put(" stride=");
    put_hex(stride);
    put(" size=");
    put_hex(size);
    for (y = 0; y < source.high && y < 2 && (y + 1) * stride <= size; y++) {
        for (x = 0; x < source.wide && x < 4; x++) {
            for (k = 0; k < width; k++) {
                out_bytes[y * stride + x * width + k] = four[y * 4 + x][k % 4];
            }
        }
    }
    return answered(COPIED);
}

/* IWICBitmapLock。失敗させる方法を lock_fail で選ぶ: 1 = GetSize、2 = GetStride、3 = GetDataPointer、4 = GetPixelFormat。 */
static struct {
    const void *const *table;
    DWORD refs, fail;
} held;
static BYTE held_pixels[64];

static HRESULT WINAPI lock_query(void *this, const DWORD *iid, void **got) {
    DWORD i;
    (void)this;
    put(" lock.query:");
    for (i = 0; i < 4; i++) {
        put_hex(iid[i]);
    }
    *got = NULL;
    return (HRESULT)0x80004002u;
}

static DWORD WINAPI lock_add(void *this) {
    (void)this;
    put(" lock.addref");
    return ++held.refs;
}

static DWORD WINAPI lock_release(void *this) {
    (void)this;
    put(" lock.release");
    return --held.refs;
}

static HRESULT WINAPI lock_size(void *this, DWORD *wide, DWORD *high) {
    (void)this;
    put(" lock.size");
    *wide = source.wide;
    *high = source.high;
    return held.fail == 1 ? (HRESULT)ODD : 0;
}

static HRESULT WINAPI lock_stride(void *this, DWORD *stride) {
    (void)this;
    put(" lock.stride");
    *stride = 24;
    return held.fail == 2 ? (HRESULT)ODD : 0;
}

static HRESULT WINAPI lock_data(void *this, DWORD *size, BYTE **data) {
    (void)this;
    put(" lock.data");
    *size = 40;
    *data = held_pixels;
    return held.fail == 3 ? (HRESULT)ODD : 0;
}

static HRESULT WINAPI lock_format(void *this, FORMAT *format) {
    (void)this;
    put(" lock.format");
    *format = formats[source.format];
    return held.fail == 4 ? (HRESULT)ODD : 0;
}

static const void *const lock_table[7] = {lock_query, lock_add, lock_release, lock_size, lock_stride, lock_data, lock_format};

/* 0 なら Lock は断る。 */
static DWORD lends;

static HRESULT WINAPI my_lock(void *this, const int *rect, DWORD flags, void **lock) {
    DWORD k;
    (void)this;
    put(" lock");
    if (rect == NULL) {
        put(" all");
    } else {
        for (k = 0; k < 4; k++) {
            put(" ");
            put_hex((DWORD)rect[k]);
        }
    }
    put(" flags=");
    put_hex(flags);
    if (!lends) {
        *lock = NULL;
        return (HRESULT)ODD;
    }
    held.table = lock_table;
    held.refs = 1;
    *lock = &held;
    return 0;
}

static HRESULT WINAPI my_set_palette(void *this, void *palette) {
    (void)this;
    (void)palette;
    put(" setpalette");
    return 0;
}

static HRESULT WINAPI my_set_resolution(void *this, DWORD a, DWORD b, DWORD c, DWORD d) {
    (void)this;
    (void)a;
    (void)b;
    (void)c;
    (void)d;
    put(" setresolution");
    return 0;
}

static const void *const table[11] = {my_query, my_add, my_release, my_size, my_format, my_resolution, my_palette, my_copy, my_lock, my_set_palette, my_set_resolution};

static void source_new(DWORD format) {
    source.table = table;
    source.refs = 1;
    source.format = format;
    source.wide = 4;
    source.high = 2;
    source.fail = NEVER;
    source.across = 96.0;
    source.down = 96.0;
}

/* 4 x 2 画素を描いて、赤・緑・青を読む。 */
static void painted(void *bitmap) {
    static const float place[4] = {0.0f, 0.0f, 4.0f, 2.0f};
    static const char digits[] = "0123456789ABCDEF";
    char row[4 * 7 + 1];
    HDC dc;
    int x, y, i;
    start();
    SLOT(CALL5, target, TARGET_DRAW_BITMAP)(target, (DWORD)bitmap, (DWORD)place, ONE, NEAREST, 0);
    line("  end", end(target));
    dc = GetDC(window);
    for (y = 0; y < 2; y++) {
        for (x = 0; x < 4; x++) {
            DWORD color = GetPixel(dc, x, y);
            row[x * 7] = ' ';
            for (i = 0; i < 3; i++) {
                row[x * 7 + 1 + i * 2] = digits[(color >> (i * 8 + 4)) & 15];
                row[x * 7 + 2 + i * 2] = digits[(color >> (i * 8)) & 15];
            }
        }
        row[4 * 7] = 0;
        put("  ");
        put(row);
        put("\r\n");
    }
    ReleaseDC(window, dc);
}

static void created(const char *name, void *from, const DWORD *properties, int draw) {
    void *made = UNTOUCHED;
    DWORD hr;
    put(name);
    put(" calls:");
    hr = SLOT(CALL3, target, TARGET_CREATE_BITMAP_FROM_WIC_BITMAP)(target, (DWORD)from, (DWORD)properties, (DWORD)&made);
    put("\r\n");
    made_line("  made", hr, &made);
    line("  source.refs", source.refs);
    if (hr != 0) {
        return;
    }
    structure("  pixels", made, BITMAP_GET_PIXEL_SIZE, 2);
    structure("  format", made, BITMAP_GET_PIXEL_FORMAT, 2);
    {
        DWORD got[3];
        fill(got, 3);
        SLOT(CALL2, made, BITMAP_GET_DPI)(made, (DWORD)&got[0], (DWORD)&got[1]);
        words("  dpi", got, 3);
    }
    if (draw) {
        painted(made);
    }
    release_line("  release", made);
}

static void formats_and_properties(void) {
    static const DWORD made[][2] = {{0, 0}, {0, PREMULTIPLIED}, {0, 3}, {0, 2}, {BGRA, 0}, {BGRA, PREMULTIPLIED}, {BGRA, 3}, {88, 3}, {28, PREMULTIPLIED}, {65, PREMULTIPLIED}};
    DWORD properties[4], f, i;
    for (f = 0; f < FORMATS; f++) {
        line("source format", f);
        source_new(f);
        created("null", &source, NULL, f <= RGB32);
        for (i = 0; i < sizeof made / sizeof made[0]; i++) {
            properties[0] = made[i][0];
            properties[1] = made[i][1];
            properties[2] = 0;
            properties[3] = 0;
            words("properties", properties, 2);
            source_new(f);
            created("given", &source, properties, f <= RGB32);
        }
    }
}

static void resolutions(void) {
    static const double values[][2] = {{96.0, 96.0}, {144.0, 72.0}, {0.0, 0.0}, {0.0, 144.0}, {-96.0, -96.0}, {300.0, 300.0}};
    static const DWORD dots[][2] = {{0, 0}, {DOTS144, DOTS120}, {ZERO, DOTS96}, {MINUS, MINUS}, {NAN, NAN}};
    DWORD properties[4], i;
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        line("resolution", i);
        source_new(PBGRA);
        source.across = values[i][0];
        source.down = values[i][1];
        created("null", &source, NULL, 0);
    }
    for (i = 0; i < sizeof dots / sizeof dots[0]; i++) {
        properties[0] = 0;
        properties[1] = 0;
        properties[2] = dots[i][0];
        properties[3] = dots[i][1];
        words("dots", dots[i], 2);
        source_new(PBGRA);
        source.across = 144.0;
        source.down = 72.0;
        created("given", &source, properties, 0);
    }
}

static void sizes(void) {
    static const DWORD made[][2] = {{0, 0}, {0, 2}, {4, 0}, {1, 1}, {16384, 1}, {16385, 1}, {1, 16385}, {0xFFFFFFFFu, 1}};
    DWORD i;
    for (i = 0; i < sizeof made / sizeof made[0]; i++) {
        words("size", made[i], 2);
        source_new(PBGRA);
        source.wide = made[i][0];
        source.high = made[i][1];
        created("null", &source, NULL, 0);
    }
}

static void failures(void) {
    DWORD i;
    for (i = SIZED; i <= COPIED; i++) {
        line("fail", i);
        source_new(PBGRA);
        source.fail = i;
        created("null", &source, NULL, 0);
    }
}

static void answering(void) {
    answers_bitmap = 1;
    source_new(PBGRA);
    created("answering", &source, NULL, 1);
    source_new(BGR24);
    created("answering.24", &source, NULL, 0);
    lends = 1;
    {
        DWORD i, k;
        for (i = 0; i < sizeof held_pixels; i++) {
            held_pixels[i] = (BYTE)(i * 3 + 1);
        }
        for (k = 0; k < 8; k++) {
            held_pixels[(k / 4) * 24 + (k % 4) * 4 + 3] = 255;
        }
    }
    source_new(PBGRA);
    created("lent", &source, NULL, 1);
    line("  lock.refs", held.refs);
    {
        DWORD i;
        for (i = 1; i <= 4; i++) {
            line("lock.fail", i);
            held.fail = i;
            source_new(PBGRA);
            created("lent.failing", &source, NULL, 0);
            line("  lock.refs", held.refs);
        }
        held.fail = 0;
    }
    source_new(PBGRA);
    source.wide = 0;
    created("lent.empty", &source, NULL, 0);
    lends = 0;
    answers_bitmap = 0;
}

/* 描画先の点の数が 96 でないときの、点の数を頼まないビットマップ。 */
static void dotted_target(void) {
    static const DWORD properties[4] = {0, 0, 0, 0};
    SLOT(CALL2, target, TARGET_SET_DPI)(target, DOTS144, DOTS120);
    source_new(PBGRA);
    source.across = 300.0;
    source.down = 300.0;
    created("dotted.null", &source, NULL, 0);
    source_new(PBGRA);
    created("dotted.zero", &source, properties, 0);
    SLOT(CALL2, target, TARGET_SET_DPI)(target, DOTS96, DOTS96);
}

/* WIC の物が、Direct2D の尋ねるインターフェイスに答えるか。 */
static void asked_of(const char *name, void *object, DWORD first) {
    static const DWORD iids[4][4] = {{0xFA5B7BEFu, 0x47BDAE88u, 0x53F0B5BAu, 0x0116434Cu},
                                     {0x449494BCu, 0x4927B468u, 0x90BAD796u, 0x05B51AD3u},
                                     {0x00000121u, 0x4877A8F2u, 0x2BFD0ABAu, 0x94FB4566u},
                                     {0x3D4C0C61u, 0x41E418A4u, 0x1A4880BDu, 0x64F4C94Fu}};
    DWORD i;
    for (i = first; i < 4; i++) {
        void *got = UNTOUCHED;
        DWORD hr = SLOT(CALL2, object, D3D9_QUERY_INTERFACE)(object, (DWORD)iids[i], (DWORD)&got);
        put(name);
        line(".query", hr);
        if (hr == 0) {
            release_line("  release", got);
        }
    }
}

/* WIC の工場が作る、源を包む物。 */
static void wrapped(void *wic, void *from) {
    static const int whole[4] = {0, 0, 4, 2};
    static const char *const names[4] = {"converter", "scaler", "clipper", "turner"};
    static const DWORD makers[4] = {10, 11, 12, 13};
    void *made[4] = {NULL, NULL, NULL, NULL};
    DWORD i;
    for (i = 0; i < 4; i++) {
        line(names[i], SLOT(CALL1, wic, makers[i])(wic, (DWORD)&made[i]));
        if (made[i] == NULL) {
            continue;
        }
        if (i == 0) {
            line("  initialize", SLOT(CALL7, made[i], 8)(made[i], (DWORD)from, (DWORD)&formats[PBGRA], 0, 0, 0, 0, 0));
        } else if (i == 1) {
            line("  initialize", SLOT(CALL4, made[i], 8)(made[i], (DWORD)from, 4, 2, 0));
        } else if (i == 2) {
            line("  initialize", SLOT(CALL2, made[i], 8)(made[i], (DWORD)from, (DWORD)whole));
        } else {
            line("  initialize", SLOT(CALL2, made[i], 8)(made[i], (DWORD)from, 0));
        }
        /* 変換器は一つ目の名前の無い面を答える (Direct2D の結果は同じ)。sake は持たないので尋ねない。 */
        asked_of(names[i], made[i], i == 0);
        created(names[i], made[i], NULL, 1);
    }
}

/* WIC の工場が作ったビットマップ (SDK の wincodec.h の表の番号で呼ぶ)。 */
static void made_by_wic(void) {
    static const DWORD clsid[4] = {0xCACAF262u, 0x46159370u, 0x559F3BA1u, 0x0A4CDA39u};
    static const DWORD iid[4] = {0xEC5EC8A9u, 0x4314C395u, 0xD754779Cu, 0x70FF35A9u};
    static const BYTE data[32] = {10, 20, 30, 255, 200, 100, 50, 128, 255, 255, 255, 0, 40, 80, 120, 64, 0, 0, 0, 255, 250, 0, 0, 255, 0, 250, 0, 254, 0, 0, 250, 1};
    static const DWORD kinds[] = {PBGRA, BGRA32, BGR32, BGR24};
    void *wic = NULL, *made = NULL;
    DWORD i;
    line("com", CoInitialize(NULL));
    line("wic", CoCreateInstance(clsid, NULL, 1, iid, &wic));
    /* WIC の物は放さない。変換器の参照の数は Direct2D の持ち方によって変わる。 */
    for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
        made = NULL;
        line("wic.bitmap", SLOT(CALL7, wic, 20)(wic, 4, 2, (DWORD)&formats[kinds[i]], 16, 32, (DWORD)data, (DWORD)&made));
        if (made != NULL) {
            asked_of("wic.bitmap", made, 0);
            created("wic.made", made, NULL, 1);
        }
    }
    made = NULL;
    line("wic.source", SLOT(CALL7, wic, 20)(wic, 4, 2, (DWORD)&formats[BGRA32], 16, 32, (DWORD)data, (DWORD)&made));
    wrapped(wic, made);
}

/* 装置の文脈の CreateBitmapFromWicBitmap (1.1)。記述は形式、透け、点の数、選択肢、色の文脈の六語。 */
static void context_created(const char *name, void *context, void *from, const DWORD *properties, int draw) {
    void *made = UNTOUCHED;
    DWORD hr;
    put(name);
    put(" calls:");
    hr = SLOT(CALL3, context, CONTEXT_CREATE_BITMAP_FROM_WIC_BITMAP)(context, (DWORD)from, (DWORD)properties, (DWORD)&made);
    put("\r\n");
    made_line("  made", hr, &made);
    line("  source.refs", source.refs);
    if (hr != 0) {
        return;
    }
    structure("  pixels", made, BITMAP_GET_PIXEL_SIZE, 2);
    structure("  format", made, BITMAP_GET_PIXEL_FORMAT, 2);
    {
        static const DWORD bitmap1[4] = {0xa898a84cu, 0x45883873u, 0xbfeb8bb0u, 0x41f08d97u};
        DWORD got[3];
        void *newer = UNTOUCHED;
        fill(got, 3);
        SLOT(CALL2, made, BITMAP_GET_DPI)(made, (DWORD)&got[0], (DWORD)&got[1]);
        words("  dpi", got, 3);
        line("  query", SLOT(CALL2, made, D3D9_QUERY_INTERFACE)(made, (DWORD)bitmap1, (DWORD)&newer));
        line("  options", SLOT(CALL0, made, BITMAP_GET_OPTIONS)(made));
        if (newer != UNTOUCHED && newer != NULL) {
            release_line("  newer.release", newer);
        }
    }
    if (draw) {
        painted(made);
    }
    release_line("  release", made);
}

static void context_bitmaps(void) {
    static const DWORD context_iid[4] = {0xe8f7fe7a, 0x466d191c, 0x569795ad, 0x98a9bd78};
    static const DWORD made[][4] = {{0, 0, 0, 0}, {0, PREMULTIPLIED, 0, 0}, {BGRA, PREMULTIPLIED, 0, 0}, {BGRA, 3, 0, 0}, {88, 3, 0, 0},
                                    {0, 0, 1, 0},  {0, 0, 2, 0},             {0, 0, 3, 0},                {0, 0, 4, 0},       {0, 0, 8, 0}};
    DWORD properties[6], i;
    void *context = NULL;
    line("context", SLOT(CALL2, target, D3D9_QUERY_INTERFACE)(target, (DWORD)context_iid, (DWORD)&context));
    source_new(PBGRA);
    context_created("context.null", context, &source, NULL, 1);
    source_new(BGRA32);
    context_created("context.straight", context, &source, NULL, 0);
    for (i = 0; i < sizeof made / sizeof made[0]; i++) {
        properties[0] = made[i][0];
        properties[1] = made[i][1];
        properties[2] = 0;
        properties[3] = 0;
        properties[4] = made[i][2];
        properties[5] = 0;
        words("properties", properties, 6);
        source_new(PBGRA);
        context_created("context.given", context, &source, properties, 0);
    }
    properties[0] = 0;
    properties[1] = 0;
    properties[2] = DOTS144;
    properties[3] = DOTS120;
    properties[4] = 0;
    properties[5] = 0;
    source_new(BGR32);
    context_created("context.dots", context, &source, properties, 0);
    /* 描画先の点の数が 96 でないときの、点の数を頼まないビットマップ。 */
    SLOT(CALL2, target, TARGET_SET_DPI)(target, DOTS144, DOTS120);
    source_new(PBGRA);
    context_created("context.dotted.null", context, &source, NULL, 0);
    properties[2] = 0;
    properties[3] = 0;
    source_new(PBGRA);
    context_created("context.dotted.zero", context, &source, properties, 0);
    SLOT(CALL2, target, TARGET_SET_DPI)(target, DOTS96, DOTS96);
    release_line("context.release", context);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dwic");
    formats_and_properties();
    resolutions();
    sizes();
    failures();
    answering();
    dotted_target();
    made_by_wic();
    context_bitmaps();
    release(target);
    target_end("d2dwic");
    ExitProcess(42);
}
