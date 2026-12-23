/*
 * Direct2D の図形の塗りと線の、端の場合の画素の縦断シナリオ。
 *
 * 混ぜ方の丸めが分かれる色、縦横の画素の数が 2 の累乗でないビットマップの傾き、始めと終わりの同じ弧、図形の集まりと変換した図形の線、
 * 描画先から遠くはみ出す線を、滑らかさごとに描く。
 */
#include "d2dstroke.h"

static const float tilt[6] = {0.8660254f, 0.5f, -0.5f, 0.8660254f, 6.0f, -3.0f};
static const float uneven[6] = {1.8f, 0.0f, 0.0f, 0.6f, -4.0f, 3.0f};
static const float swapped[6] = {0.0f, 0.7f, 1.4f, 0.0f, 2.0f, -1.0f};
static const float flipped[6] = {-1.0f, 0.0f, 0.0f, 1.0f, 24.0f, 0.0f};
static const float corner[] = {3.0f, 13.0f, 9.0f, 3.0f, 12.5f, 12.0f, 21.0f, 9.0f};
static const float place[4] = {4.0f, 3.0f, 19.0f, 12.0f};
static const float round_shape[4] = {12.0f, 8.0f, 9.0f, 5.0f};

/* 下地の 253 と、残りが 191 / 255 になるブラシで、二つの割り方の丸めが分かれる。 */
static void blends(void) {
    void *thin = solid(target, 0.9f, 0.5f, 0.1f, 64.0f / 255.0f);
    void *sink = NULL, *path = path_new(&sink), *plain;
    DWORD i, mode;
    polygon(sink, corner, 4, FILLED, CLOSED);
    path_close(sink);
    plain = shape_from(FACTORY_CREATE_RECTANGLE_GEOMETRY, place);
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < 9; i++) {
            begin(target);
            clear(target, 253.0f / 255.0f, 253.0f / 255.0f, 253.0f / 255.0f, 1.0f);
            if (i >= 7) {
                matrix_set(tilt);
            }
            switch (i) {
            case 0:
            case 7:
                rectangle(target, 4.3f, 3.0f, 19.0f, 12.6f, thin);
                break;
            case 1:
                ellipse(target, 12.0f, 8.0f, 9.0f, 5.0f, thin);
                break;
            case 2:
                geometry(path, thin);
                break;
            case 3:
                geometry(plain, thin);
                break;
            case 4:
            case 8:
                frame(place, thin, 3.3f, NULL);
                break;
            case 5:
                ring(round_shape, thin, 3.3f, NULL);
                break;
            default:
                trace(path, thin, 3.3f, NULL);
                break;
            }
            identity();
            show("blend", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
    release(plain);
    release(path);
    release(thin);
}

static void pictures(void) {
    static const float whole[4] = {2.0f, 1.0f, 17.5f, 12.0f};
    void *bitmaps[2];
    DWORD i, mode;
    bitmaps[0] = bitmap_from(3, 5, picture, BGRA, PREMULTIPLIED, 96.0f);
    bitmaps[1] = bitmap_from(5, 3, picture, BGRA, PREMULTIPLIED, 96.0f);
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < 4; i++) {
            start();
            matrix_set(tilt);
            draw_bitmap(target, bitmaps[i & 1], whole, i < 2 ? 1.0f : 0.75f, i < 2 ? NEAREST : LINEAR, NULL);
            identity();
            show("picture", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
    release(bitmaps[0]);
    release(bitmaps[1]);
}

static void both(const char *name, void *shape, float width, void *style, const float *matrix) {
    DWORD mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        start();
        if (matrix != NULL) {
            matrix_set(matrix);
        }
        trace(shape, half, width, style);
        identity();
        show(name, end(target));
    }
    smoothing(PER_PRIMITIVE);
}

static void returned(void) {
    void *sink = NULL, *path = path_new(&sink);
    figure(sink, 6.0f, 8.0f, FILLED);
    arc(sink, 6.0f, 8.0f, 5.0f, 3.0f, 0.0f, 1, 1);
    line_to(sink, 12.0f, 3.0f);
    arc(sink, 12.0f, 3.0f, 0.0f, 3.0f, 30.0f, 0, 0);
    line_to(sink, 18.0f, 12.0f);
    finish(sink, CLOSED);
    path_close(sink);
    start();
    geometry(path, opaque);
    show("arc.returned", end(target));
    both("arc.returned.line", path, 1.5f, NULL, NULL);
    release(path);
}

static void *group(DWORD mode, void **members, DWORD count) {
    void *made = NULL;
    SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, mode, (DWORD)members, count, (DWORD)&made);
    return made;
}

static void groups(void) {
    static const float small[4] = {8.0f, 5.0f, 22.0f, 14.0f};
    static const float star[] = {12.0f, 0.5f, 17.0f, 15.0f, 3.5f, 5.5f, 20.5f, 5.5f, 7.0f, 15.0f};
    static const float *matrices[4] = {tilt, uneven, swapped, flipped};
    void *members[3], *pair[2], *inner, *outer, *sink = NULL, *moved;
    void *cut = style_from(0, 0, 0, 1, 10.0f, 0, 0.0f, NULL, 0);
    void *dots = style_from(1, 2, 3, 0, 10.0f, 3, 0.5f, NULL, 0);
    DWORD i;
    members[0] = shape_from(FACTORY_CREATE_RECTANGLE_GEOMETRY, place);
    members[1] = shape_from(FACTORY_CREATE_ELLIPSE_GEOMETRY, round_shape);
    members[2] = path_new(&sink);
    SLOT(CALL1, sink, SINK_SET_FILL_MODE)(sink, WINDING);
    polygon(sink, star, 5, FILLED, CLOSED);
    path_close(sink);
    for (i = 0; i < 4; i++) {
        inner = group(i & 1, members, 3);
        pair[0] = inner;
        pair[1] = shape_from(FACTORY_CREATE_RECTANGLE_GEOMETRY, small);
        outer = group(i >> 1, pair, 2);
        start();
        geometry(outer, opaque);
        show("group.nested", end(target));
        release(outer);
        release(pair[1]);
        release(inner);
    }
    inner = group(ALTERNATE, members, 3);
    both("group.line", inner, 1.5f, NULL, NULL);
    both("group.dots", inner, 1.5f, dots, NULL);
    release(inner);
    inner = group(WINDING, members, 1);
    both("group.single", inner, 1.5f, cut, NULL);
    release(inner);
    for (i = 0; i < 4; i++) {
        moved = transformed_from(members[0], matrices[i]);
        both("moved.rectangle", moved, 1.5f, NULL, NULL);
        both("moved.rectangle.cut", moved, 2.5f, cut, NULL);
        both("moved.rectangle.dots", moved, 1.5f, dots, i == 0 ? uneven : NULL);
        release(moved);
        moved = transformed_from(members[1], matrices[i]);
        both("moved.ellipse", moved, 1.5f, NULL, NULL);
        release(moved);
        both("placed.rectangle.cut", members[0], 2.5f, cut, matrices[i]);
        both("placed.ellipse.dots", members[1], 1.5f, dots, matrices[i]);
        both("placed.path", members[2], 1.5f, NULL, matrices[i]);
    }
    for (i = 0; i < 3; i++) {
        release(members[i]);
    }
    release(cut);
    release(dots);
}

/* 描画先から遠くはみ出す線。 */
static void far(void) {
    static const float sizes[] = {60.0f, 5000.0f, 70000.0f, 600000.0f, 5000000.0f, 9000000.0f, 100000000.0f};
    DWORD i, mode, turn;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
            float size = sizes[i], box[4], spread[4], points[6];
            void *sink = NULL, *path = path_new(&sink);
            box[0] = 5.0f;
            box[1] = 4.0f;
            box[2] = size;
            box[3] = size;
            spread[0] = 12.0f - size;
            spread[1] = 8.0f;
            spread[2] = size;
            spread[3] = size;
            points[0] = -size;
            points[1] = 3.0f;
            points[2] = size;
            points[3] = 11.0f;
            points[4] = 4.0f;
            points[5] = size;
            polygon(sink, points, 3, FILLED, OPEN);
            path_close(sink);
            for (turn = 0; turn < 2; turn++) {
                start();
                if (turn != 0) {
                    matrix_set(tilt);
                }
                frame(box, half, 2.0f, NULL);
                show("far.frame", end(target));
                start();
                ring(spread, half, 2.0f, NULL);
                show("far.ring", end(target));
                start();
                trace(path, half, 2.0f, NULL);
                show("far.trace", end(target));
                start();
                frame(place, half, size, NULL);
                show("far.width", end(target));
                identity();
            }
            release(path);
        }
    }
    smoothing(PER_PRIMITIVE);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    shape_start("d2dedge");
    blends();
    pictures();
    returned();
    groups();
    far();
    shape_end("d2dedge");
    ExitProcess(42);
}
