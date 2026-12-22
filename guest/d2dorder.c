/*
 * Direct2D の描く命令が、いつ画素になるかの縦断シナリオ。
 *
 * 誤りで終えた一枚が残した切り抜き、描いている途中の合わせた描画先のビットマップを読み書きした結果、描いた後で書き換えたブラシと
 * ビットマップ、画素の無い描画先を、EndDraw の後のウィンドウの画素で書く。
 */
#include "d2dpaint.h"

/* 閉じていない切り抜きを残して終えた後の、何枚かの画素。 */
static void left_clips(void *brush, void *other) {
    DWORD pass, mode;
    for (mode = 0; mode < 2; mode++) {
        for (pass = 0; pass < 6; pass++) {
            start();
            line("left.start", end(target));
            begin(target);
            clip(3.5f, 2.5f, 15.0f, 11.0f, mode);
            rectangle(target, 0.0f, 0.0f, 10.0f, 7.0f, other);
            if (pass == 5) {
                clip(5.0f, 4.0f, 20.0f, 9.0f, mode);
            }
            if (pass == 4) {
                line("left.flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
            }
            line("left.end", end(target));
            begin(target);
            if (pass == 1) {
                clear(target, 0.0f, 0.0f, 1.0f, 1.0f);
            }
            if (pass == 2) {
                clip(1.0f, 1.0f, 8.0f, 14.0f, mode);
                rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
                unclip();
            }
            if (pass == 3) {
                unclip();
                rectangle(target, 0.0f, 9.0f, 24.0f, 16.0f, brush);
            }
            rectangle(target, 1.0f, 1.0f, 18.0f, 5.0f, brush);
            show("left.second", end(target));
            begin(target);
            rectangle(target, 12.0f, 6.0f, 22.0f, 14.0f, brush);
            show("left.third", end(target));
        }
    }
}

/* 切り抜きを二つ残した後の一枚が、別の誤りで終わったときの切り抜き。 */
static void left_faults(void *brush, void *other) {
    DWORD way, mode;
    for (mode = 0; mode < 2; mode++) {
        for (way = 0; way < 7; way++) {
            start();
            line("two.start", end(target));
            line("two.way", way);
            begin(target);
            if (way < 4) {
                clip(2.5f, 1.5f, 20.0f, 14.0f, mode);
                clip(3.5f, 2.5f, 15.0f, 11.0f, mode);
                line("two.end", end(target));
                begin(target);
            }
            rectangle(target, 0.0f, 0.0f, 10.0f, 7.0f, other);
            if (way == 0) {
                unclip();
            }
            if (way == 1 || way == 3) {
                clip(4.0f, 9.0f, 6.0f, 10.0f, 7);
            }
            if (way == 2) {
                clip(6.5f, 4.5f, 12.0f, 9.0f, mode);
                rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
                unclip();
                unclip();
            }
            if (way >= 4) {
                /* 積んだ切り抜きの中に描いた後の誤りを、EndDraw か Flush が返す。 */
                clip(6.5f, 4.5f, 12.0f, 9.0f, mode);
                rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
                if (way == 6) {
                    clip(2.5f, 1.5f, 20.0f, 7.0f, mode);
                    rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
                }
                clip(4.0f, 9.0f, 6.0f, 10.0f, 7);
            }
            if (way == 3 || way == 5) {
                line("two.flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
                rectangle(target, 0.0f, 12.0f, 24.0f, 16.0f, other);
            }
            line("two.fault", end(target));
            begin(target);
            rectangle(target, 1.0f, 3.0f, 23.0f, 6.0f, brush);
            show("two.next", end(target));
        }
    }
}

/* 切り抜きを積んだまま写そうとした、合わせた描画先のビットマップ。 */
static void clipped_copy(void *brush) {
    static const float size[2] = {12.0f, 8.0f};
    static const float place[4] = {2.0f, 1.0f, 9.0f, 7.0f};
    static const DWORD part[4] = {2, 1, 6, 5};
    void *child = NULL, *image = NULL, *copy = bitmap_from(12, 1, picture, BGRA, PREMULTIPLIED, 96.0f);
    SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, (DWORD)size, 0, 0, 0, (DWORD)&child);
    SLOT(CALL1, child, TARGET_GET_BITMAP)(child, (DWORD)&image);
    begin(child);
    rectangle(child, 1.0f, 2.0f, 9.0f, 4.0f, brush);
    SLOT(CALL2, child, TARGET_PUSH_AXIS_ALIGNED_CLIP)(child, (DWORD)place, PER_PRIMITIVE);
    line("clipped.copy", SLOT(CALL3, copy, BITMAP_COPY_FROM_RENDER_TARGET)(copy, 0, (DWORD)child, 0));
    start();
    draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
    show("clipped.shown", end(target));
    /* 積んだ後で、下の画素を書き換える。 */
    rectangle(child, 0.0f, 0.0f, 12.0f, 3.5f, brush);
    line("clipped.memory", SLOT(CALL3, image, BITMAP_COPY_FROM_MEMORY)(image, (DWORD)part, (DWORD)picture, 16));
    SLOT(CALL0, child, TARGET_POP_AXIS_ALIGNED_CLIP)(child);
    line("clipped.end", end(child));
    start();
    draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
    show("clipped.after", end(target));
    release(copy);
    release(child);
    release(image);
}

/* 誤りの前と後と、誤りを Flush で受け取った後に描く。 */
static void faults(void *brush, void *other) {
    start();
    line("fault.start", end(target));
    begin(target);
    rectangle(target, 1.0f, 1.0f, 6.0f, 6.0f, brush);
    unclip();
    rectangle(target, 8.0f, 1.0f, 14.0f, 6.0f, brush);
    line("fault.flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
    rectangle(target, 16.0f, 1.0f, 22.0f, 6.0f, other);
    show("fault.end", end(target));
    begin(target);
    clip(2.0f, 8.0f, 9.0f, 14.0f, ALIASED);
    /* 知らない滑らかさの切り抜きは、誤りを残すだけで積まない。 */
    clip(4.0f, 9.0f, 6.0f, 10.0f, 7);
    line("fault.clip.flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
    rectangle(target, 0.0f, 9.0f, 24.0f, 12.0f, other);
    show("fault.clip.end", end(target));
    begin(target);
    rectangle(target, 0.0f, 13.0f, 24.0f, 15.0f, brush);
    show("fault.clip.next", end(target));
}

/* 描いた後で、描いた物を書き換える。 */
static void sources(void) {
    static const float green[4] = {0.0f, 1.0f, 0.0f, 1.0f};
    static const float place[4] = {1.0f, 1.0f, 9.0f, 9.0f};
    static const DWORD part[4] = {0, 0, 2, 4};
    static const DWORD black[16] = {0};
    void *brush = solid(target, 1.0f, 0.25f, 0.0f, 1.0f);
    void *bitmap = bitmap_from(4, 4, picture, BGRA, 3, 96.0f);
    start();
    draw_bitmap(target, bitmap, place, 1.0f, NEAREST, NULL);
    line("source.memory", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_MEMORY)(bitmap, (DWORD)part, (DWORD)black, 16));
    rectangle(target, 12.0f, 1.0f, 16.0f, 9.0f, brush);
    SLOT(CALL1, brush, SOLID_SET_COLOR)(brush, (DWORD)green);
    rectangle(target, 18.0f, 1.0f, 22.0f, 9.0f, brush);
    show("source.end", end(target));
    release(bitmap);
    release(brush);
}

/* 描いている途中の合わせた描画先のビットマップを、読み書きする。 */
static void pending(void *brush, void *other) {
    static const float size[2] = {12.0f, 8.0f};
    static const DWORD plain[2] = {BGRA, PREMULTIPLIED};
    static const DWORD part[4] = {2, 1, 6, 5};
    static const float right[4] = {12.0f, 0.0f, 24.0f, 8.0f};
    DWORD way;
    for (way = 0; way < 6; way++) {
        void *child = NULL, *image = NULL, *copy = bitmap_from(4, 4, picture, BGRA, PREMULTIPLIED, 96.0f), *large = NULL;
        DWORD properties[4] = {BGRA, PREMULTIPLIED, 0, 0};
        SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, (DWORD)size, 0, (DWORD)plain, 0, (DWORD)&child);
        SLOT(CALL6, target, TARGET_CREATE_BITMAP)(target, 12, 8, 0, 0, (DWORD)properties, (DWORD)&large);
        SLOT(CALL1, child, TARGET_GET_BITMAP)(child, (DWORD)&image);
        begin(child);
        clear(child, 0.0f, 0.0f, 0.5f, 1.0f);
        line("pending.first", end(child));
        begin(child);
        rectangle(child, 1.0f, 2.0f, 9.0f, 4.0f, brush);
        line("pending.way", way);
        if (way == 0) {
            line("pending.memory", SLOT(CALL3, image, BITMAP_COPY_FROM_MEMORY)(image, (DWORD)part, (DWORD)picture, 16));
        }
        if (way == 1) {
            DWORD at[2] = {2, 1};
            line("pending.bitmap", SLOT(CALL3, image, BITMAP_COPY_FROM_BITMAP)(image, (DWORD)at, (DWORD)copy, 0));
        }
        if (way == 2) {
            line("pending.out", SLOT(CALL3, large, BITMAP_COPY_FROM_BITMAP)(large, 0, (DWORD)image, 0));
        }
        if (way == 3) {
            /* 写される描画先が描いている途中で、写すビットマップも描いている途中の描画先のもの。 */
            begin(target);
            rectangle(target, 0.0f, 0.0f, 24.0f, 3.0f, other);
            line("pending.target", SLOT(CALL3, image, BITMAP_COPY_FROM_RENDER_TARGET)(image, 0, (DWORD)target, 0));
            line("pending.target.end", end(target));
        }
        if (way == 4) {
            /* 描き終えずに解放する。 */
            release(child);
        }
        if (way == 5) {
            clear(child, 0.0f, 0.5f, 0.0f, 1.0f);
            SLOT(CALL0, child, TARGET_POP_AXIS_ALIGNED_CLIP)(child);
            line("pending.fault", SLOT(CALL3, large, BITMAP_COPY_FROM_RENDER_TARGET)(large, 0, (DWORD)child, 0));
        }
        start();
        draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
        draw_bitmap(target, large, right, 1.0f, NEAREST, NULL);
        show("pending.shown", end(target));
        if (way != 4) {
            rectangle(child, 5.0f, 3.0f, 11.0f, 6.0f, other);
            line("pending.end", end(child));
            start();
            draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
            show("pending.after", end(target));
            release(child);
        }
        release(large);
        release(copy);
        release(image);
    }
}

/* 親が描いた後で、合わせた描画先を描き終える。 */
static void between(void *brush) {
    static const float size[2] = {12.0f, 8.0f};
    static const float right[4] = {12.0f, 0.0f, 24.0f, 8.0f};
    void *child = NULL, *image = NULL;
    SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, (DWORD)size, 0, 0, 0, (DWORD)&child);
    SLOT(CALL1, child, TARGET_GET_BITMAP)(child, (DWORD)&image);
    begin(child);
    clear(child, 0.0f, 0.0f, 0.5f, 1.0f);
    line("between.first", end(child));
    start();
    draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
    begin(child);
    rectangle(child, 1.0f, 2.0f, 9.0f, 4.0f, brush);
    line("between.child", end(child));
    draw_bitmap(target, image, right, 1.0f, NEAREST, NULL);
    show("between.end", end(target));
    release(child);
    release(image);
}

/* 画素の無い描画先を見せたときの、ウィンドウの画素。 */
static void empties(void) {
    static const DWORD none[][2] = {{0, 16}, {24, 0}, {0, 0}};
    static const DWORD whole[2] = {24, 16};
    DWORD i;
    for (i = 0; i < 3; i++) {
        line("empty.resize", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)none[i]));
        begin(target);
        clear(target, 0.0f, 1.0f, 0.0f, 1.0f);
        show("empty.end", end(target));
        line("empty.back", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)whole));
        start();
        show("empty.after", end(target));
    }
}

void entry(void) {
    void *brush, *other;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dorder");
    brush = solid(target, 1.0f, 0.25f, 0.0f, 0.75f);
    other = solid(target, 0.0f, 0.75f, 0.25f, 1.0f);
    left_clips(brush, other);
    faults(brush, other);
    sources();
    pending(brush, other);
    between(brush);
    empties();
    left_faults(brush, other);
    clipped_copy(brush);
    release(other);
    release(brush);
    release(target);
    target_end("d2dorder");
    ExitProcess(42);
}
