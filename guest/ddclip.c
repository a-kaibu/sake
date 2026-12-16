/*
 * DirectDraw のクリッパの矩形のリストの縦断シナリオ: リストを付けた面への転送は矩形の中だけを
 * 写し、リストを決めていないクリッパでは DDERR_NOCLIPLIST、GetClipList は個数・全体を囲む矩形・
 * 決めたとおりの矩形を返し、クリッパを外せば写る、ことを書く。
 *
 * 出力には、実行のたびに変わる値 (アドレス) を含めない。
 */
#include "out.h"
#include "ddraw.h"

#define DDSCAPS_OFFSCREENPLAIN 0x40u
#define DDSCAPS_SYSTEMMEMORY 0x800u
#define DDBLT_WAITF 0x01000000u

typedef struct {
    DWORD size;
    DWORD kind;
    DWORD count;
    DWORD bytes;
    DDRECT bound;
} RGNHEAD;

typedef struct {
    RGNHEAD head;
    DDRECT rects[4];
} RGN4;

static const GUID IID_IDirectDraw7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) {
        ((BYTE *)bytes)[i] = 0;
    }
}

static SURFACE *offscreen(DD *dd, DWORD width, DWORD height) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero(&d, sizeof d);
    d.size = sizeof d;
    d.flags = DDSD_CAPS | DDSD_WIDTH | DDSD_HEIGHT | DDSD_PIXELFORMAT;
    d.caps.caps = DDSCAPS_OFFSCREENPLAIN | DDSCAPS_SYSTEMMEMORY;
    d.width = width;
    d.height = height;
    zero(&d.format, sizeof d.format);
    d.format.size = sizeof d.format;
    d.format.flags = DDPF_RGB;
    d.format.bit_count = 32;
    d.format.red_mask = 0x00FF0000u;
    d.format.green_mask = 0x0000FF00u;
    d.format.blue_mask = 0x000000FFu;
    if (dd->vtbl->create_surface(dd, &d, &surface, NULL) != DD_OK) {
        return NULL;
    }
    return surface;
}

static DWORD pixel(SURFACE *surface, DWORD x, DWORD y) {
    DDSURFACEDESC2 d;
    DWORD value = 0xdeadbeef;
    zero(&d, sizeof d);
    d.size = sizeof d;
    if (surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL) != DD_OK) {
        return 0xdeadbeef;
    }
    value = ((DWORD *)d.surface)[y * 8 + x];
    surface->vtbl->unlock(surface, NULL);
    return value;
}

static void poke(SURFACE *surface, DWORD x, DWORD y, DWORD value) {
    DDSURFACEDESC2 d;
    zero(&d, sizeof d);
    d.size = sizeof d;
    if (surface->vtbl->lock(surface, NULL, &d, DDLOCK_WAIT, NULL) != DD_OK) {
        return;
    }
    ((DWORD *)d.surface)[y * 8 + x] = value;
    surface->vtbl->unlock(surface, NULL);
}

/* Windows の測定 (kikizake #669): 矩形、キー、クリッパの順に判定する。失敗時は画素を変えない。 */
static void check_fast(const char *name, SURFACE *dst, SURFACE *src, DWORD x, DDRECT *from, DWORD flags, DWORD expected) {
    DWORD hr = (DWORD)dst->vtbl->blt_fast(dst, x, 0, src, from, flags | DDBLTFAST_WAIT);
    if (hr != expected || pixel(dst, 3, 2) != 0x00222222u || pixel(dst, 0, 0) != 0x00222222u) {
        line(name, hr);
        line("fast.pixel.inside", pixel(dst, 3, 2));
        line("fast.pixel.outside", pixel(dst, 0, 0));
        ExitProcess(1);
    }
}

void entry(void) {
    DD *dd = NULL;
    SURFACE *src;
    SURFACE *dst;
    CLIPPER *clipper = NULL;
    CLIPPER *empty = NULL;
    RGN4 list;
    DDRECT empty_source = {0, 0, 0, 8};
    DWORD x;
    DWORD y;
    DWORD size;
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddclip: start\r\n");
    if (DirectDrawCreateEx(NULL, (void **)&dd, &IID_IDirectDraw7, NULL) != DD_OK) {
        put("create failed\r\n");
        ExitProcess(1);
    }
    line("create", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8 /*DDSCL_NORMAL*/));
    src = offscreen(dd, 8, 8);
    dst = offscreen(dd, 8, 8);
    line("surfaces", src != NULL && dst != NULL);
    for (y = 0; y < 8; y++) {
        for (x = 0; x < 8; x++) {
            poke(src, x, y, 0x00111111u);
            poke(dst, x, y, 0x00222222u);
        }
    }

    /* クリッパを付けない面: GetClipper は NOCLIPPERATTACHED、転送は全部写る。 */
    {
        CLIPPER *got = NULL;
        line("getclipper.none", (DWORD)dst->vtbl->get_clipper(dst, &got));
    }

    /* クリッパを作って矩形を 2 つ決める: (2,1,6,5) と (0,6,3,8)。 */
    line("createclip", (DWORD)dd->vtbl->create_clipper(dd, 0, &clipper, NULL));
    line("createempty", (DWORD)dd->vtbl->create_clipper(dd, 0, &empty, NULL));
    zero(&list, sizeof list);
    list.head.size = 32;
    list.head.kind = 1;
    list.head.count = 2;
    list.head.bytes = 32;
    list.rects[0].left = 2;
    list.rects[0].top = 1;
    list.rects[0].right = 6;
    list.rects[0].bottom = 5;
    list.rects[1].left = 0;
    list.rects[1].top = 6;
    list.rects[1].right = 3;
    list.rects[1].bottom = 8;
    line("setcliplist", (DWORD)clipper->vtbl->set_clip_list(clipper, &list, 0));
    line("setclipper", (DWORD)dst->vtbl->set_clipper(dst, clipper));

    /* GetClipList: 個数と全体を囲む矩形と矩形。 */
    size = 0;
    hr = clipper->vtbl->get_clip_list(clipper, NULL, NULL, &size);
    line("getsize.hr", (DWORD)hr);
    line("getsize", size);
    {
        BYTE storage[128];
        RGNHEAD *head = (RGNHEAD *)storage;
        DDRECT *rects;
        {
            DWORD z;
            for (z = 0; z < sizeof storage; z++) storage[z] = 0xff;
        }
        hr = clipper->vtbl->get_clip_list(clipper, NULL, storage, &size);
        line("getlist.hr", (DWORD)hr);
        line("getlist.count", head->count);
        line("getlist.size", head->size);
        line("getlist.kind", head->kind);
        line("getlist.bytes", head->bytes);
        line("getlist.bl", (DWORD)head->bound.left);
        line("getlist.bt", (DWORD)head->bound.top);
        line("getlist.br", (DWORD)head->bound.right);
        line("getlist.bb", (DWORD)head->bound.bottom);
        rects = (DDRECT *)(storage + 32);
        line("getlist.r0l", (DWORD)rects[0].left);
        line("getlist.r0t", (DWORD)rects[0].top);
        line("getlist.r1l", (DWORD)rects[1].left);
        line("getlist.r1b", (DWORD)rects[1].bottom);
    }

    /* 転送: 矩形の中だけ写る。 */
    line("blt.clipped", (DWORD)dst->vtbl->blt(dst, NULL, src, NULL, DDBLT_WAITF, NULL));
    put("inside=");
    put_hex(pixel(dst, 3, 2));
    put("\r\n");
    put("inside2=");
    put_hex(pixel(dst, 1, 6));
    put("\r\n");
    put("outside=");
    put_hex(pixel(dst, 0, 0));
    put("\r\n");
    put("outside2=");
    put_hex(pixel(dst, 7, 7));
    put("\r\n");
    put("edge=");
    put_hex(pixel(dst, 5, 4));
    put("\r\n");
    put("edgeout=");
    put_hex(pixel(dst, 6, 4));
    put("\r\n");

    /* BltFast もクリップされるか。 */
    {
        DWORD x;
        DWORD y;
        for (y = 0; y < 8; y++) {
            for (x = 0; x < 8; x++) {
                poke(dst, x, y, 0x00222222u);
            }
        }
    }
    line("fast.clipped", (DWORD)dst->vtbl->blt_fast(dst, 0, 0, src, NULL, DDBLTFAST_WAIT));
    put("fastin=");
    put_hex(pixel(dst, 3, 2));
    put("\r\n");
    put("fastout=");
    put_hex(pixel(dst, 0, 0));
    put("\r\n");

    /* リストがあるクリッパ付きでも、矩形とキーの失敗を先に返す。 */
    check_fast("fast.source_rect.clipped", dst, src, 0, &empty_source, DDBLTFAST_DESTCOLORKEY, 0x88760096u);
    check_fast("fast.dest_rect.clipped", dst, src, 8, NULL, DDBLTFAST_DESTCOLORKEY, 0x88760096u);
    check_fast("fast.dest_key.clipped", dst, src, 0, NULL, DDBLTFAST_DESTCOLORKEY, 0x80070057u);
    check_fast("fast.source_key_unset.clipped", dst, src, 0, NULL, DDBLTFAST_SRCCOLORKEY, 0x80070057u);
    check_fast("fast.both_keys.clipped", dst, src, 0, NULL, DDBLTFAST_SRCCOLORKEY | DDBLTFAST_DESTCOLORKEY, 0x8876023eu);

    /* リストを決めていないクリッパを付けると DDERR_NOCLIPLIST。 */
    line("setempty", (DWORD)dst->vtbl->set_clipper(dst, empty));
    line("getlist.empty", (DWORD)empty->vtbl->get_clip_list(empty, NULL, NULL, &size));
    check_fast("fast.dest_key.empty_clipper", dst, src, 0, NULL, DDBLTFAST_DESTCOLORKEY, 0x80070057u);
    line("blt.empty", (DWORD)dst->vtbl->blt(dst, NULL, src, NULL, DDBLT_WAITF, NULL));
    /* クリッパを外せば全部写る。 */
    line("detach", (DWORD)dst->vtbl->set_clipper(dst, NULL));
    check_fast("fast.source_rect.unclipped", dst, src, 0, &empty_source, 0, 0x88760096u);
    line("blt.detached", (DWORD)dst->vtbl->blt(dst, NULL, src, NULL, DDBLT_WAITF, NULL));
    put("detached00=");
    put_hex(pixel(dst, 0, 0));
    put("\r\n");

    line("rel.empty", (DWORD)empty->vtbl->release(empty));
    line("rel.clipper", (DWORD)clipper->vtbl->release(clipper));
    line("rel.src", (DWORD)src->vtbl->release(src));
    line("rel.dst", (DWORD)dst->vtbl->release(dst));
    line("rel.dd", (DWORD)dd->vtbl->release(dd));
    put("ddclip: end\r\n");
    ExitProcess(42);
}
