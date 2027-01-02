/*
 * 装置の文脈の描く先が TARGET のビットマップのときの CopyFromRenderTarget。面を持たないビットマップ、他の TARGET の
 * ビットマップ、CPU で読むビットマップに写し、写した画素を読む。
 */
#include "d2ddevice.h"

static void *context;
static void *first, *second, *plain, *reader;

static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
static const DWORD green[4] = {ZERO, 0x3F800000u, ZERO, 0x3F800000u};
static const DWORD blue[4] = {ZERO, ZERO, 0x3F800000u, 0x3F800000u};
static const DWORD corner[4] = {ZERO, ZERO, 0x40000000u, 0x3F800000u};
static const DWORD moved_to[2] = {1, 1};
static const DWORD top_row[4] = {0, 0, 3, 1};

static void read(const char *name, void *from) {
    DWORD rect[2] = {0, 0};
    const DWORD *bits;
    DWORD x;
    line(name, SLOT(CALL3, reader, BITMAP_COPY_FROM_BITMAP)(reader, 0, (DWORD)from, 0));
    line("  map", SLOT(CALL2, reader, BITMAP_MAP)(reader, 1, (DWORD)rect));
    bits = (const DWORD *)rect[1];
    for (x = 0; x < 8; x++) line("  pixel", bits[x]);
    line("  unmap", SLOT(CALL0, reader, BITMAP_UNMAP)(reader));
}

static void taken(const char *name, void *to, const DWORD *at, const DWORD *source) {
    line(name, SLOT(CALL3, to, BITMAP_COPY_FROM_RENDER_TARGET)(to, (DWORD)at, (DWORD)context, (DWORD)source));
}

static void cleared(const DWORD *color) {
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)color);
}

static void aimed(void *bitmap) {
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
}

void entry(void) {
    static const DWORD target_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    static const DWORD reader_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 6, 0};
    static const DWORD plain_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    void *device;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2doffrender");
    device = device_new();
    context = context_new(device, 0);
    line("first", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)target_properties, (DWORD)&first));
    line("second", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)target_properties, (DWORD)&second));
    line("plain", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)plain_properties, (DWORD)&plain));
    line("reader", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)reader_properties, (DWORD)&reader));

    aimed(first);
    begin(context);
    cleared(red);
    SLOT(CALL2, context, TARGET_PUSH_AXIS_ALIGNED_CLIP)(context, (DWORD)corner, 0);
    cleared(green);
    taken("clipped", plain, 0, 0);
    SLOT(CALL0, context, TARGET_POP_AXIS_ALIGNED_CLIP)(context);
    taken("plain", plain, 0, 0);
    taken("second", second, moved_to, top_row);
    taken("reader.direct", reader, 0, 0);
    taken("itself", first, 0, 0);
    cleared(blue);
    line("drawn", end(context));
    read("plain.read", plain);
    read("second.read", second);
    read("first.read", first);
    {
        DWORD rect[2] = {0, 0};
        const DWORD *bits;
        DWORD x;
        aimed(first);
        taken("reader.outside", reader, 0, 0);
        line("  map", SLOT(CALL2, reader, BITMAP_MAP)(reader, 1, (DWORD)rect));
        bits = (const DWORD *)rect[1];
        for (x = 0; x < 8; x++) line("  pixel", bits[x]);
        line("  unmap", SLOT(CALL0, reader, BITMAP_UNMAP)(reader));
    }
    aimed(NULL);
    taken("no.target", plain, 0, 0);
    release_line("plain.release", plain);
    release_line("reader.release", reader);
    release_line("first.release", first);
    release_line("second.release", second);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2doffrender");
    ExitProcess(42);
}
