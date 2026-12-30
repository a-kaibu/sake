/*
 * 装置の文脈の画像のブラシ (ID2D1ImageBrush) にビットマップを渡すシナリオ。
 *
 * 作る値と読み書きする方法の答えを書き、元の範囲・範囲の外の塗り方・引き方・ブラシの変換・濃さを変えて塗った画素を書く。
 */
#include "d2dpaint.h"

static const DWORD context_iid[4] = {0xe8f7fe7a, 0x466d191c, 0x569795ad, 0x98a9bd78};

/* IID_ID2D1ImageBrush {fe9e984d-3f95-407c-b5db-cb94d4e8f87c}。 */
static const DWORD image_brush_iid[4] = {0xfe9e984d, 0x407c3f95, 0x94cbdbb5, 0x7cf8e8d4};

static void *context;
static void *image;

enum {
    BRUSH_SET_OPACITY = 4,
    BRUSH_SET_TRANSFORM,
    BRUSH_GET_OPACITY,
    IMAGE_BRUSH_SET_IMAGE = 8,
    IMAGE_BRUSH_SET_EXTEND_MODE_X,
    IMAGE_BRUSH_SET_EXTEND_MODE_Y,
    IMAGE_BRUSH_SET_INTERPOLATION_MODE,
    IMAGE_BRUSH_SET_SOURCE_RECTANGLE,
    IMAGE_BRUSH_GET_IMAGE,
    IMAGE_BRUSH_GET_EXTEND_MODE_X,
    IMAGE_BRUSH_GET_EXTEND_MODE_Y,
    IMAGE_BRUSH_GET_INTERPOLATION_MODE,
    IMAGE_BRUSH_GET_SOURCE_RECTANGLE,
};

static void *image_brush(const float *source, DWORD across, DWORD down, DWORD mode, const float *brush_properties) {
    DWORD properties[7];
    void *made = NULL;
    DWORD i;
    for (i = 0; i < 4; i++) {
        properties[i] = bits(source[i]);
    }
    properties[4] = across;
    properties[5] = down;
    properties[6] = mode;
    line("made", SLOT(CALL4, context, CONTEXT_CREATE_IMAGE_BRUSH)(context, (DWORD)image, (DWORD)properties, (DWORD)brush_properties, (DWORD)&made));
    return made;
}

static void values(void *brush) {
    DWORD got[4] = {0, 0, 0, 0};
    void *held = NULL;
    DWORD i;
    line("across", SLOT(CALL0, brush, IMAGE_BRUSH_GET_EXTEND_MODE_X)(brush));
    line("down", SLOT(CALL0, brush, IMAGE_BRUSH_GET_EXTEND_MODE_Y)(brush));
    line("mode", SLOT(CALL0, brush, IMAGE_BRUSH_GET_INTERPOLATION_MODE)(brush));
    SLOT(CALL1, brush, IMAGE_BRUSH_GET_SOURCE_RECTANGLE)(brush, (DWORD)got);
    for (i = 0; i < 4; i++) {
        line("source", got[i]);
    }
    SLOT(CALL1, brush, IMAGE_BRUSH_GET_IMAGE)(brush, (DWORD)&held);
    line("image.same", held == image);
    line("image.null", held == NULL);
    if (held != NULL) {
        line("image.refs", SLOT(CALL0, held, D3D9_RELEASE)(held));
    }
}

static void painted(const char *name, void *brush) {
    start();
    rectangle(target, 1.0f, 1.0f, 23.0f, 15.0f, brush);
    show(name, end(target));
}

static void made_values(void) {
    static const float sources[][4] = {{0.0f, 0.0f, 4.0f, 4.0f}, {1.0f, 1.0f, 3.0f, 3.0f}, {-2.0f, -1.0f, 6.0f, 5.0f},
                                       {3.0f, 3.0f, 1.0f, 1.0f}, {2.0f, 2.0f, 2.0f, 2.0f}};
    static const DWORD modes[][3] = {{0, 0, 0}, {1, 2, 1}, {2, 1, 5}, {3, 0, 0}, {0, 3, 0}, {0, 0, 6}};
    static const float other[4] = {0.5f, 0.25f, 3.5f, 2.75f};
    static const DWORD numbers[] = {0, 1, 2, 3, 4, 5, 6, 0xFFFFFFFFu};
    DWORD i;
    void *brush;
    for (i = 0; i < sizeof sources / sizeof sources[0]; i++) {
        brush = image_brush(sources[i], 0, 0, 0, NULL);
        line("made.source", brush != NULL);
        if (brush != NULL) {
            values(brush);
            painted("source", brush);
            release(brush);
        }
    }
    for (i = 0; i < sizeof modes / sizeof modes[0]; i++) {
        brush = image_brush(sources[0], modes[i][0], modes[i][1], modes[i][2], NULL);
        line("made.modes", brush != NULL);
        if (brush != NULL) {
            values(brush);
            release(brush);
        }
    }
    brush = image_brush(sources[0], 0, 0, 1, NULL);
    for (i = 0; i < sizeof numbers / sizeof numbers[0]; i++) {
        SLOT(CALL1, brush, IMAGE_BRUSH_SET_EXTEND_MODE_X)(brush, numbers[i]);
        SLOT(CALL1, brush, IMAGE_BRUSH_SET_EXTEND_MODE_Y)(brush, numbers[i]);
        SLOT(CALL1, brush, IMAGE_BRUSH_SET_INTERPOLATION_MODE)(brush, numbers[i]);
        line("set", numbers[i]);
        values(brush);
    }
    SLOT(CALL1, brush, IMAGE_BRUSH_SET_SOURCE_RECTANGLE)(brush, (DWORD)other);
    values(brush);
    SLOT(CALL1, brush, IMAGE_BRUSH_SET_IMAGE)(brush, 0);
    values(brush);
    SLOT(CALL1, brush, IMAGE_BRUSH_SET_IMAGE)(brush, (DWORD)image);
    values(brush);
    faces("brush", brush);
    face("brush", brush, "imagebrush", image_brush_iid);
    release_line("brush.release", brush);
}

/* ビットマップを持たないブラシで塗る。 */
static void empty(void) {
    static const float source[4] = {0.0f, 0.0f, 4.0f, 4.0f};
    void *held = image, *brush;
    image = NULL;
    brush = image_brush(source, 0, 0, 1, NULL);
    image = held;
    line("made.empty", brush != NULL);
    if (brush != NULL) {
        painted("empty", brush);
        release(brush);
    }
}

/* 塗り方を順に替えながら、`source` のブラシを `brushes` の変換ごとに塗る。 */
static void drawn_from(const float *source, DWORD first, DWORD mode, const float (*brushes)[7], DWORD count) {
    static const DWORD extends[][2] = {{0, 0}, {1, 1}, {2, 2}, {1, 2}};
    DWORD k;
    for (k = 0; k < count; k++) {
        void *brush = image_brush(source, extends[(first + k) % 4][0], extends[(first + k) % 4][1], mode, brushes[k]);
        painted("ibrush", brush);
        release(brush);
    }
}

static void drawn(void) {
    /* ビットマップの全てと、一部と、はみ出す範囲。 */
    static const float sources[][4] = {{0.0f, 0.0f, 4.0f, 4.0f}, {1.0f, 1.0f, 3.0f, 3.0f}, {0.0f, 1.0f, 3.0f, 4.0f},
                                       {-1.0f, -1.0f, 3.0f, 3.0f}, {2.0f, 2.0f, 6.0f, 6.0f}};
    /* 濃さ、変換の 6 個の数。濃さが 1 でないのは、ビットマップの全ての時だけ塗る。 */
    static const float brushes[][7] = {
        {1.0f, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f},
        {1.0f, 3.0f, 0.0f, 0.0f, 2.5f, 1.3f, 0.7f},
        {1.0f, 2.4f, 1.8f, -1.8f, 2.4f, 8.0f, -2.0f},
        {1.0f, 2.7f, 0.0f, 0.0f, 3.1f, 5.45f, 3.2f},
    };
    static const float faint[][7] = {{0.5f, 2.7f, 0.0f, 0.0f, 3.1f, 5.45f, 3.2f}};
    DWORD i;
    for (i = 0; i < sizeof sources / sizeof sources[0]; i++) {
        drawn_from(sources[i], i, 0, brushes, 4);
    }
    drawn_from(sources[0], 0, 0, faint, 1);
    drawn_from(sources[0], 0, 1, brushes, 4);
    drawn_from(sources[0], 1, 1, faint, 1);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dibrush");
    line("context", SLOT(CALL2, target, 0)(target, (DWORD)context_iid, (DWORD)&context));
    image = bitmap_from(4, 4, picture, BGRA, PREMULTIPLIED, 96.0f);
    made_values();
    drawn();
    empty();
    release(image);
    release(context);
    release(target);
    target_end("d2dibrush");
    ExitProcess(42);
}
