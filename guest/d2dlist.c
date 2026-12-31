/*
 * 装置の文脈の CreateCommandList。描画の呼び出しを記録して Close し、DrawImage で再生した画素を、同じ呼び出しを直接描いた画素と比べる。
 * ずらし、変換、元の所、重ね方、記録の中の Clear、閉じる前後の呼び出しの答えも見る。
 */
#include "d2ddevice.h"
#include "d2dpaint.h"

/* ID2D1CommandList の Close の番号。 */
#define LIST_CLOSE 5
#define CONTEXT_DRAW_IMAGE 83

static void *context, *texture, *screen, *picture_bitmap, *red, *green, *blue;

/* 記録にも直接の描画にも使う描き方。(x, y) だけずらし、拡大 scale で描く。 */
static void scene(float scale, float x, float y) {
    static const float ellipse[4] = {10.0f, 4.0f, 4.0f, 3.0f};
    static const float place[4] = {2.0f, 6.0f, 6.0f, 10.0f};
    transform(context, scale, 0.0f, 0.0f, scale, x, y);
    rectangle(context, 1.0f, 1.0f, 6.0f, 5.0f, red);
    SLOT(CALL2, context, TARGET_FILL_ELLIPSE)(context, (DWORD)ellipse, (DWORD)green);
    draw_bitmap(context, picture_bitmap, place, 1.0f, 0, NULL);
    transform(context, scale, 0.0f, 0.0f, scale, x + 0.5f * scale, y + 0.25f * scale);
    rectangle(context, 7.0f, 8.0f, 13.0f, 11.0f, blue);
    transform(context, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
}

static void under(void) {
    begin(context);
    clear(context, 0.25f, 0.5f, 0.75f, 1.0f);
}

static void done(const char *name) {
    line(name, end(context));
    texture_rows(name, texture, 16, 12, BGRA);
}

static void retarget(void *to) {
    SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)to);
}

/* 記録を一つ作り、clears なら初めに半分透けた色で全てを塗る。 */
static void *recorded(const char *name, int clears) {
    void *list = UNTOUCHED;
    line(name, SLOT(CALL1, context, CONTEXT_CREATE_COMMAND_LIST)(context, (DWORD)&list));
    retarget(list);
    structure("  size", context, TARGET_GET_SIZE, 2);
    structure("  pixels", context, TARGET_GET_PIXEL_SIZE, 2);
    begin(context);
    if (clears) {
        clear(context, 0.5f, 0.0f, 0.0f, 0.5f);
    }
    scene(1.0f, 0.0f, 0.0f);
    line("  record", end(context));
    retarget(screen);
    return list;
}

static void replay(const char *name, void *list, const float *offset, const float *part, DWORD mode, DWORD composite) {
    under();
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)list, (DWORD)offset, (DWORD)part, mode, composite);
    done(name);
}

static void measure(void) {
    static const float offsets[][2] = {{0.0f, 0.0f}, {2.0f, 1.0f}, {0.5f, 0.5f}, {-3.0f, -2.0f}};
    static const float part[4] = {2.0f, 2.0f, 9.0f, 9.0f};
    static const float white[4] = {1.0f, 1.0f, 1.0f, 1.0f};
    static const DWORD pixels[16] = {
        0xFF000000u, 0xFFFFFFFFu, 0xFF000000u, 0xFFFFFFFFu, 0xFFFFFFFFu, 0xFF000000u, 0xFFFFFFFFu, 0xFF000000u,
        0x80400000u, 0x80004000u, 0x80000040u, 0, 0xFF808080u, 0xFF404040u, 0xFF202020u, 0xFF101010u,
    };
    static const DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
    void *list, *cleared, *open;
    DWORD bounds[5];
    line("bitmap", SLOT(CALL6, context, TARGET_CREATE_BITMAP)(context, 4, 4, (DWORD)pixels, 16, (DWORD)properties, (DWORD)&picture_bitmap));
    red = solid(context, 1.0f, 0.0f, 0.0f, 1.0f);
    green = solid(context, 0.0f, 1.0f, 0.0f, 0.5f);
    blue = solid(context, 0.0f, 0.0f, 1.0f, 0.75f);
    SLOT(CALL1, context, CONTEXT_GET_TARGET)(context, (DWORD)&screen);

    under();
    scene(1.0f, 0.0f, 0.0f);
    done("direct");
    under();
    scene(1.0f, 2.0f, 1.0f);
    done("direct.shifted");
    under();
    scene(1.0f, 0.5f, 0.5f);
    done("direct.half");
    under();
    scene(2.0f, -4.0f, -4.0f);
    done("direct.scaled");

    /* 閉じる前の記録を DrawImage すると、その記録は使えなくなる。 */
    open = recorded("open", 0);
    replay("open.replay", open, NULL, NULL, 0, 0);
    line("open.close", SLOT(CALL0, open, LIST_CLOSE)(open));
    replay("open.after", open, NULL, NULL, 0, 0);
    line("open.release", SLOT(CALL0, open, D3D9_RELEASE)(open));
    list = recorded("list", 0);
    line("list.refs", references(list));
    line("close", SLOT(CALL0, list, LIST_CLOSE)(list));
    /* 記録の後でブラシの色を変えても、記録の色が出るか。 */
    SLOT(CALL1, red, SOLID_SET_COLOR)(red, (DWORD)white);
    replay("whole", list, NULL, NULL, 0, 0);
    replay("shifted", list, offsets[1], NULL, 0, 0);
    replay("half", list, offsets[2], NULL, 0, 0);
    replay("half.linear", list, offsets[2], NULL, 1, 0);
    replay("back", list, offsets[3], NULL, 0, 0);
    replay("part", list, offsets[1], part, 0, 0);
    replay("copy", list, NULL, NULL, 0, 1);
    replay("xor", list, NULL, NULL, 0, 8);
    under();
    transform(context, 2.0f, 0.0f, 0.0f, 2.0f, -4.0f, -4.0f);
    SLOT(CALL5, context, CONTEXT_DRAW_IMAGE)(context, (DWORD)list, 0, 0, 0, 0);
    transform(context, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
    done("scaled");

    fill(bounds, 5);
    line("bounds", SLOT(CALL2, context, CONTEXT_GET_IMAGE_LOCAL_BOUNDS)(context, (DWORD)list, (DWORD)bounds));
    words("  box", bounds, 5);

    cleared = recorded("cleared", 1);
    line("cleared.close", SLOT(CALL0, cleared, LIST_CLOSE)(cleared));
    replay("cleared.whole", cleared, NULL, NULL, 0, 0);
    replay("cleared.shifted", cleared, offsets[1], NULL, 0, 0);

    /* 閉じた記録へ描く。 */
    retarget(list);
    begin(context);
    rectangle(context, 0.0f, 0.0f, 4.0f, 4.0f, blue);
    line("closed.draw", end(context));
    retarget(screen);
    replay("closed.after", list, NULL, NULL, 0, 0);

    /* 二度閉じた記録は使えるか。 */
    open = recorded("twice", 0);
    line("twice.close", SLOT(CALL0, open, LIST_CLOSE)(open));
    line("twice.again", SLOT(CALL0, open, LIST_CLOSE)(open));
    replay("twice.replay", open, NULL, NULL, 0, 0);
    line("twice.release", SLOT(CALL0, open, D3D9_RELEASE)(open));
    /* 閉じない記録を放す。 */
    open = recorded("dropped", 0);
    line("dropped.release", SLOT(CALL0, open, D3D9_RELEASE)(open));
    /* 描き先の記録を閉じる。 */
    open = recorded("targeted", 0);
    retarget(open);
    line("targeted.close", SLOT(CALL0, open, LIST_CLOSE)(open));
    begin(context);
    rectangle(context, 0.0f, 0.0f, 4.0f, 4.0f, blue);
    line("targeted.draw", end(context));
    retarget(screen);
    line("targeted.release", SLOT(CALL0, open, D3D9_RELEASE)(open));
    /* 何も描かない記録。 */
    line("empty", SLOT(CALL1, context, CONTEXT_CREATE_COMMAND_LIST)(context, (DWORD)&open));
    line("empty.close", SLOT(CALL0, open, LIST_CLOSE)(open));
    replay("empty.replay", open, NULL, NULL, 0, 0);
    fill(bounds, 5);
    line("empty.bounds", SLOT(CALL2, context, CONTEXT_GET_IMAGE_LOCAL_BOUNDS)(context, (DWORD)open, (DWORD)bounds));
    words("  box", bounds, 5);
    line("empty.release", SLOT(CALL0, open, D3D9_RELEASE)(open));
    line("cleared.release", SLOT(CALL0, cleared, D3D9_RELEASE)(cleared));
    line("list.release", SLOT(CALL0, list, D3D9_RELEASE)(list));
}

void entry(void) {
    void *surface;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    measure_start("d2dlist");
    texture = texture_new(16, 12, BGRA, 0, 0x28, 0);
    surface = surface_of(texture);
    line("context", D2D1CreateDeviceContext(surface, NULL, &context));
    measure();
    release_line("red.release", red);
    release_line("green.release", green);
    release_line("blue.release", blue);
    release_line("picture.release", picture_bitmap);
    release_line("screen.release", screen);
    release_line("context.release", context);
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
    measure_end("d2dlist");
    ExitProcess(42);
}
