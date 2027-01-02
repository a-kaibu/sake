/*
 * 画像の範囲 (GetImageLocalBounds・GetImageWorldBounds)と ID2D1DrawingStateBlock1。
 */
#include "d2ddevice.h"

#define CONTEXT_DRAW_IMAGE 83
#define FACTORY1_CREATE_DRAWING_STATE_BLOCK1 20
#define BLOCK_GET_DESCRIPTION1 8
#define BLOCK_SET_DESCRIPTION1 9
#define LIST_CLOSE 5

static void *context;

static void bounds(const char *name, void *image) {
    DWORD got[4];
    put(name);
    put("\r\n");
    fill(got, 4);
    line("  local", SLOT(CALL2, context, CONTEXT_GET_IMAGE_LOCAL_BOUNDS)(context, (DWORD)image, (DWORD)got));
    words("  ", got, 4);
    fill(got, 4);
    line("  world", SLOT(CALL2, context, CONTEXT_GET_IMAGE_WORLD_BOUNDS)(context, (DWORD)image, (DWORD)got));
    words("  ", got, 4);
}

static void all(const char *name, void *bitmap, void *crop, void *flood, void *list) {
    put(name);
    put("\r\n");
    bounds("bitmap", bitmap);
    if (crop)
        bounds("crop", crop);
    bounds("flood", flood);
    bounds("list", list);
}

static void *effect(const DWORD *clsid) {
    void *made = NULL;
    line("effect", SLOT(CALL2, context, CONTEXT_CREATE_EFFECT)(context, (DWORD)clsid, (DWORD)&made));
    return made;
}

static void *output(void *from) {
    void *image = NULL;
    SLOT(CALL1, from, EFFECT_GET_OUTPUT)(from, (DWORD)&image);
    return image;
}

static void images(void) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 0, 0};
    static const DWORD dense[6] = {BGRA, PREMULTIPLIED, 0x43400000u, 0x43400000u, 0, 0};
    static const DWORD crop_id[4] = {0xE23F7110u, 0x43240E9Au, 0x2C6A47AFu, 0x5BF3460Cu};
    static const DWORD flood_id[4] = {0x61C23C20u, 0x4D8EAE69u, 0x0750CF94u, 0xF238F68Du};
    static const DWORD matrix[6] = {0x40000000u, ZERO, ZERO, 0x40400000u, 0x41200000u, 0x41A00000u};
    static const DWORD turned[6] = {ZERO, 0x3F800000u, 0xBF800000u, ZERO, ZERO, ZERO};
    static const DWORD identity[6] = {ONE, ZERO, ZERO, ONE, ZERO, ZERO};
    static const DWORD rect[4] = {0x3F800000u, ZERO, 0x40400000u, 0x40000000u};
    static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
    static const DWORD fill_rect[4] = {0x3FC00000u, 0x40000000u, 0x40A00000u, 0x40C00000u};
    static const DWORD second_rect[4] = {0xC0000000u, 0x40400000u, 0x3F800000u, 0x41000000u};
    void *bitmap = NULL, *fine = NULL, *crop, *flood, *list = NULL, *brush = NULL, *cropped, *flooded;
    line("bitmap", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)properties, (DWORD)&bitmap));
    line("fine", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)dense, (DWORD)&fine));
    crop = effect(crop_id);
    SLOT(CALL3, crop, EFFECT_SET_INPUT)(crop, 0, (DWORD)bitmap, 1);
    line("crop.set", SLOT(CALL4, crop, EFFECT_SET_VALUE)(crop, 0, 0, (DWORD)rect, 16));
    cropped = output(crop);
    flood = effect(flood_id);
    flooded = output(flood);
    line("list", SLOT(CALL1, context, CONTEXT_CREATE_COMMAND_LIST)(context, (DWORD)&list));
    line("brush", SLOT(CALL3, context, TARGET_CREATE_SOLID_COLOR_BRUSH)(context, (DWORD)red, 0, (DWORD)&brush));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)list);
    begin(context);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)fill_rect, (DWORD)brush);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)second_rect, (DWORD)brush);
    line("recorded", end(context));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    line("close", SLOT(CALL0, list, LIST_CLOSE)(list));

    line("list.closed", references(list));
    all("plain", bitmap, cropped, flooded, list);
    line("list.measured", references(list));
    bounds("fine", fine);
    SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)matrix);
    all("moved", bitmap, cropped, flooded, list);
    SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)turned);
    all("turned", bitmap, cropped, flooded, list);
    SLOT(CALL1, context, TARGET_SET_TRANSFORM)(context, (DWORD)identity);
    SLOT(CALL2, context, TARGET_SET_DPI)(context, DOTS144, DOTS144);
    all("dense.target", bitmap, NULL, flooded, list);
    bounds("fine", fine);
    SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, 1);
    all("pixels", bitmap, cropped, flooded, list);
    bounds("fine", fine);
    SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, 0);
    SLOT(CALL2, context, TARGET_SET_DPI)(context, 0x42C00000u, 0x42C00000u);

    line("list.end", references(list));
    release_line("brush.release", brush);
    release_line("list.release", list);
    release_line("flooded.release", flooded);
    release_line("flood.release", flood);
    release_line("cropped.release", cropped);
    release_line("crop.release", crop);
    release_line("fine.release", fine);
    release_line("bitmap.release", bitmap);
}

/* 記録の参照が、閉じる時と描く先を替える時にどう変わるか。leave は閉じる前に描く先を替えるか (0 は替えない、1 は無し、2 は面)、
   draws は記録に描くか。 */
static void pins(const char *name, void *brush, void *screen, int leave, int draws) {
    static const DWORD rect[4] = {ZERO, ZERO, ONE, ONE};
    void *list = NULL;
    put(name);
    put("\r\n");
    SLOT(CALL1, context, CONTEXT_CREATE_COMMAND_LIST)(context, (DWORD)&list);
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)list);
    if (draws) {
        begin(context);
        SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)rect, (DWORD)brush);
        line("  recorded", end(context));
    }
    line("  set", references(list));
    if (leave)
        SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, leave == 1 ? 0 : (DWORD)screen);
    line("  left", references(list));
    line("  close", SLOT(CALL0, list, LIST_CLOSE)(list));
    line("  closed", references(list));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)screen);
    line("  screen", references(list));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    line("  none", references(list));
    release_line("  release", list);
}

/* 記録の参照を Close の後で放すのがいつかを測る。before は Close の前に面へ描くか。 */
static void freed(const char *name, void *brush, void *screen, int before) {
    static const DWORD rect[4] = {ZERO, ZERO, ONE, ONE};
    void *list = NULL;
    put(name);
    put("\r\n");
    SLOT(CALL1, context, CONTEXT_CREATE_COMMAND_LIST)(context, (DWORD)&list);
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)list);
    begin(context);
    SLOT(CALL2, context, TARGET_FILL_RECTANGLE)(context, (DWORD)rect, (DWORD)brush);
    line("  recorded", end(context));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)screen);
    if (before) {
        begin(context);
        line("  drawn", end(context));
        line("  after.drawn", references(list));
    }
    line("  close", SLOT(CALL0, list, LIST_CLOSE)(list));
    line("  closed", references(list));
    begin(context);
    line("  begun", references(list));
    line("  ended", end(context));
    line("  after.end", references(list));
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
    release_line("  release", list);
}

static void lists(void) {
    static const DWORD properties[6] = {BGRA, PREMULTIPLIED, 0, 0, 1, 0};
    static const DWORD red[4] = {0x3F800000u, ZERO, ZERO, 0x3F800000u};
    void *brush = NULL, *screen = NULL;
    SLOT(CALL3, context, TARGET_CREATE_SOLID_COLOR_BRUSH)(context, (DWORD)red, 0, (DWORD)&brush);
    line("screen", SLOT(CALL6, context, CONTEXT_CREATE_BITMAP)(context, 4, 2, 0, 0, (DWORD)properties, (DWORD)&screen));
    pins("null", brush, screen, 1, 1);
    pins("bitmap.left", brush, screen, 2, 1);
    pins("kept", brush, screen, 0, 1);
    pins("null.empty", brush, screen, 1, 0);
    pins("bitmap.empty", brush, screen, 2, 0);
    freed("freed", brush, screen, 0);
    freed("drawn.first", brush, screen, 1);
    release_line("screen.release", screen);
    release_line("brush.release", brush);
}

static void described(const char *name, void *block) {
    DWORD got[16];
    put(name);
    put("\r\n");
    fill(got, 16);
    SLOT(CALL1, block, BLOCK_GET_DESCRIPTION)(block, (DWORD)got);
    words("  desc", got, 13);
    fill(got, 16);
    SLOT(CALL1, block, BLOCK_GET_DESCRIPTION1)(block, (DWORD)got);
    words("  desc1", got, 15);
}

static void modes(const char *name) {
    put(name);
    put("\r\n");
    line("  blend", SLOT(CALL0, context, CONTEXT_GET_PRIMITIVE_BLEND)(context));
    line("  unit", SLOT(CALL0, context, CONTEXT_GET_UNIT_MODE)(context));
    line("  antialias", SLOT(CALL0, context, TARGET_GET_ANTIALIAS_MODE)(context));
}

static void blocks(void) {
    static const DWORD first[14] = {1, 2, 3, 4, 5, 6, ONE, ZERO, ZERO, ONE, ONE, ONE, 1, 1};
    static const DWORD odd[14] = {7, 8, 9, 10, 11, 12, ONE, ZERO, ZERO, ONE, ZERO, ZERO, 9, 5};
    static const DWORD blended[14] = {0, 0, 0, 0, 0, 0, ONE, ZERO, ZERO, ONE, ZERO, ZERO, 9, 0};
    static const DWORD united[14] = {0, 0, 0, 0, 0, 0, ONE, ZERO, ZERO, ONE, ZERO, ZERO, 0, 5};
    static const DWORD second[14] = {0, 1, 13, 14, 15, 16, ONE, ZERO, ZERO, ONE, ZERO, ZERO, 2, 0};
    static const DWORD old[12] = {1, 0, 17, 18, 19, 20, ONE, ZERO, ZERO, ONE, ZERO, ZERO};
    void *made = NULL, *plain = NULL, *earlier = NULL, *bad = NULL;
    line("block1", SLOT(CALL3, factory, FACTORY1_CREATE_DRAWING_STATE_BLOCK1)(factory, (DWORD)first, 0, (DWORD)&made));
    described("made", made);
    SLOT(CALL1, made, BLOCK_SET_DESCRIPTION)(made, (DWORD)old);
    described("after.old", made);
    SLOT(CALL1, made, BLOCK_SET_DESCRIPTION1)(made, (DWORD)second);
    described("after.new", made);
    line("block.plain", SLOT(CALL3, factory, FACTORY1_CREATE_DRAWING_STATE_BLOCK1)(factory, 0, 0, (DWORD)&plain));
    described("plain", plain);
    line("block.odd", SLOT(CALL3, factory, FACTORY1_CREATE_DRAWING_STATE_BLOCK1)(factory, (DWORD)odd, 0, (DWORD)&bad));
    line("block.bad.blend", SLOT(CALL3, factory, FACTORY1_CREATE_DRAWING_STATE_BLOCK1)(factory, (DWORD)blended, 0, (DWORD)&bad));
    bad = UNTOUCHED;
    line("block.bad.unit", SLOT(CALL3, factory, FACTORY1_CREATE_DRAWING_STATE_BLOCK1)(factory, (DWORD)united, 0, (DWORD)&bad));
    line("block.bad.out", (DWORD)bad);
    line("block.earlier", SLOT(CALL3, factory, FACTORY_CREATE_DRAWING_STATE_BLOCK)(factory, (DWORD)old, 0, (DWORD)&earlier));
    described("earlier", earlier);

    SLOT(CALL1, context, CONTEXT_SET_PRIMITIVE_BLEND)(context, 1);
    SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, 1);
    SLOT(CALL1, context, TARGET_SET_ANTIALIAS_MODE)(context, 1);
    SLOT(CALL1, context, TARGET_SAVE_DRAWING_STATE)(context, (DWORD)made);
    described("saved", made);
    SLOT(CALL1, context, TARGET_SAVE_DRAWING_STATE)(context, (DWORD)earlier);
    described("saved.earlier", earlier);
    SLOT(CALL1, context, CONTEXT_SET_PRIMITIVE_BLEND)(context, 0);
    SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, 0);
    SLOT(CALL1, context, TARGET_SET_ANTIALIAS_MODE)(context, 0);
    SLOT(CALL1, context, TARGET_RESTORE_DRAWING_STATE)(context, (DWORD)made);
    modes("restored");
    SLOT(CALL1, context, CONTEXT_SET_PRIMITIVE_BLEND)(context, 2);
    SLOT(CALL1, context, CONTEXT_SET_UNIT_MODE)(context, 0);
    SLOT(CALL1, context, TARGET_RESTORE_DRAWING_STATE)(context, (DWORD)plain);
    modes("restored.plain");
    release_line("earlier.release", earlier);
    release_line("block.release", made);
}

void entry(void) {
    void *device;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dbounds");
    device = device_new();
    context = context_new(device, 0);
    images();
    blocks();
    lists();
    release_line("context.release", context);
    release_line("device.release", device);
    measure_end("d2dbounds");
    ExitProcess(42);
}
