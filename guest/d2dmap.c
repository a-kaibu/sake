/*
 * 装置の文脈の CPU で読むビットマップ (CPU_READ | CANNOT_DRAW)。TARGET のビットマップから写して Map で読む。
 * 作り方、写し方、Map と Unmap の答え、誤った使い方の答えを書く。
 */
#include "d2ddevice.h"

#define MAP_READ 1
#define MAP_WRITE 2
#define MAP_DISCARD 4

static void *context;
static void *first, *reader, *plain, *screen, *texture;

static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
static const DWORD pixels[8] = {
    0xFF102030u, 0x80402000u, 0xFF708090u, 0x00000000u,
    0xFFA0B0C0u, 0xFFD0E0F0u, 0x40101010u, 0xFF0000FFu,
};
static const DWORD moved_to[2] = {1, 1};
static const DWORD top_row[4] = {0, 0, 3, 1};

static void aimed(void *bitmap) {
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)bitmap);
}

static void mapped(const char *name, void *bitmap, DWORD options) {
    DWORD rect[2] = {0x11111111u, 0x22222222u};
    const DWORD *bits;
    DWORD x, y;
    HRESULT hr = SLOT(CALL2, bitmap, BITMAP_MAP)(bitmap, options, (DWORD)rect);
    line(name, hr);
    if (hr != 0) {
        line("  rect.pitch", rect[0]);
        line("  rect.bits.null", rect[1] == 0);
        return;
    }
    line("  pitch.fits", rect[0] >= 16);
    line("  pitch.low", rect[0] & 15);
    bits = (const DWORD *)rect[1];
    for (y = 0; y < 2; y++) {
        for (x = 0; x < 4; x++) line("  pixel", bits[y * (rect[0] / 4) + x]);
    }
}

static void unmapped(const char *name, void *bitmap) {
    line(name, SLOT(CALL0, bitmap, BITMAP_UNMAP)(bitmap));
}

static void copied(const char *name, void *to, const DWORD *at, void *from, const DWORD *source) {
    line(name, SLOT(CALL3, to, BITMAP_COPY_FROM_BITMAP)(to, (DWORD)at, (DWORD)from, (DWORD)source));
}

/* Map した画素が、その後の写しで変わるか。 */
static void held(void) {
    DWORD rect[2] = {0, 0};
    const DWORD *bits;
    DWORD x;
    copied("held.filled", reader, 0, plain, 0);
    line("held.map", SLOT(CALL2, reader, BITMAP_MAP)(reader, MAP_READ, (DWORD)rect));
    copied("held.copy", reader, 0, first, 0);
    bits = (const DWORD *)rect[1];
    for (x = 0; x < 4; x++) line("  kept", bits[x]);
    unmapped("held.unmap", reader);
    mapped("held.remap", reader, MAP_READ);
    unmapped("held.unmap.again", reader);
}

/* 幅の違うビットマップの一行のバイト数。 */
static void widths(void) {
    static const DWORD reader_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 6, 0};
    static const DWORD sizes[] = {1, 3, 5, 16, 17, 100, 257};
    DWORD i, rect[2];
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        void *made = NULL;
        line("width", sizes[i]);
        line("  made", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, sizes[i], 3, 0, 0, (DWORD)reader_properties, (DWORD)&made));
        line("  map", SLOT(CALL2, made, BITMAP_MAP)(made, MAP_READ, (DWORD)rect));
        line("  pitch", rect[0]);
        unmapped("  unmap", made);
        release_line("  release", made);
    }
}

void entry(void) {
    static const DWORD target_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    static const DWORD reader_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 6, 0};
    static const DWORD plain_properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    void *device, *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dmap");
    device = device_new();
    context = context_new(device, 0);
    texture = texture_new(8, 4, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    screen = shared("screen", context, surface, target_properties);
    line("first", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, (DWORD)pixels, 16, (DWORD)target_properties, (DWORD)&first));
    line("reader", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)reader_properties, (DWORD)&reader));
    line("plain", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, (DWORD)pixels, 16, (DWORD)plain_properties, (DWORD)&plain));

    mapped("map.fresh", reader, MAP_READ);
    unmapped("unmap.fresh", reader);
    unmapped("unmap.again", reader);

    copied("reader from first", reader, 0, first, 0);
    mapped("map.copied", reader, MAP_READ);
    mapped("map.twice", reader, MAP_READ);
    copied("copy while mapped", reader, moved_to, first, top_row);
    unmapped("unmap.copied", reader);

    aimed(first);
    begin(context);
    SLOT(CALL1, context, TARGET_CLEAR)(context, (DWORD)red);
    line("red drawn", end(context));
    aimed(screen);
    copied("reader part", reader, moved_to, first, top_row);
    mapped("map.part", reader, MAP_READ);
    unmapped("unmap.part", reader);

    copied("reader from plain", reader, 0, plain, 0);
    mapped("map.plain", reader, MAP_READ);
    unmapped("unmap.plain", reader);

    line("reader.memory", SLOT(CALL3, reader, BITMAP_COPY_FROM_MEMORY)(reader, 0, (DWORD)pixels, 16));
    mapped("map.memory", reader, MAP_READ);
    unmapped("unmap.memory", reader);

    copied("plain from reader", plain, 0, reader, 0);

    mapped("map.write", reader, MAP_WRITE);
    unmapped("unmap.write", reader);
    mapped("map.none", reader, 0);
    unmapped("unmap.none", reader);
    mapped("map.read.write", reader, MAP_READ | MAP_WRITE);
    unmapped("unmap.read.write", reader);
    mapped("map.discard", reader, MAP_DISCARD);
    unmapped("unmap.discard", reader);
    mapped("map.target", first, MAP_READ);
    unmapped("unmap.target", first);
    mapped("map.plain.bitmap", plain, MAP_READ);
    unmapped("unmap.plain.bitmap", plain);

    begin(context);
    SLOT(CALL5, context, TARGET_DRAW_BITMAP)(context, (DWORD)reader, 0, ONE, 0, 0);
    line("draw reader", end(context));

    held();
    widths();

    aimed(NULL);
    release_line("reader.release", reader);
    release_line("plain.release", plain);
    release_line("first.release", first);
    release_line("screen.release", screen);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dmap");
    ExitProcess(42);
}
