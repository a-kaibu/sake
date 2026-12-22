/*
 * Direct2D のウィンドウの描画先へ描いた画素の縦断シナリオ。
 *
 * 24 x 16 画素のクライアントの描画先へ描き、EndDraw の後のウィンドウの画素を GetPixel で読んで行ごとに書く (前の行と同じ行は =)。
 * Clear、FillRectangle (単色と線形グラデーション)、DrawBitmap、PushAxisAlignedClip を、滑らかさ・変換・一インチの点の数ごとに描く。
 */
#include "d2dtarget.h"
#include "gdi.h"

IMPORT HDC WINAPI GetDC(HWND hwnd);
IMPORT int WINAPI ReleaseDC(HWND hwnd, HDC dc);

#define WIDE 24
#define TALL 16
#define PER_PRIMITIVE 0u
#define ALIASED 1u
#define NEAREST 0u
#define LINEAR 1u

static void *target;

static DWORD bits(float value) {
    union {
        float value;
        DWORD bits;
    } got;
    got.value = value;
    return got.bits;
}

/* ウィンドウの画素を行ごとに、赤・緑・青の 6 桁で書く。 */
static void show(const char *name, DWORD hr) {
    static const char digits[] = "0123456789ABCDEF";
    static char rows[2][WIDE * 7 + 8];
    HDC dc = GetDC(window);
    int x, y, i, now = 0;
    line(name, hr);
    for (y = 0; y < TALL; y++) {
        char *row = rows[now];
        int same = y > 0;
        for (x = 0; x < WIDE; x++) {
            DWORD color = GetPixel(dc, x, y);
            row[x * 7] = ' ';
            for (i = 0; i < 3; i++) {
                row[x * 7 + 1 + i * 2] = digits[(color >> (i * 8 + 4)) & 15];
                row[x * 7 + 2 + i * 2] = digits[(color >> (i * 8)) & 15];
            }
        }
        row[WIDE * 7] = 0;
        for (i = 0; same && i < WIDE * 7; i++) {
            same = rows[0][i] == rows[1][i];
        }
        put(same ? " =" : row);
        put("\r\n");
        now = 1 - now;
    }
    ReleaseDC(window, dc);
}

static void clear(void *to, float red, float green, float blue, float alpha) {
    float color[4];
    color[0] = red;
    color[1] = green;
    color[2] = blue;
    color[3] = alpha;
    SLOT(CALL1, to, TARGET_CLEAR)(to, (DWORD)color);
}

/* 描き始めて、同じ下地 (0.25, 0.5, 0.75) で塗る。 */
static void start(void) {
    begin(target);
    clear(target, 0.25f, 0.5f, 0.75f, 1.0f);
}

static void *solid(void *from, float red, float green, float blue, float alpha) {
    void *made = NULL;
    float color[4];
    color[0] = red;
    color[1] = green;
    color[2] = blue;
    color[3] = alpha;
    SLOT(CALL3, from, TARGET_CREATE_SOLID_COLOR_BRUSH)(from, (DWORD)color, 0, (DWORD)&made);
    return made;
}

static void rectangle(void *to, float left, float top, float right, float bottom, void *brush) {
    float place[4];
    place[0] = left;
    place[1] = top;
    place[2] = right;
    place[3] = bottom;
    SLOT(CALL2, to, TARGET_FILL_RECTANGLE)(to, (DWORD)place, (DWORD)brush);
}

static void transform(void *to, float xx, float xy, float yx, float yy, float x, float y) {
    float matrix[6];
    matrix[0] = xx;
    matrix[1] = xy;
    matrix[2] = yx;
    matrix[3] = yy;
    matrix[4] = x;
    matrix[5] = y;
    SLOT(CALL1, to, TARGET_SET_TRANSFORM)(to, (DWORD)matrix);
}

static void smoothing(DWORD mode) {
    SLOT(CALL1, target, TARGET_SET_ANTIALIAS_MODE)(target, mode);
}

static void clip(float left, float top, float right, float bottom, DWORD mode) {
    float place[4];
    place[0] = left;
    place[1] = top;
    place[2] = right;
    place[3] = bottom;
    SLOT(CALL2, target, TARGET_PUSH_AXIS_ALIGNED_CLIP)(target, (DWORD)place, mode);
}

static void unclip(void) {
    SLOT(CALL0, target, TARGET_POP_AXIS_ALIGNED_CLIP)(target);
}

static void release(void *object) {
    SLOT(CALL0, object, D3D9_RELEASE)(object);
}

static void clears(void) {
    static const float colors[][4] = {
        {0.0f, 0.0f, 0.0f, 1.0f}, {1.0f, 0.5f, 0.25f, 1.0f}, {1.0f, 0.5f, 0.25f, 0.5f}, {2.0f, -1.0f, 0.3f, 1.0f}, {0.1f, 0.2f, 0.7f, 0.0f}, {0.6f, 0.6f, 0.6f, 3.0f},
    };
    DWORD i;
    for (i = 0; i < sizeof colors / sizeof colors[0]; i++) {
        begin(target);
        SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)colors[i]);
        show("clear", end(target));
    }
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, 0);
    show("clear.null", end(target));
    /* Clear は変換を受けず、切り抜きを受ける。 */
    start();
    transform(target, 0.5f, 0.0f, 0.0f, 0.5f, 3.0f, 2.0f);
    clip(2.0f, 2.0f, 30.0f, 20.0f, ALIASED);
    clear(target, 1.0f, 0.0f, 0.0f, 0.5f);
    unclip();
    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
    show("clear.clip", end(target));
    /* 何も描かない一枚と、下地を塗らずに一部だけ描く一枚。 */
    begin(target);
    show("frame.empty", end(target));
    {
        void *brush = solid(target, 0.0f, 1.0f, 0.0f, 1.0f);
        begin(target);
        rectangle(target, 10.0f, 5.0f, 14.0f, 9.0f, brush);
        show("frame.part", end(target));
        release(brush);
    }
}

static void fills(void) {
    static const float places[][4] = {
        {2.0f, 3.0f, 10.0f, 9.0f}, {2.5f, 3.5f, 10.5f, 9.5f}, {2.25f, 3.75f, 10.6f, 9.1f}, {10.0f, 9.0f, 2.0f, 3.0f}, {-5.0f, -5.0f, 4.3f, 4.7f}, {20.2f, 12.4f, 90.0f, 90.0f},
        {5.1f, 5.1f, 5.4f, 12.0f}, {5.6f, 5.0f, 7.3f, 5.2f}, {4.0f, 4.0f, 4.0f, 9.0f}, {7.4999f, 2.50001f, 12.501f, 6.4995f},
    };
    void *opaque = solid(target, 1.0f, 0.25f, 0.0f, 1.0f);
    void *half = solid(target, 0.9f, 0.3f, 0.1f, 0.4f);
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            start();
            smoothing(mode);
            rectangle(target, places[i][0], places[i][1], places[i][2], places[i][3], opaque);
            rectangle(target, places[i][0] + 6.0f, places[i][1] + 2.0f, places[i][2] + 6.0f, places[i][3] + 2.0f, half);
            show(mode == 0 ? "fill.smooth" : "fill.aliased", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
    /* 透けるブラシの重なり、濃さ、範囲の外の色。 */
    start();
    for (i = 0; i < 6; i++) {
        SLOT(CALL1, half, SOLID_SET_OPACITY)(half, bits(0.3f * (float)i));
        rectangle(target, (float)(i * 4), 0.0f, (float)(i * 4 + 3), 16.0f, half);
    }
    show("fill.opacity", end(target));
    {
        static const float colors[][4] = {{2.0f, -1.0f, 0.5f, 1.0f}, {2.0f, 0.5f, 0.25f, 0.5f}, {0.5f, 0.5f, 0.5f, 2.0f}, {0.5f, 0.5f, 0.5f, -1.0f}, {0.003f, 0.997f, 0.4999f, 0.75f}, {1.0f, 1.0f, 1.0f, 0.002f}};
        start();
        SLOT(CALL1, half, SOLID_SET_OPACITY)(half, ONE);
        for (i = 0; i < 6; i++) {
            SLOT(CALL1, half, SOLID_SET_COLOR)(half, (DWORD)colors[i]);
            rectangle(target, (float)(i * 4), 0.0f, (float)(i * 4 + 3), 15.5f, half);
        }
        show("fill.color", end(target));
    }
    /* 描いた後でブラシを変え、放しても、描いた物は変わらない。 */
    start();
    rectangle(target, 2.0f, 2.0f, 12.0f, 12.0f, opaque);
    SLOT(CALL1, opaque, SOLID_SET_OPACITY)(opaque, ZERO);
    release(opaque);
    show("fill.released", end(target));
    release(half);
}

static void transforms(void) {
    static const float matrices[][6] = {
        {1.0f, 0.0f, 0.0f, 1.0f, 3.3f, 1.6f}, {1.5f, 0.0f, 0.0f, 0.75f, 0.0f, 0.0f}, {0.0f, 1.0f, -1.0f, 0.0f, 14.0f, 1.0f}, {-1.0f, 0.0f, 0.0f, 1.0f, 20.25f, 0.0f},
        {0.0f, 1.3f, 1.1f, 0.0f, 0.4f, 0.7f}, {0.0f, 0.0f, 0.0f, 0.0f, 0.0f, 0.0f}, {1.0f, 0.0f, 0.0f, 0.0f, 0.0f, 5.0f},
    };
    static const float dots[][2] = {{144.0f, 120.0f}, {48.0f, 72.0f}};
    void *brush = solid(target, 1.0f, 0.25f, 0.0f, 0.8f);
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
            start();
            SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)matrices[i]);
            rectangle(target, 1.0f, 2.0f, 9.0f, 7.5f, brush);
            transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
            show(mode == 0 ? "transform.smooth" : "transform.aliased", end(target));
        }
        for (i = 0; i < 2; i++) {
            start();
            SLOT(CALL2, target, TARGET_SET_DPI)(target, bits(dots[i][0]), bits(dots[i][1]));
            transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 1.0f, 2.0f);
            rectangle(target, 1.0f, 2.0f, 9.0f, 7.5f, brush);
            transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
            SLOT(CALL2, target, TARGET_SET_DPI)(target, 0, 0);
            show(mode == 0 ? "dots.smooth" : "dots.aliased", end(target));
        }
    }
    smoothing(PER_PRIMITIVE);
    release(brush);
}

static void clips(void) {
    static const float places[][4] = {{3.0f, 2.0f, 15.0f, 11.0f}, {3.3f, 2.6f, 15.7f, 11.2f}, {3.5f, 2.5f, 3.9f, 11.0f}, {15.0f, 11.0f, 3.0f, 2.0f}, {40.0f, 40.0f, 50.0f, 50.0f}, {-3.0f, -2.5f, 50.5f, 7.5f}};
    void *brush = solid(target, 1.0f, 0.25f, 0.0f, 0.8f);
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            start();
            clip(places[i][0], places[i][1], places[i][2], places[i][3], mode);
            rectangle(target, 0.0f, 0.0f, 24.0f, 7.0f, brush);
            rectangle(target, 6.5f, 0.0f, 12.5f, 16.0f, brush);
            unclip();
            show(mode == 0 ? "clip.smooth" : "clip.aliased", end(target));
        }
        start();
        clip(2.4f, 1.3f, 16.4f, 12.3f, mode);
        clip(5.6f, 3.7f, 20.2f, 20.0f, mode);
        rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
        unclip();
        rectangle(target, 0.0f, 0.0f, 24.0f, 3.0f, brush);
        unclip();
        rectangle(target, 18.0f, 0.0f, 24.0f, 5.0f, brush);
        show(mode == 0 ? "clip.nested.smooth" : "clip.nested.aliased", end(target));
        start();
        transform(target, 0.0f, 1.2f, -1.1f, 0.0f, 17.0f, 1.0f);
        clip(1.0f, 2.0f, 9.0f, 9.5f, mode);
        transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
        rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
        clear(target, 0.0f, 1.0f, 0.0f, 1.0f);
        rectangle(target, 0.0f, 0.0f, 24.0f, 8.0f, brush);
        unclip();
        show(mode == 0 ? "clip.transform.smooth" : "clip.transform.aliased", end(target));
    }
    /* 閉じていない切り抜きのまま終える。 */
    start();
    clip(3.0f, 2.0f, 15.0f, 11.0f, ALIASED);
    rectangle(target, 0.0f, 0.0f, 24.0f, 16.0f, brush);
    show("clip.left", end(target));
    /* 誤りの前と後に描く。 */
    start();
    rectangle(target, 1.0f, 1.0f, 6.0f, 6.0f, brush);
    unclip();
    rectangle(target, 8.0f, 1.0f, 14.0f, 6.0f, brush);
    show("clip.error", end(target));
    /* 誤りで終えた一枚の後に、下地を塗らずに描く。 */
    begin(target);
    rectangle(target, 16.0f, 8.0f, 20.0f, 12.0f, brush);
    show("clip.error.kept", end(target));
    release(brush);
}

static void *bitmap_from(DWORD width, DWORD height, const DWORD *data, DWORD format, DWORD alpha, float dots) {
    void *made = NULL;
    DWORD properties[4];
    properties[0] = format;
    properties[1] = alpha;
    properties[2] = bits(dots);
    properties[3] = bits(dots);
    SLOT(CALL6, target, TARGET_CREATE_BITMAP)(target, width, height, (DWORD)data, width * 4, (DWORD)properties, (DWORD)&made);
    return made;
}

static void draw_bitmap(void *to, void *bitmap, const float *place, float opacity, DWORD mode, const float *source) {
    SLOT(CALL5, to, TARGET_DRAW_BITMAP)(to, (DWORD)bitmap, (DWORD)place, bits(opacity), mode, (DWORD)source);
}

static const DWORD picture[16] = {
    0xFFFF0000u, 0xFF00FF00u, 0xFF0000FFu, 0xFFFFFFFFu, 0x80400000u, 0x80004000u, 0x80000040u, 0x80808080u,
    0xFF123456u, 0xFF654321u, 0x00000000u, 0x40404040u, 0xFFFFFF00u, 0xFF00FFFFu, 0xFFFF00FFu, 0xFF000000u,
};

static void bitmaps(void) {
    static const float places[][4] = {{2.0f, 1.0f, 6.0f, 5.0f}, {2.0f, 1.0f, 18.0f, 13.0f}, {2.3f, 1.6f, 17.1f, 12.4f}, {18.0f, 13.0f, 2.0f, 1.0f}, {2.0f, 1.0f, 5.0f, 3.0f}, {-4.0f, -3.0f, 30.0f, 20.0f}};
    static const float sources[][4] = {{1.0f, 1.0f, 3.0f, 3.0f}, {0.5f, 0.25f, 3.25f, 2.75f}, {-1.0f, -1.0f, 3.0f, 3.0f}, {2.0f, 2.0f, 9.0f, 9.0f}, {3.0f, 3.0f, 1.0f, 1.0f}, {5.0f, 0.0f, 6.0f, 2.0f}};
    static const float opacities[] = {0.0f, 0.25f, 0.5f, 0.999f, 2.0f, -1.0f};
    void *bitmap = bitmap_from(4, 4, picture, BGRA, PREMULTIPLIED, 96.0f);
    void *plain = bitmap_from(4, 4, picture, BGRA, 3, 96.0f);
    void *turned = bitmap_from(4, 4, picture, 28, PREMULTIPLIED, 96.0f);
    void *dense = bitmap_from(4, 4, picture, BGRA, PREMULTIPLIED, 48.0f);
    DWORD i, mode;
    for (mode = 0; mode < 2; mode++) {
        for (i = 0; i < sizeof places / sizeof places[0]; i++) {
            start();
            draw_bitmap(target, bitmap, places[i], 1.0f, mode, NULL);
            show(mode == NEAREST ? "bitmap.nearest" : "bitmap.linear", end(target));
        }
        for (i = 0; i < sizeof sources / sizeof sources[0]; i++) {
            start();
            draw_bitmap(target, bitmap, places[1], 1.0f, mode, sources[i]);
            show(mode == NEAREST ? "bitmap.source.nearest" : "bitmap.source.linear", end(target));
        }
        for (i = 0; i < sizeof opacities / sizeof opacities[0]; i++) {
            start();
            draw_bitmap(target, bitmap, places[i % 2 + 1], opacities[i], mode, NULL);
            show(mode == NEAREST ? "bitmap.opacity.nearest" : "bitmap.opacity.linear", end(target));
        }
        start();
        draw_bitmap(target, plain, places[1], 1.0f, mode, NULL);
        show("bitmap.ignored", end(target));
        start();
        draw_bitmap(target, plain, places[1], 0.5f, mode, NULL);
        show("bitmap.ignored.half", end(target));
        start();
        draw_bitmap(target, turned, places[1], 1.0f, mode, NULL);
        show("bitmap.turned", end(target));
        start();
        draw_bitmap(target, dense, NULL, 1.0f, mode, NULL);
        draw_bitmap(target, dense, places[5], 1.0f, mode, sources[0]);
        show("bitmap.dense", end(target));
        start();
        smoothing(ALIASED);
        draw_bitmap(target, bitmap, places[2], 1.0f, mode, NULL);
        smoothing(PER_PRIMITIVE);
        show("bitmap.aliased", end(target));
        start();
        transform(target, 2.0f, 0.0f, 0.0f, 1.5f, 1.25f, 0.5f);
        draw_bitmap(target, bitmap, NULL, 1.0f, mode, NULL);
        transform(target, 0.0f, 1.5f, -2.0f, 0.0f, 21.0f, 1.0f);
        draw_bitmap(target, bitmap, NULL, 0.75f, mode, NULL);
        transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
        show("bitmap.transform", end(target));
    }
    /* 描いた後で中身を変えても、放しても、描いた物は変わらない。 */
    start();
    draw_bitmap(target, bitmap, places[0], 1.0f, NEAREST, NULL);
    line("bitmap.memory", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_MEMORY)(bitmap, 0, (DWORD)(picture + 4), 8));
    {
        static const float place[4] = {8.0f, 1.0f, 12.0f, 5.0f};
        static const float other[4] = {14.0f, 1.0f, 18.0f, 5.0f};
        static const DWORD part[4] = {1, 1, 6, 3};
        static const DWORD inside[4] = {1, 0, 3, 3};
        static const DWORD point[2] = {2, 1};
        draw_bitmap(target, bitmap, place, 1.0f, NEAREST, NULL);
        line("bitmap.part", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_MEMORY)(bitmap, (DWORD)part, (DWORD)picture, 16));
        line("bitmap.copy", SLOT(CALL3, bitmap, BITMAP_COPY_FROM_BITMAP)(bitmap, (DWORD)point, (DWORD)dense, (DWORD)inside));
        draw_bitmap(target, bitmap, other, 1.0f, NEAREST, NULL);
    }
    release(bitmap);
    show("bitmap.changed", end(target));
    line("bitmap.target", SLOT(CALL3, plain, BITMAP_COPY_FROM_RENDER_TARGET)(plain, 0, (DWORD)target, 0));
    start();
    draw_bitmap(target, plain, places[1], 1.0f, NEAREST, NULL);
    show("bitmap.target.draw", end(target));
    release(plain);
    release(turned);
    release(dense);
}

static void gradients(void) {
    static const float stops[][5] = {{0.0f, 1.0f, 0.0f, 0.0f, 1.0f}, {0.4f, 0.0f, 1.0f, 0.0f, 0.5f}, {1.0f, 0.0f, 0.0f, 1.0f, 1.0f}};
    static const float lines[][4] = {{4.0f, 0.0f, 20.0f, 0.0f}, {3.0f, 2.0f, 12.0f, 10.0f}, {8.0f, 8.0f, 8.0f, 8.0f}, {0.0f, 12.5f, 0.0f, 3.25f}};
    static const float turned[7] = {0.6f, 0.5f, 0.0f, 0.0f, 2.0f, 1.0f, 1.0f};
    DWORD gamma, mode, i;
    for (gamma = 0; gamma < 2; gamma++) {
        for (mode = 0; mode < 3; mode++) {
            void *collection = NULL, *brush = NULL;
            SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops, 3, gamma, mode, (DWORD)&collection);
            for (i = 0; i < 4; i++) {
                SLOT(CALL4, target, TARGET_CREATE_LINEAR_GRADIENT_BRUSH)(target, (DWORD)lines[i], i == 1 ? (DWORD)turned : 0, (DWORD)collection, (DWORD)&brush);
                start();
                rectangle(target, 1.0f, 1.5f, 23.0f, 14.5f, brush);
                show("gradient", end(target));
                release(brush);
            }
            release(collection);
        }
    }
}

/* 描画先に描き、それを親へ写す。 */
static void children(void) {
    static const float size[2] = {12.0f, 8.0f};
    static const float place[4] = {1.5f, 2.0f, 22.0f, 13.0f};
    static const float below[4] = {12.0f, 8.0f, 24.0f, 16.0f};
    static const DWORD plain[2] = {BGRA, 3};
    void *child = NULL, *image = NULL, *brush = solid(target, 1.0f, 0.25f, 0.0f, 0.5f), *again;
    DWORD i;
    for (i = 0; i < 2; i++) {
        SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, (DWORD)size, 0, i == 0 ? 0 : (DWORD)plain, 0, (DWORD)&child);
        SLOT(CALL1, child, TARGET_GET_BITMAP)(child, (DWORD)&image);
        line("child.image.refs", references(image));
        start();
        draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
        show("child.fresh", end(target));
        begin(child);
        rectangle(child, 1.0f, 1.0f, 7.5f, 6.0f, brush);
        rectangle(child, 4.0f, 3.0f, 11.0f, 7.25f, brush);
        line("child.end", end(child));
        start();
        draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
        draw_bitmap(target, image, place, 0.5f, LINEAR, NULL);
        show("child.draw", end(target));
        begin(child);
        clear(child, 0.0f, 1.0f, 0.0f, 0.25f);
        start();
        draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
        show("child.drawing", end(target));
        line("child.drawing.end", end(child));
        start();
        draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
        show("child.after", end(target));
        again = bitmap_from(12, 8, picture, BGRA, i == 0 ? PREMULTIPLIED : 3, 96.0f);
        line("child.copy", SLOT(CALL3, again, BITMAP_COPY_FROM_RENDER_TARGET)(again, 0, (DWORD)child, 0));
        start();
        draw_bitmap(target, again, NULL, 1.0f, NEAREST, NULL);
        show("child.copy.draw", end(target));
        release(again);
        line("child.image.refs", references(image));
        release(child);
        line("child.image.left", references(image));
        start();
        draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
        show("child.left", end(target));
        release(image);
    }
    /* 誤りで終えた描画先のビットマップ。 */
    SLOT(CALL5, target, TARGET_CREATE_COMPATIBLE_RENDER_TARGET)(target, (DWORD)size, 0, 0, 0, (DWORD)&child);
    SLOT(CALL1, child, TARGET_GET_BITMAP)(child, (DWORD)&image);
    begin(child);
    rectangle(child, 1.0f, 1.0f, 7.5f, 6.0f, brush);
    line("child.good", end(child));
    begin(child);
    rectangle(child, 4.0f, 3.0f, 11.0f, 7.25f, brush);
    SLOT(CALL0, child, TARGET_POP_AXIS_ALIGNED_CLIP)(child);
    line("child.bad", end(child));
    start();
    draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
    show("child.bad.draw", end(target));
    begin(child);
    line("child.next", end(child));
    start();
    draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
    show("child.next.draw", end(target));
    /* 終える前に Flush した描画先と、描いている途中の描画先から写したビットマップ。 */
    again = bitmap_from(12, 8, picture, BGRA, PREMULTIPLIED, 96.0f);
    begin(child);
    rectangle(child, 8.0f, 0.0f, 12.0f, 3.0f, brush);
    line("child.copy.drawing", SLOT(CALL3, again, BITMAP_COPY_FROM_RENDER_TARGET)(again, 0, (DWORD)child, 0));
    start();
    draw_bitmap(target, again, NULL, 1.0f, NEAREST, NULL);
    draw_bitmap(target, image, below, 1.0f, NEAREST, NULL);
    show("child.copy.drawing.draw", end(target));
    rectangle(child, 0.0f, 5.0f, 4.0f, 8.0f, brush);
    line("child.flush", SLOT(CALL2, child, TARGET_FLUSH)(child, 0, 0));
    start();
    draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
    show("child.flush.draw", end(target));
    SLOT(CALL2, child, TARGET_PUSH_AXIS_ALIGNED_CLIP)(child, (DWORD)below, ALIASED);
    line("child.copy.clip", SLOT(CALL3, again, BITMAP_COPY_FROM_RENDER_TARGET)(again, 0, (DWORD)child, 0));
    SLOT(CALL0, child, TARGET_POP_AXIS_ALIGNED_CLIP)(child);
    SLOT(CALL0, child, TARGET_POP_AXIS_ALIGNED_CLIP)(child);
    line("child.copy.fault", SLOT(CALL3, again, BITMAP_COPY_FROM_RENDER_TARGET)(again, 0, (DWORD)child, 0));
    line("child.copy.end", end(child));
    /* 描いている間に写した物へ書く。 */
    begin(child);
    line("child.memory", SLOT(CALL3, image, BITMAP_COPY_FROM_MEMORY)(image, 0, (DWORD)picture, 0));
    rectangle(child, 2.0f, 2.0f, 5.0f, 5.0f, brush);
    line("child.memory.end", end(child));
    start();
    draw_bitmap(target, image, NULL, 1.0f, NEAREST, NULL);
    show("child.memory.draw", end(target));
    release(again);
    release(child);
    release(image);
    release(brush);
}

/* 描画先とクライアントの大きさが違うときと、変えたとき。 */
static void sizes(void) {
    static const DWORD all[][2] = {{12, 8}, {48, 32}, {30, 10}, {24, 16}};
    DWORD i;
    void *brush = solid(target, 1.0f, 0.25f, 0.0f, 1.0f);
    for (i = 0; i < 4; i++) {
        line("size.resize", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)all[i]));
        show("size.resized", 0);
        /* 大きさを変えた後の、下地を塗らない一枚。 */
        begin(target);
        rectangle(target, 2.0f, 2.0f, 6.0f, 5.0f, brush);
        show("size.kept", end(target));
        start();
        rectangle(target, 1.0f, 1.0f, 5.0f, 4.0f, brush);
        rectangle(target, 9.0f, 5.0f, 12.0f, 8.0f, brush);
        rectangle(target, 20.0f, 9.0f, 40.0f, 30.0f, brush);
        show("size.draw", end(target));
    }
    /* 同じ大きさに変える。 */
    line("size.same", SLOT(CALL1, target, TARGET_RESIZE)(target, (DWORD)all[3]));
    begin(target);
    rectangle(target, 2.0f, 2.0f, 6.0f, 5.0f, brush);
    show("size.same.kept", end(target));
    /* Flush の後で終える前の画素。 */
    start();
    rectangle(target, 1.0f, 1.0f, 20.0f, 4.0f, brush);
    line("flush", SLOT(CALL2, target, TARGET_FLUSH)(target, 0, 0));
    show("flush.shown", 0);
    rectangle(target, 1.0f, 8.0f, 20.0f, 12.0f, brush);
    show("flush.end", end(target));
    release(brush);
}

/* 描画先の種類と使い方と形式ごとに同じ物を描く。 */
static void kinds(void) {
    static const DWORD all[][7] = {
        {1, 0, 0, 0, 0, 0, 0}, {2, 0, 0, 0, 0, 0, 0}, {0, 0, 0, 0, 0, 2, 0}, {0, BGRA, PREMULTIPLIED, 0, 0, 0, 0}, {0, 28, PREMULTIPLIED, 0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0},
    };
    static const DWORD presents[] = {0, 0, 0, 0, 0, 1};
    static const float place[4] = {2.3f, 1.6f, 17.1f, 12.4f};
    DWORD i, place_of[4];
    for (i = 0; i < 6; i++) {
        void *brush, *bitmap;
        place_of[0] = (DWORD)window;
        place_of[1] = WIDE;
        place_of[2] = TALL;
        place_of[3] = presents[i];
        line("kind", target_with(all[i], place_of, &target));
        brush = solid(target, 0.9f, 0.3f, 0.1f, 0.4f);
        bitmap = bitmap_from(4, 4, picture, BGRA, PREMULTIPLIED, 96.0f);
        start();
        rectangle(target, 1.3f, 2.6f, 20.2f, 9.7f, brush);
        draw_bitmap(target, bitmap, place, 0.8f, LINEAR, NULL);
        show("kind.draw", end(target));
        begin(target);
        clear(target, 1.0f, 0.5f, 0.25f, 0.5f);
        show("kind.clear", end(target));
        begin(target);
        rectangle(target, 1.3f, 2.6f, 20.2f, 9.7f, brush);
        show("kind.kept", end(target));
        release(brush);
        release(bitmap);
        release(target);
    }
}

void entry(void) {
    DWORD place[4];
    static const DWORD properties[7] = {0, 0, 0, 0, 0, 0, 0};
    DWORD got[2];
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start("d2dpaint");
    window = CreateWindowExA(0, "SakeD2dTarget", "d2dpaint", 0x90000000u, 320, 30, WIDE, TALL, NULL, NULL, GetModuleHandleA(NULL), NULL);
    place[0] = (DWORD)window;
    place[1] = WIDE;
    place[2] = TALL;
    place[3] = 0;
    line("target", target_with(properties, place, &target));
    /* 構造体を返す方法は、渡した番地を返す。 */
    line("structure", SLOT(CALL1, target, TARGET_GET_SIZE)(target, (DWORD)got) == (DWORD)got);
    clears();
    fills();
    transforms();
    clips();
    bitmaps();
    gradients();
    children();
    sizes();
    release(target);
    kinds();
    target_end("d2dpaint");
    ExitProcess(42);
}
