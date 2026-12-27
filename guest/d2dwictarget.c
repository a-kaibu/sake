/*
 * WIC のビットマップへの描画先 (ID2D1Factory::CreateWicBitmapRenderTarget)。ビットマップの形式と記述の組の答え、描画先の照会、
 * 描いた画素がビットマップに現れる時、参照の数、錠を持つ間の描画を書く。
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
    paint(ALPHA8, 0);
    paint(BGRA32, 0);
    paint(PRGBA, 0);
    others();
    release_line("factory.release", factory);
    put("d2dwictarget: end\r\n");
    ExitProcess(42);
}
