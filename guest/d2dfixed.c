/*
 * ID2D1Factory1 の CreateStrokeStyle1 と CreatePathGeometry1 と、線の変換の種類 (普通・固定・毛の線) の画素の縦断シナリオ。
 *
 * 変換・DPI・太さ・端・角・点線ごとに 24 x 16 画素のウィンドウの描画先へ線を引く。
 */
#include "d2dstroke.h"

#define FACTORY1_CREATE_STROKE_STYLE 18
#define FACTORY1_CREATE_PATH_GEOMETRY 19
#define STYLE_GET_TRANSFORM_TYPE 13

typedef void(__stdcall *LINEFN)(void *self, DWORD x0, DWORD y0, DWORD x1, DWORD y1, void *brush, DWORD width, void *style);

static const float scaled[6] = {2.0f, 0.0f, 0.0f, 3.0f, -6.0f, -8.0f};
static const float tilt[6] = {0.8660254f, 0.5f, -0.5f, 0.8660254f, 6.0f, -3.0f};
static const float flat[6] = {0.25f, 0.0f, 0.0f, 0.25f, 9.0f, 6.0f};

static void *factory1;
static void *path;

static void *styled(DWORD cap, DWORD join, DWORD dash, DWORD type) {
    void *made = NULL;
    DWORD value[8], hr;
    value[0] = cap;
    value[1] = cap;
    value[2] = 0;
    value[3] = join;
    value[4] = bits(10.0f);
    value[5] = dash;
    value[6] = bits(0.0f);
    value[7] = type;
    hr = SLOT(CALL4, factory1, FACTORY1_CREATE_STROKE_STYLE)(factory1, (DWORD)value, 0, 0, (DWORD)&made);
    line("style1", hr);
    if (made) {
        line("style1.type", SLOT(CALL0, made, STYLE_GET_TRANSFORM_TYPE)(made));
    }
    return made;
}

static void shapes(void *brush, float width, void *style) {
    static const float box[4] = {4.0f, 3.0f, 14.0f, 9.0f};
    static const float oval[4] = {11.0f, 7.0f, 7.0f, 4.0f};
    start();
    matrix_set(scaled);
    SLOT(LINEFN, target, TARGET_DRAW_LINE)(target, bits(4.0f), bits(3.0f), bits(13.0f), bits(7.0f), brush, bits(width), style);
    identity();
    show("line", end(target));
    start();
    matrix_set(scaled);
    frame(box, brush, width, style);
    identity();
    show("rectangle", end(target));
    start();
    matrix_set(tilt);
    ring(oval, brush, width, style);
    identity();
    show("ellipse", end(target));
    start();
    matrix_set(flat);
    trace(path, brush, width * 4.0f, style);
    identity();
    show("path", end(target));
}

/* 折れ線 (bend が 0) か、曲線で終わる道。 */
static void *crooked(int bend) {
    static const float points[] = {3.0f, 12.0f, 10.0f, 3.0f, 21.0f, 11.0f, 22.0f, 2.0f};
    void *made = NULL, *sink = NULL;
    line("path1", SLOT(CALL1, factory1, FACTORY1_CREATE_PATH_GEOMETRY)(factory1, (DWORD)&made));
    line("open", SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)&sink));
    SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, bits(points[0]), bits(points[1]), 0);
    if (bend) {
        SLOT(CALL1, sink, SINK_ADD_BEZIER)(sink, (DWORD)&points[2]);
    } else {
        SLOT(CALL2, sink, SINK_ADD_LINES)(sink, (DWORD)&points[2], 2);
    }
    SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 0);
    line("close", SLOT(CALL0, sink, SINK_CLOSE)(sink));
    release(sink);
    return made;
}

/* 直線一本の道。 */
static void *single(void) {
    static const float points[] = {2.0f, 1.0f, 20.0f, 13.0f};
    void *made = NULL, *sink = NULL;
    line("path1", SLOT(CALL1, factory1, FACTORY1_CREATE_PATH_GEOMETRY)(factory1, (DWORD)&made));
    line("open", SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)&sink));
    SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, bits(points[0]), bits(points[1]), 0);
    SLOT(CALL2, sink, SINK_ADD_LINES)(sink, (DWORD)&points[2], 1);
    SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 0);
    line("close", SLOT(CALL0, sink, SINK_CLOSE)(sink));
    release(sink);
    return made;
}

/* 始めと終わりの端、点線の端、点線の種類を変えた斜めの線と折れ線と曲線。 */
static void caps(void *brush) {
    static const DWORD kinds[6][4] = {{1, 0, 0, 0}, {0, 1, 0, 0}, {1, 2, 0, 0}, {3, 1, 0, 0}, {1, 1, 0, 0}, {1, 1, 1, 2}};
    static const float ends[3][5] = {{2.0f, 1.0f, 20.0f, 13.0f, 3.0f}, {3.0f, 12.0f, 19.0f, 4.0f, 2.5f}, {5.0f, 2.0f, 12.0f, 14.0f, 4.0f}};
    void *folded = crooked(0), *bent = crooked(1), *straight = single();
    DWORD k, i;
    for (k = 0; k < 6; k++) {
        void *made = NULL;
        DWORD value[8];
        value[0] = kinds[k][0];
        value[1] = kinds[k][1];
        value[2] = kinds[k][2];
        value[3] = 0;
        value[4] = bits(10.0f);
        value[5] = kinds[k][3];
        value[6] = bits(0.0f);
        value[7] = 0;
        line("caps", SLOT(CALL4, factory1, FACTORY1_CREATE_STROKE_STYLE)(factory1, (DWORD)value, 0, 0, (DWORD)&made));
        for (i = 0; i < 3; i++) {
            start();
            SLOT(LINEFN, target, TARGET_DRAW_LINE)(target, bits(ends[i][0]), bits(ends[i][1]), bits(ends[i][2]), bits(ends[i][3]), brush, bits(ends[i][4]), made);
            show("line", end(target));
        }
        start();
        trace(folded, brush, 3.0f, made);
        show("path", end(target));
        start();
        trace(bent, brush, 3.0f, made);
        show("path", end(target));
        start();
        trace(straight, brush, 3.0f, made);
        show("path", end(target));
        release(made);
    }
    release(folded);
    release(bent);
    release(straight);
}

static void build(void) {
    static const float points[] = {-24.0f, 20.0f, 4.0f, -16.0f, 24.0f, 28.0f, 40.0f, -4.0f};
    void *sink = NULL;
    line("path1", SLOT(CALL1, factory1, FACTORY1_CREATE_PATH_GEOMETRY)(factory1, (DWORD)&path));
    line("open", SLOT(CALL1, path, PATH_OPEN)(path, (DWORD)&sink));
    SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, bits(points[0]), bits(points[1]), 0);
    SLOT(CALL2, sink, SINK_ADD_LINES)(sink, (DWORD)&points[2], 3);
    SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 0);
    line("close", SLOT(CALL0, sink, SINK_CLOSE)(sink));
    release(sink);
}

void entry(void) {
    static const float widths[] = {1.0f, 2.5f, 0.0f, 0.3f};
    void *half;
    DWORD type, i, mode;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dfixed");
    half = solid(target, 1.0f, 0.5f, 0.25f, 0.5f);
    line("factory1", SLOT(CALL2, factory, 0)(factory, (DWORD)d2d_faces[2].iid, (DWORD)&factory1));
    build();
    for (mode = 0; mode < 2; mode++) {
        smoothing(mode);
        for (type = 0; type < 3; type++) {
            void *style = styled(0, 0, 0, type);
            for (i = 0; i < sizeof widths / sizeof widths[0]; i++) {
                line("width", bits(widths[i]));
                shapes(half, widths[i], style);
            }
            release(style);
        }
    }
    smoothing(PER_PRIMITIVE);
    for (type = 1; type < 3; type++) {
        void *square = styled(1, 1, 0, type);
        void *dashed = styled(2, 2, 2, type);
        shapes(half, 3.0f, square);
        shapes(half, 2.0f, dashed);
        release(square);
        release(dashed);
    }
    /* 描画先の外まで伸びる斜めの線と、中で終わる線。 */
    for (i = 0; i < 4; i++) {
        static const float ends[4][5] = {
            {4.0f, 2.0f, 40.0f, 26.0f, 2.0f},
            {4.0f, 2.0f, 40.0f, 26.0f, 1.0f},
            {4.0f, 2.0f, 22.0f, 14.0f, 2.0f},
            {-8.0f, -6.0f, 22.0f, 14.0f, 1.0f},
        };
        start();
        SLOT(LINEFN, target, TARGET_DRAW_LINE)(target, bits(ends[i][0]), bits(ends[i][1]), bits(ends[i][2]), bits(ends[i][3]), half, bits(ends[i][4]), NULL);
        show("line", end(target));
    }
    /* 角の張り出す端の、普通の書式の斜めの線 (固定と毛の線の 1 本目と同じ画素の座標)。 */
    {
        void *square = styled(1, 1, 0, 0);
        for (i = 0; i < 2; i++) {
            start();
            SLOT(LINEFN, target, TARGET_DRAW_LINE)(target, bits(2.0f), bits(1.0f), bits(20.0f), bits(13.0f), half, bits(i == 0 ? 3.0f : 1.0f), square);
            show("line", end(target));
        }
        release(square);
    }
    caps(half);
    /* DPI を 2 倍にした描画先。 */
    SLOT(CALL2, target, TARGET_SET_DPI)(target, bits(192.0f), bits(192.0f));
    for (type = 0; type < 3; type++) {
        void *style = styled(0, 0, 0, type);
        shapes(half, 1.0f, style);
        release(style);
    }
    {
        void *bad = styled(0, 0, 0, 3);
        if (bad) {
            release(bad);
        }
    }
    release(path);
    release(factory1);
    release(half);
    release(target);
    target_end("d2dfixed");
    ExitProcess(42);
}
