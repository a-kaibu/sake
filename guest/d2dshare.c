/*
 * CreateSharedBitmap。ビットマップと DXGI の面を分け合うビットマップの値、参照、画素と、断る引数。
 */
#include "d2ddevice.h"

static const DWORD iid_bitmap[4] = {0xA2296057u, 0x4099EA42u, 0x9F533B98u, 0x265450B6u};
static const DWORD iid_bitmap1[4] = {0xA898A84Cu, 0x45883873u, 0xBFEB8BB0u, 0x41F08D97u};
static const DWORD iid_unknown[4] = {0x11111111u, 0x22222222u, 0x33333333u, 0x44444444u};

static void *context, *texture, *screen, *source;

/* 描画先 `target` の CreateSharedBitmap の答え。properties は D2D1_BITMAP_PROPERTIES。 */
static void *share(const char *name, void *target, const DWORD *iid, void *data, const DWORD *properties) {
    void *made = UNTOUCHED;
    DWORD hr = SLOT(CALL4, target, TARGET_CREATE_SHARED_BITMAP)(target, (DWORD)iid, (DWORD)data, (DWORD)properties, (DWORD)&made);
    made_line(name, hr, &made);
    return hr == 0 ? made : NULL;
}

/* 作れたビットマップだけを放して、参照の数を書く。 */
static void dropped(const char *name, void *made) {
    if (made) {
        release_line(name, made);
    }
}

/* 面を塗り直してから `bitmap` を左上に描いて、面の画素を書く。 */
static void drawn(const char *name, void *bitmap) {
    static const DWORD back[4] = {ZERO, ZERO, ZERO, ONE};
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)back);
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)bitmap, 0, ONE, 0, 0);
    line(name, end(context));
    texture_rows(name, texture, 8, 4, BGRA);
}

static void values(const char *name, void *bitmap) {
    if (bitmap == NULL) {
        return;
    }
    bitmap_state(name, bitmap);
    line("  refs", references(bitmap));
    line("  source refs", references(source));
}

static void bitmaps(void *device) {
    static const DWORD plain[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const DWORD dense[4] = {BGRA, PREMULTIPLIED, 0x43400000u, 0x43400000u};
    static const DWORD nothing[4] = {0, 0, 0, 0};
    static const DWORD other[4] = {28, PREMULTIPLIED, 0, 0};
    static const DWORD opaque[4] = {BGRA, 3, 0, 0};
    static const DWORD straight[4] = {BGRA, 2, 0, 0};
    static const DWORD dots[4] = {BGRA, PREMULTIPLIED, 0x43400000u, 0};
    static const DWORD first[8] = {0xFF0000FFu, 0xFF00FF00u, 0xFFFF0000u, 0x80404040u, 0xFFFFFFFFu, 0xFF808080u, 0, 0xFF123456u};
    static const DWORD second[8] = {0xFF111111u, 0xFF222222u, 0xFF333333u, 0xFF444444u, 0xFF555555u, 0xFF666666u, 0xFF777777u, 0xFF888888u};
    void *same, *dpi, *zero, *again, *compatible = NULL, *sibling, *far, *stranger;
    line("source", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 2, (DWORD)first, 16, (DWORD)plain, (DWORD)&source));
    line("  refs", references(source));
    same = share("same", context, iid_bitmap, source, NULL);
    line("  is source", (DWORD)(same == source));
    values("same", same);
    dpi = share("dense", context, iid_bitmap, source, dense);
    values("dense", dpi);
    zero = share("nothing", context, iid_bitmap, source, nothing);
    values("nothing", zero);
    dropped("other.release", share("other", context, iid_bitmap, source, other));
    {
        void *ignored = share("opaque", context, iid_bitmap, source, opaque);
        values("opaque", ignored);
        if (ignored) {
            drawn("opaque.drawn", ignored);
        }
        dropped("opaque.release", ignored);
    }
    {
        void *fine = NULL, *kept, *zeroed, *narrow;
        line("fine", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 2, (DWORD)first, 16, (DWORD)dense, (DWORD)&fine));
        kept = share("fine.null", context, iid_bitmap, fine, NULL);
        values("fine.null", kept);
        zeroed = share("fine.nothing", context, iid_bitmap, fine, nothing);
        values("fine.nothing", zeroed);
        narrow = share("fine.plain", context, iid_bitmap, fine, plain);
        values("fine.plain", narrow);
        dropped("fine.plain.release", narrow);
        dropped("fine.nothing.release", zeroed);
        dropped("fine.null.release", kept);
        dropped("fine.release", fine);
    }
    dropped("straight.release", share("straight", context, iid_bitmap, source, straight));
    dropped("dots.release", share("dots", context, iid_bitmap, source, dots));
    again = same ? share("again", context, iid_bitmap, same, NULL) : NULL;
    values("again", again);
    if (same) {
        drawn("shared", same);
        line("copied", SLOT(CALL3, source, BITMAP_COPY_FROM_MEMORY)(source, 0, (DWORD)second, 16));
        drawn("after.copy", same);
    }
    share("bitmap1", context, iid_bitmap1, source, NULL);
    share("unknown", context, iid_unknown, source, NULL);
    sibling = context_new(device, 0);
    stranger = share("sibling", sibling, iid_bitmap, source, NULL);
    values("sibling", stranger);
    far = context_new(device_new(), 0);
    share("far", far, iid_bitmap, source, NULL);
    line("compatible", SLOT(CALL5, context, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(context, 0, 0, 0, 0, (DWORD)&compatible));
    if (compatible) {
        dropped("compatible.shared", share("compatible", compatible, iid_bitmap, source, NULL));
        dropped("compatible.release", compatible);
    }
    dropped("source.release", source);
    if (same) {
        drawn("orphan", same);
    }
    dropped("sibling.shared", stranger);
    dropped("sibling.release", sibling);
    dropped("far.release", far);
    dropped("again.release", again);
    dropped("nothing.release", zero);
    dropped("dense.release", dpi);
    dropped("same.release", same);
}

static void surfaces(void) {
    static const DWORD plain[4] = {BGRA, PREMULTIPLIED, 0, 0};
    static const DWORD nothing[4] = {0, 0, 0, 0};
    void *other = texture_new(6, 3, BGRA, 0, 0x28, 0);
    void *surface = surface_of(other);
    void *made;
    line("surface.refs", references(surface));
    made = share("surface", context, iid_dxgi_surface, surface, NULL);
    if (made) {
        bitmap_state("surface", made);
        line("  surface refs", references(surface));
        dropped("surface.release", made);
    }
    {
        void *wrapped = share("surface.plain", context, iid_dxgi_surface, surface, plain);
        if (wrapped) {
            bitmap_state("surface.plain", wrapped);
            line("  surface refs", references(surface));
            drawn("surface.drawn", wrapped);
        }
        dropped("surface.plain", wrapped);
        line("surface.after", references(surface));
    }
    dropped("surface.nothing", share("surface.nothing", context, iid_dxgi_surface, surface, nothing));
    share("surface.as.bitmap", context, iid_bitmap, surface, NULL);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, other, D3D9_RELEASE)(other);
}

void entry(void) {
    void *device, *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dshare");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(8, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    {
        static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 3, 0};
        screen = shared("screen", context, surface, properties);
    }
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)screen);
    bitmaps(device);
    surfaces();
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    dropped("screen.release", screen);
    dropped("context.release", context);
    dropped("device.release", device);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dshare");
    ExitProcess(42);
}
