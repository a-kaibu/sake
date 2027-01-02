/*
 * 装置の文脈の CreateBitmap1 で、元の画素を渡した TARGET のビットマップと、BGRA の透けを無いことにした TARGET、
 * RGBA の TARGET を作り、CPU で読むビットマップに写して画素を読む。
 */
#include "d2ddevice.h"

#define RGBA 28
#define IGNORED 3

static void *context;
static void *reader;

static const DWORD pixels[12] = {
    0xFF102030u, 0x80402000u, 0xFF708090u, 0x00000000u, 0x11111111u, 0x22222222u,
    0xFFA0B0C0u, 0xFFD0E0F0u, 0x40101010u, 0x800000FFu, 0x33333333u, 0x44444444u,
};
static const DWORD half[4] = {0x3F800000u, ZERO, ZERO, 0x3F000000u};

static void read(const char *name, void *from) {
    DWORD rect[2] = {0, 0};
    const DWORD *bits;
    DWORD x;
    line(name, SLOT(CALL3, reader, BITMAP_COPY_FROM_BITMAP)(reader, 0, (DWORD)from, 0));
    line("  map", SLOT(CALL2, reader, BITMAP_MAP)(reader, 1, (DWORD)rect));
    bits = (const DWORD *)rect[1];
    if (bits == NULL) return;
    for (x = 0; x < 8; x++) line("  pixel", bits[x]);
    line("  unmap", SLOT(CALL0, reader, BITMAP_UNMAP)(reader));
}

static void made(const char *name, DWORD format, DWORD alpha, const DWORD *from, DWORD pitch) {
    DWORD properties[6] = {0, 0, 0, 0, 1, 0};
    DWORD size[2] = {0, 0};
    void *bitmap = NULL;
    HRESULT hr;
    properties[0] = format;
    properties[1] = alpha;
    hr = SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, (DWORD)from, pitch, (DWORD)properties, (DWORD)&bitmap);
    line(name, hr);
    if (hr != 0) return;
    SLOT(CALL1, bitmap, BITMAP_GET_PIXEL_SIZE)(bitmap, (DWORD)size);
    line("  width", size[0]);
    if (format == BGRA && alpha == PREMULTIPLIED) read("  first", bitmap);
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
    begin(context);
    SLOT(CALL2, context, TARGET_PUSH_AXIS_ALIGNED_CLIP)(context, (DWORD)(DWORD[4]){ZERO, ZERO, 0x40000000u, 0x3F800000u}, 0);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)half);
    SLOT(CALL0, context, TARGET_POP_AXIS_ALIGNED_CLIP)(context);
    line("  drawn", end(context));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    if (format == BGRA && alpha == PREMULTIPLIED) read("  after", bitmap);
    release_line("  release", bitmap);
}

void entry(void) {
    static const DWORD reader_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 6, 0};
    void *device;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dseed");
    device = device_new();
    context = context_new(device, 0);
    line("reader", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)reader_properties, (DWORD)&reader));
    made("seeded", BGRA, PREMULTIPLIED, pixels, 24);
    made("seeded.narrow", BGRA, PREMULTIPLIED, pixels, 16);
    made("ignored", BGRA, IGNORED, pixels, 24);
    made("ignored.empty", BGRA, IGNORED, 0, 0);
    made("rgba", RGBA, PREMULTIPLIED, pixels, 24);
    made("rgba.empty", RGBA, PREMULTIPLIED, 0, 0);
    made("no.pitch", BGRA, PREMULTIPLIED, pixels, 0);
    release_line("reader.release", reader);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dseed");
    ExitProcess(42);
}
