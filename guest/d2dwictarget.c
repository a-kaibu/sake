/*
 * WIC のビットマップへの描画先 (ID2D1Factory::CreateWicBitmapRenderTarget)。ビットマップの形式と記述の組の答え、描画先の照会、
 * 描いた画素がビットマップに現れる時、参照の数、錠を持つ間の描画、ビットマップの方法を呼ぶ順を書く。
 */
#include "d2ddevice.h"

IMPORT DWORD WINAPI CoInitialize(void *reserved);
IMPORT DWORD WINAPI CoCreateInstance(const DWORD *clsid, void *outer, DWORD context, const DWORD *iid, void **made);

/* IWICImagingFactory::CreateBitmap と、IWICBitmap の GetPixelFormat・CopyPixels・Lock・SetResolution の番号。 */
#define WIC_CREATE_BITMAP 17
#define BITMAP_COPY_PIXELS 7
#define BITMAP_LOCK 8
#define BITMAP_SET_RESOLUTION 10

#define ACROSS 8
#define DOWN 4

#define WIC_FORMAT(last) {0x6FDDC324u, 0x4BFE4E03u, 0x773D85B1u, 0x00C98D76u | ((DWORD)(last) << 24)}

enum { PBGRA, BGRA32, BGR32, BGR24, GRAY8, ALPHA8, PRGBA, RGBA32, PBGRA64, KINDS };

static const DWORD kinds[KINDS][4] = {
    WIC_FORMAT(0x10),
    WIC_FORMAT(0x0F),
    WIC_FORMAT(0x0E),
    WIC_FORMAT(0x0C),
    WIC_FORMAT(0x08),
    {0xE6CD0116u, 0x4161EEBAu, 0xDD2785AAu, 0x95A8B39Fu},
    {0x3CC4A650u, 0x4D37A527u, 0x423116A9u, 0xBAEDEBC7u},
    {0xF5C7AD2Du, 0x43DD6A8Du, 0x99A2A8A7u, 0xE91A2635u},
    WIC_FORMAT(0x17),
};

static const DWORD strides[KINDS] = {32, 32, 32, 24, 8, 8, 32, 32, 64};

static void *wic;

static void *wic_bitmap(DWORD kind) {
    void *made = NULL;
    SLOT(CALL5, wic, WIC_CREATE_BITMAP)(wic, ACROSS, DOWN, (DWORD)kinds[kind], 2, (DWORD)&made);
    return made;
}

static void rows(const char *name, void *bitmap, DWORD kind) {
    static DWORD seen[DOWN * 16];
    DWORD y, hr;
    for (y = 0; y < DOWN * 16; y++) {
        seen[y] = 0;
    }
    hr = SLOT(CALL4, bitmap, BITMAP_COPY_PIXELS)(bitmap, 0, strides[kind], strides[kind] * DOWN, (DWORD)seen);
    line(name, hr);
    for (y = 0; y < DOWN; y++) {
        words("", seen + y * strides[kind] / 4, strides[kind] / 4);
    }
}

static DWORD create(const DWORD *properties, void *bitmap, void **target) {
    *target = UNTOUCHED;
    return SLOT(CALL3, factory, FACTORY_CREATE_WIC_BITMAP_RENDER_TARGET)(factory, (DWORD)bitmap, (DWORD)properties, (DWORD)target);
}

/* ビットマップの形式ごとに、記述の形式と透けの組の答え。 */
static void answers(void) {
    static const DWORD properties[][7] = {
        {0, 0, 0, 0, 0, 0, 0}, {0, BGRA, PREMULTIPLIED, 0, 0, 0, 0}, {0, BGRA, 3, 0, 0, 0, 0}, {0, BGRA, 2, 0, 0, 0, 0},
        {0, BGRA, 0, 0, 0, 0, 0}, {0, 0, PREMULTIPLIED, 0, 0, 0, 0}, {0, 0, 3, 0, 0, 0, 0}, {0, 28, PREMULTIPLIED, 0, 0, 0, 0},
        {0, 65, PREMULTIPLIED, 0, 0, 0, 0}, {1, 0, 0, 0, 0, 0, 0}, {2, 0, 0, 0, 0, 0, 0}, {3, 0, 0, 0, 0, 0, 0},
        {0, 0, 0, DOTS144, DOTS120, 0, 0}, {0, 0, 0, DOTS144, 0, 0, 0}, {0, 0, 0, MINUS, MINUS, 0, 0},
        {0, 0, 0, 0, 0, 1, 0}, {0, 0, 0, 0, 0, 2, 0}, {0, 0, 0, 0, 0, 4, 0}, {0, 0, 0, 0, 0, 0, 5},
    };
    DWORD kind, i;
    for (kind = 0; kind < KINDS; kind++) {
        void *bitmap = wic_bitmap(kind);
        line("kind", kind);
        line("  bitmap", bitmap != NULL);
        if (bitmap == NULL) {
            continue;
        }
        for (i = 0; i < sizeof properties / sizeof properties[0]; i++) {
            void *target;
            DWORD hr;
            /* 二つ目より後の形式は、初めの 9 個の記述だけを試す。 */
            if (kind != PBGRA && i >= 9) {
                break;
            }
            words("  properties", properties[i], 7);
            hr = create(properties[i], bitmap, &target);
            made_line("  target", hr, &target);
            if (hr == 0) {
                structure("    format", target, TARGET_GET_PIXEL_FORMAT, 2);
                structure("    size", target, TARGET_GET_SIZE, 2);
                structure("    pixels", target, TARGET_GET_PIXEL_SIZE, 2);
                line("    bitmap.refs", references(bitmap));
                release_line("    release", target);
            }
        }
        release_line("  bitmap.release", bitmap);
    }
}

/* 描いた画素がビットマップに現れる時と、形式ごとの画素。 */
static void paint(DWORD kind, DWORD alpha) {
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD wash[4] = {ZERO, ONE, HALF, HALF};
    static const DWORD rect[4] = {ONE, ONE, FOUR, FOUR};
    DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0};
    void *bitmap = wic_bitmap(kind), *target, *brush = NULL;
    DWORD hr;
    properties[2] = alpha;
    line("paint", kind);
    line("alpha", alpha);
    hr = create(properties, bitmap, &target);
    line("target", hr);
    if (hr != 0) {
        release_line("bitmap.release", bitmap);
        return;
    }
    line("brush", SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush));
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    rows("before.flush", bitmap, kind);
    line("flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
    rows("after.flush", bitmap, kind);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    rows("drawn", bitmap, kind);
    line("end", end(target));
    rows("ended", bitmap, kind);
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line("end", end(target));
    rows("again", bitmap, kind);
    release_line("brush.release", brush);
    release_line("release", target);
    line("bitmap.refs", references(bitmap));
    release_line("bitmap.release", bitmap);
}

/* 照会、ビットマップの点の数、子の描画先、錠を持つ間の描画、描画先より先に放したビットマップ。 */
static void others(void) {
    static const DWORD wash[4] = {ZERO, ONE, HALF, ONE};
    DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0};
    void *bitmap = wic_bitmap(PBGRA), *target, *child = NULL, *lock = NULL;
    /* 144.0 と 120.0 の倍精度。 */
    line("resolution", SLOT(CALL4, bitmap, BITMAP_SET_RESOLUTION)(bitmap, 0, 0x40620000u, 0, 0x405E0000u));
    line("target", create(properties, bitmap, &target));
    structure("  size", target, TARGET_GET_SIZE, 2);
    structure("  pixels", target, TARGET_GET_PIXEL_SIZE, 2);
    all_faces("wic", target);
    line("child", SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, 0, 0, 0, 0, (DWORD)&child));
    if (child != NULL) {
        structure("  size", child, TARGET_GET_SIZE, 2);
        structure("  pixels", child, TARGET_GET_PIXEL_SIZE, 2);
        structure("  format", child, TARGET_GET_PIXEL_FORMAT, 2);
        release_line("child.release", child);
    }
    line("lock", SLOT(CALL3, bitmap, BITMAP_LOCK)(bitmap, 0, 2, (DWORD)&lock));
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    line("locked.end", end(target));
    if (lock != NULL) {
        release_line("lock.release", lock);
    }
    rows("unlocked", bitmap, PBGRA);
    begin(target);
    line("empty.end", end(target));
    rows("after.empty", bitmap, PBGRA);
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    line("end", end(target));
    rows("cleared", bitmap, PBGRA);
    release_line("bitmap.release", bitmap);
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    line("orphan.end", end(target));
    release_line("release", target);
}

/* 呼ばれた方法と引数を書く、ゲストの作ったビットマップ。画素は BGRA の 8 × 4。 */
static struct {
    const void *const *table;
    DWORD refs, format, fail;
} mine;

static struct {
    const void *const *table;
    DWORD refs;
} held;

static DWORD store[DOWN * ACROSS];

#define ODD 0x80041234u

static void said(const char *name, DWORD value) {
    put(" ");
    put(name);
    put(":");
    put_hex(value);
}

static HRESULT WINAPI my_query(void *this, const DWORD *iid, void **got) {
    put(" query:");
    put_hex(iid[0]);
    *got = NULL;
    if (iid[0] == 0x00000000u || iid[0] == 0x00000120u || iid[0] == 0x00000121u) {
        *got = this;
        mine.refs++;
        return 0;
    }
    return (HRESULT)0x80004002u;
}

static DWORD WINAPI my_add(void *this) {
    (void)this;
    put(" addref");
    return ++mine.refs;
}

static DWORD WINAPI my_release(void *this) {
    (void)this;
    put(" release");
    return --mine.refs;
}

static HRESULT WINAPI my_size(void *this, DWORD *wide, DWORD *high) {
    (void)this;
    put(" size");
    *wide = ACROSS;
    *high = DOWN;
    return 0;
}

static HRESULT WINAPI my_format(void *this, DWORD *format) {
    DWORD i;
    (void)this;
    put(" format");
    for (i = 0; i < 4; i++) {
        format[i] = kinds[mine.format][i];
    }
    return 0;
}

static HRESULT WINAPI my_resolution(void *this, DWORD *across, DWORD *down) {
    (void)this;
    put(" resolution");
    across[0] = down[0] = 0;
    across[1] = down[1] = 0x40580000u;
    return 0;
}

static HRESULT WINAPI my_palette(void *this, void *palette) {
    (void)this;
    (void)palette;
    put(" palette");
    return (HRESULT)ODD;
}

static HRESULT WINAPI my_copy(void *this, const DWORD *rect, DWORD stride, DWORD size, BYTE *data) {
    (void)this;
    (void)rect;
    (void)data;
    said("copy", stride);
    said("size", size);
    return (HRESULT)ODD;
}

static HRESULT WINAPI lock_query(void *this, const DWORD *iid, void **got) {
    (void)this;
    put(" lock.query:");
    put_hex(iid[0]);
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
    *wide = ACROSS;
    *high = DOWN;
    return 0;
}

static HRESULT WINAPI lock_stride(void *this, DWORD *stride) {
    (void)this;
    put(" lock.stride");
    *stride = ACROSS * 4;
    return mine.fail == 2 ? (HRESULT)ODD : 0;
}

static HRESULT WINAPI lock_data(void *this, DWORD *size, BYTE **data) {
    (void)this;
    put(" lock.data");
    *size = sizeof store;
    *data = (BYTE *)store;
    return mine.fail == 3 ? (HRESULT)ODD : 0;
}

static HRESULT WINAPI lock_format(void *this, DWORD *format) {
    DWORD i;
    (void)this;
    put(" lock.format");
    for (i = 0; i < 4; i++) {
        format[i] = kinds[mine.format][i];
    }
    return 0;
}

static const void *const lock_table[] = {
    (const void *)lock_query, (const void *)lock_add, (const void *)lock_release, (const void *)lock_size,
    (const void *)lock_stride, (const void *)lock_data, (const void *)lock_format,
};

static HRESULT WINAPI my_lock(void *this, const DWORD *rect, DWORD flags, void **made) {
    (void)this;
    put(" lock");
    if (rect != NULL) {
        said("x", rect[0]);
        said("y", rect[1]);
        said("w", rect[2]);
        said("h", rect[3]);
    }
    said("flags", flags);
    if (mine.fail == 1) {
        *made = NULL;
        return (HRESULT)ODD;
    }
    held.table = lock_table;
    held.refs = 1;
    *made = &held;
    return 0;
}

static HRESULT WINAPI my_set_palette(void *this, void *palette) {
    (void)this;
    (void)palette;
    put(" setpalette");
    return (HRESULT)ODD;
}

static HRESULT WINAPI my_set_resolution(void *this, double across, double down) {
    (void)this;
    (void)across;
    (void)down;
    put(" setresolution");
    return (HRESULT)ODD;
}

static const void *const my_table[] = {
    (const void *)my_query, (const void *)my_add, (const void *)my_release, (const void *)my_size,
    (const void *)my_format, (const void *)my_resolution, (const void *)my_palette, (const void *)my_copy,
    (const void *)my_lock, (const void *)my_set_palette, (const void *)my_set_resolution,
};

static void own_rows(const char *name) {
    DWORD y;
    put(name);
    put("\r\n");
    for (y = 0; y < DOWN; y++) {
        words("", store + y * ACROSS, ACROSS);
    }
}

static void own_fill(DWORD value) {
    DWORD i;
    for (i = 0; i < DOWN * ACROSS; i++) {
        store[i] = value + i;
    }
}

/* 一つの手順の後に、呼ばれた方法の行を閉じて答えを書く。 */
static void step(const char *name, DWORD value) {
    put("\r\n");
    line(name, value);
}

/* 描画先が呼ぶ方法の順と、描く前にビットマップにあった画素の扱い。 */
static void asked(DWORD kind, DWORD fail) {
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD wash[4] = {ZERO, ONE, HALF, HALF};
    static const DWORD rect[4] = {ONE, ONE, FOUR, FOUR};
    DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0};
    void *target = NULL, *brush = NULL;
    DWORD hr;
    mine.table = my_table;
    mine.refs = 1;
    mine.format = kind;
    mine.fail = 0;
    line("own", kind);
    line("fail", fail);
    hr = create(properties, &mine, &target);
    step("target", hr);
    line("own.refs", mine.refs);
    if (hr != 0) {
        return;
    }
    hr = SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush);
    step("brush", hr);
    mine.fail = fail;
    own_fill(0x40201000u);
    begin(target);
    step("begin", 0);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    step("fill", 0);
    own_rows("after.fill");
    hr = SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0);
    step("flush", hr);
    own_rows("after.flush");
    hr = end(target);
    step("end", hr);
    own_rows("ended");
    mine.fail = 0;
    own_fill(0x40102000u);
    begin(target);
    hr = end(target);
    step("empty.end", hr);
    own_rows("after.empty");
    own_fill(0x40300000u);
    begin(target);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    hr = end(target);
    step("over.end", hr);
    own_rows("over");
    own_fill(0x40003000u);
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    hr = end(target);
    step("clear.end", hr);
    own_rows("cleared");
    release_line("brush.release", brush);
    release_line("release", target);
    step("own.refs", mine.refs);
}

/* アプリが読むための錠を持つ間の描画と、BeginDraw の後に返した錠。 */
static void shared_locks(void) {
    static const DWORD wash[4] = {ZERO, ONE, HALF, ONE};
    DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0};
    void *bitmap = wic_bitmap(PBGRA), *target, *lock = NULL;
    line("target", create(properties, bitmap, &target));
    line("read.lock", SLOT(CALL3, bitmap, BITMAP_LOCK)(bitmap, 0, 1, (DWORD)&lock));
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    line("read.locked.end", end(target));
    release_line("lock.release", lock);
    line("write.lock", SLOT(CALL3, bitmap, BITMAP_LOCK)(bitmap, 0, 2, (DWORD)&lock));
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    release_line("early.release", lock);
    line("early.end", end(target));
    rows("early", bitmap, PBGRA);
    begin(target);
    lock = UNTOUCHED;
    line("during.lock", SLOT(CALL3, bitmap, BITMAP_LOCK)(bitmap, 0, 1, (DWORD)&lock));
    line("during.end", end(target));
    release_line("bitmap.release", bitmap);
    release_line("release", target);
}

/* 描く誤りのある一枚、二重の BeginDraw、描いている間の解放、誤った記述のときに呼ぶ方法。 */
static void wrong(void) {
    static const DWORD wash[4] = {ZERO, ONE, HALF, HALF};
    static const DWORD bad[][7] = {{3, 0, 0, 0, 0, 0, 0}, {0, 28, 1, 0, 0, 0, 0}, {0, 0, 0, DOTS144, 0, 0, 0}};
    DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0};
    void *target = NULL;
    DWORD i, hr;
    mine.table = my_table;
    mine.refs = 1;
    mine.format = PBGRA;
    mine.fail = 0;
    for (i = 0; i < sizeof bad / sizeof bad[0]; i++) {
        hr = create(bad[i], &mine, &target);
        step("bad", hr);
        line("own.refs", mine.refs);
    }
    hr = create(properties, &mine, &target);
    step("target", hr);
    own_fill(0x40201000u);
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    SLOT(CALL0, target, TARGET_POP_AXIS_ALIGNED_CLIP)(target);
    hr = end(target);
    step("unbalanced.end", hr);
    own_rows("unbalanced");
    own_fill(0x40102000u);
    hr = end(target);
    step("idle.end", hr);
    own_rows("idle");
    begin(target);
    step("begin", 0);
    begin(target);
    step("begin.again", 0);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    hr = end(target);
    step("twice.end", hr);
    own_rows("twice");
    own_fill(0x40300000u);
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)wash);
    hr = SLOT(CALL0, target, D3D9_RELEASE)(target);
    step("drawing.release", hr);
    own_rows("released");
    line("own.refs", mine.refs);
}

void entry(void) {
    static const DWORD clsid[4] = {0xCACAF262u, 0x46159370u, 0x559F3BA1u, 0x0A4CDA39u};
    static const DWORD iid[4] = {0xEC5EC8A9u, 0x4314C395u, 0xD754779Cu, 0x70FF35A9u};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2dwictarget: start\r\n");
    line("com", CoInitialize(NULL));
    line("wic", CoCreateInstance(clsid, NULL, 1, iid, &wic));
    line("factory", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &factory));
    answers();
    paint(PBGRA, 0);
    paint(PBGRA, 3);
    paint(BGR32, 0);
    paint(BGRA32, 0);
    paint(PRGBA, 0);
    others();
    asked(PBGRA, 0);
    asked(BGR32, 0);
    asked(PBGRA, 1);
    asked(PBGRA, 2);
    asked(PBGRA, 3);
    asked(BGRA32, 0);
    shared_locks();
    wrong();
    release_line("factory.release", factory);
    put("d2dwictarget: end\r\n");
    ExitProcess(42);
}
