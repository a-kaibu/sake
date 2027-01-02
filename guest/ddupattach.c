/*
 * 付いた面のある面の DuplicateSurface: 深度の面を付けた面、その深度の面、Flip の連鎖の先頭と裏の面、ミップマップの上の段と下の段。
 * 写しの説明、付いた面、画素を共有するかを測る。
 */
#include "out.h"
#include "ddraw.h"

static const GUID IID_DD7 = {0x15e65ec0, 0x3b9c, 0x11d2, {0xb9, 0x2f, 0x00, 0x60, 0x97, 0x97, 0xea, 0x5b}};

static void zero_bytes(void *bytes, DWORD len) {
    DWORD i;
    for (i = 0; i < len; i++) ((BYTE *)bytes)[i] = 0;
}

static void word(const char *name, DWORD value) {
    put(" ");
    put(name);
    put("=");
    put_hex(value);
}

static DWORD refs(SURFACE *surface) {
    surface->vtbl->add_ref(surface);
    return surface->vtbl->release(surface);
}

static void shape(const char *name, SURFACE *surface) {
    DDSURFACEDESC2 d;
    put(name);
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    word("desc", (DWORD)surface->vtbl->get_surface_desc(surface, &d));
    word("flags", d.flags);
    word("width", d.width);
    word("height", d.height);
    word("pitch", (DWORD)d.pitch);
    word("backs", d.back_buffer_count);
    word("caps", d.caps.caps);
    word("caps2", d.caps.caps2);
    word("refs", refs(surface));
    put("\r\n");
}

/* 面に付いた面を、能力 `caps` で尋ねた答え。 */
static void attached(SURFACE *surface, const char *name, DWORD caps) {
    DDSCAPS2 wanted = {0, 0, 0, 0};
    SURFACE *found = NULL;
    HRESULT hr;
    wanted.caps = caps;
    hr = surface->vtbl->get_attached_surface(surface, &wanted, &found);
    put(name);
    word("attached", (DWORD)hr);
    if (hr == 0 && found != NULL) {
        shape("", found);
        found->vtbl->release(found);
    } else {
        put("\r\n");
    }
}

static DWORD first_word(SURFACE *surface, DWORD *value) {
    DDSURFACEDESC2 d;
    HRESULT hr;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    hr = surface->vtbl->lock(surface, NULL, &d, 1, NULL);
    if (hr == 0) {
        if (value != NULL) {
            *(volatile WORD *)d.surface = (WORD)*value;
        }
        hr = (HRESULT)*(volatile WORD *)d.surface;
        surface->vtbl->unlock(surface, NULL);
    }
    return (DWORD)hr;
}

static void duplicated(DD *dd, const char *name, SURFACE *surface) {
    SURFACE *copy = NULL;
    HRESULT hr;
    DWORD value = 0x1234;
    put(name);
    word("dup", (DWORD)(hr = dd->vtbl->duplicate_surface(dd, surface, &copy)));
    put("\r\n");
    if (hr != 0 || copy == NULL) {
        return;
    }
    shape("source", surface);
    shape("copy", copy);
    attached(copy, "copy back", 4);
    attached(copy, "copy z", 0x20000);
    attached(copy, "copy level", 0x400000);
    put("shared");
    word("wrote", first_word(surface, &value));
    word("source", first_word(surface, NULL));
    put(" copy");
    word("read", first_word(copy, NULL));
    put("\r\n");
    word("release", copy->vtbl->release(copy));
    shape("after", surface);
}

static SURFACE *made(DD *dd, DWORD flags, DWORD caps, DWORD caps2, DWORD extra, DWORD side) {
    DDSURFACEDESC2 d;
    SURFACE *surface = NULL;
    zero_bytes(&d, sizeof d);
    d.size = sizeof d;
    d.flags = flags | 0x1007;
    d.width = side;
    d.height = side;
    d.back_buffer_count = extra;
    d.caps.caps = caps;
    d.caps.caps2 = caps2;
    d.format.size = sizeof d.format;
    if ((caps & 0x20000) != 0) {
        d.format.flags = 0x400;
        d.format.bit_count = 16;
        d.format.green_mask = 0xffff;
    } else {
        d.format.flags = 0x40;
        d.format.bit_count = 16;
        d.format.red_mask = 0xf800;
        d.format.green_mask = 0x07e0;
        d.format.blue_mask = 0x001f;
    }
    word("create", (DWORD)dd->vtbl->create_surface(dd, &d, &surface, NULL));
    put("\r\n");
    return surface;
}

void entry(void) {
    DD *dd = NULL;
    SURFACE *target;
    SURFACE *depth;
    SURFACE *chain;
    SURFACE *mips;
    SURFACE *found = NULL;
    DDSCAPS2 wanted = {0, 0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("ddupattach: start\r\n");
    line("createex", (DWORD)DirectDrawCreateEx(NULL, (void **)&dd, &IID_DD7, NULL));
    line("coop", (DWORD)dd->vtbl->set_cooperative_level(dd, NULL, 8));
    target = made(dd, 0, 0x2040 | 0x800, 0, 0, 16);
    depth = made(dd, 0, 0x20000 | 0x800, 0, 0, 16);
    line("attach", (DWORD)target->vtbl->add_attached_surface(target, depth));
    duplicated(dd, "with depth", target);
    duplicated(dd, "attached depth", depth);
    chain = made(dd, 0x20, 0x40 | 0x10 | 0x8 | 0x800, 0, 2, 16);
    if (chain != NULL) {
        duplicated(dd, "chain front", chain);
        wanted.caps = 4;
        if (chain->vtbl->get_attached_surface(chain, &wanted, &found) == 0) {
            duplicated(dd, "back buffer", found);
            found->vtbl->release(found);
        }
    }
    mips = made(dd, 0x20000, 0x1000 | 0x400000 | 0x8 | 0x800, 0, 3, 16);
    if (mips != NULL) {
        duplicated(dd, "mip top", mips);
        wanted.caps = 0x400000;
        if (mips->vtbl->get_attached_surface(mips, &wanted, &found) == 0) {
            duplicated(dd, "mip level", found);
            found->vtbl->release(found);
        }
    }
    put("ddupattach: exit\r\n");
    ExitProcess(42);
}
