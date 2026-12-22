/*
 * Direct2D の工場 (ID2D1Factory) と、工場の作る物 (図形・線の書式・描画の状態) の縦断シナリオ。
 *
 * 物ごとに、全てのインターフェイスへの QueryInterface の答えとポインタが同じか、参照の数、GetFactory の答え、作ったときの値を
 * 読む方法の答えを書く。違う工場の図形、使い終えた工場、口 (sink) の順の誤りも試す。番地は書かず、同じかだけを書く。
 */
#include "out.h"
#include "d2d.h"

int _fltused = 0;

#define UNTOUCHED ((void *)0xCCCCCCCCu)
#define FILL 0xCCCCCCCCu
#define ZERO 0u
#define ONE 0x3F800000u
#define TWO 0x40000000u
#define TEN 0x41200000u
#define NAN 0x7FC01234u
#define ENDLESS 0x7F800000u
#define MINUS 0xC0400000u
#define HUGE 0x7E967699u
#define ALTERNATE 0u
#define WINDING 1u

static void *factory;
static void *other;

static DWORD kind_of(const void *made) {
    return made == NULL ? 0u : (made == UNTOUCHED ? 2u : 1u);
}

/* 参照の数を、増やして減らして読む。 */
static DWORD references(void *object) {
    SLOT(CALL0, object, D3D9_ADD_REF)(object);
    return SLOT(CALL0, object, D3D9_RELEASE)(object);
}

static void words(const char *name, const DWORD *values, DWORD count) {
    DWORD i;
    put(name);
    for (i = 0; i < count; i++) {
        put(" ");
        put_hex(values[i]);
    }
    put("\r\n");
}

static void fill(DWORD *values, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        values[i] = FILL;
    }
}

static void made_line(const char *name, DWORD hr, void *const *made) {
    put(name);
    put("=");
    put_hex(hr);
    put(" out=");
    put_hex(kind_of(*made));
    put("\r\n");
}

/* 物 `object` の、全てのインターフェイスへの QueryInterface。得たポインタが元と同じか、得た後の参照の数。 */
static void faces(const char *name, void *object) {
    DWORD i;
    for (i = 0; i < D2D_FACES; i++) {
        void *got = UNTOUCHED;
        DWORD hr = SLOT(CALL2, object, D3D9_QUERY_INTERFACE)(object, (DWORD)d2d_faces[i].iid, (DWORD)&got);
        put(name);
        put(".");
        put(d2d_faces[i].name);
        put("=");
        put_hex(hr);
        put(" out=");
        put_hex(kind_of(got));
        put(" same=");
        put_hex((DWORD)(got == object));
        if (hr == 0) {
            put(" refs=");
            put_hex(SLOT(CALL0, got, D3D9_RELEASE)(got));
        }
        put("\r\n");
    }
}

/* 物 `object` の工場と、作った後の工場と物の参照の数。 */
static void owned(const char *name, void *object) {
    void *got = UNTOUCHED;
    SLOT(CALL1, object, GEOMETRY_GET_FACTORY)(object, (DWORD)&got);
    put(name);
    put(".factory same=");
    put_hex((DWORD)(got == factory));
    put(" factory.refs=");
    put_hex(SLOT(CALL0, got, FACTORY_RELEASE)(got));
    put(" refs=");
    put_hex(references(object));
    put("\r\n");
}

/* 工場を作るたびの最後のエラー。種類の並びと、前の工場が残っているかで変わるかを見る。 */
static void factory_errors(const char *name) {
    static const DWORD types[] = {0, 0, 0, 1, 1, 0, 2, 2, 0, 0xFFFFFFFFu, 0xFFFFFFFFu, 1, 0};
    DWORD i;
    for (i = 0; i < sizeof types / sizeof types[0]; i++) {
        void *made = NULL;
        SetLastError(1234);
        D2D1CreateFactory(types[i], d2d_faces[1].iid, NULL, &made);
        line(name, GetLastError());
        if (made != NULL) {
            SetLastError(1234);
            SLOT(CALL0, made, FACTORY_RELEASE)(made);
            line("factory.errors.release", GetLastError());
        }
    }
}

/* 二つの引数が共に誤りのときの答え。 */
static void factory_orders(void) {
    static const DWORD level = 9;
    void *made = UNTOUCHED;
    DWORD hr = D2D1CreateFactory(2, d2d_faces[D2D_FACES - 1].iid, NULL, &made);
    made_line("factory.order.type", hr, &made);
    made = UNTOUCHED;
    hr = D2D1CreateFactory(0, d2d_faces[D2D_FACES - 1].iid, &level, &made);
    made_line("factory.order.level", hr, &made);
}

static void factories(void) {
    static const DWORD types[] = {0, 1, 2, 0xFFFFFFFFu};
    static const DWORD levels[] = {0, 1, 2, 3, 4, 0xFFFFFFFFu};
    DWORD i;
    for (i = 0; i < sizeof types / sizeof types[0]; i++) {
        void *made = UNTOUCHED;
        DWORD hr;
        SetLastError(1234);
        hr = D2D1CreateFactory(types[i], d2d_faces[1].iid, NULL, &made);
        made_line("factory.type", hr, &made);
        line("factory.type.error", GetLastError());
        if (hr == 0) {
            line("factory.type.release", SLOT(CALL0, made, FACTORY_RELEASE)(made));
        }
    }
    for (i = 0; i < sizeof levels / sizeof levels[0]; i++) {
        void *made = UNTOUCHED;
        DWORD hr = D2D1CreateFactory(0, d2d_faces[1].iid, &levels[i], &made);
        made_line("factory.level", hr, &made);
        if (hr == 0) {
            SLOT(CALL0, made, FACTORY_RELEASE)(made);
        }
    }
    for (i = 0; i < D2D_FACES; i++) {
        void *made = UNTOUCHED;
        DWORD hr = D2D1CreateFactory(0, d2d_faces[i].iid, NULL, &made);
        put("factory.iid.");
        made_line(d2d_faces[i].name, hr, &made);
        if (hr == 0) {
            line("factory.iid.release", SLOT(CALL0, made, FACTORY_RELEASE)(made));
        }
    }
}

static void *create(const char *name, DWORD slot, const DWORD *shape) {
    void *made = UNTOUCHED;
    made_line(name, SLOT(CALL2, factory, slot)(factory, (DWORD)shape, (DWORD)&made), &made);
    return made;
}

static void shapes(void) {
    static const DWORD rects[][4] = {
        {ONE, TWO, TEN, TEN}, {TEN, TEN, ONE, TWO}, {MINUS, NAN, ENDLESS, ZERO}, {ZERO, ZERO, ZERO, ZERO},
    };
    static const DWORD rounded[][6] = {
        {ONE, TWO, TEN, TEN, ONE, TWO}, {TEN, TEN, ONE, TWO, MINUS, TEN}, {ZERO, ZERO, TEN, TEN, NAN, ENDLESS},
    };
    static const DWORD ellipses[][4] = {{ONE, TWO, TEN, TEN}, {ZERO, ZERO, MINUS, ZERO}, {NAN, ENDLESS, NAN, ONE}};
    DWORD got[7], i;
    void *made;
    for (i = 0; i < sizeof rects / sizeof rects[0]; i++) {
        made = create("rectangle", FACTORY_CREATE_RECTANGLE_GEOMETRY, rects[i]);
        fill(got, 7);
        SLOT(CALL1, made, SHAPE_GET)(made, (DWORD)got);
        words("rectangle.get", got, 5);
        if (i == 0) {
            faces("rectangle", made);
            owned("rectangle", made);
        }
        line("rectangle.release", SLOT(CALL0, made, GEOMETRY_RELEASE)(made));
    }
    for (i = 0; i < sizeof rounded / sizeof rounded[0]; i++) {
        made = create("rounded", FACTORY_CREATE_ROUNDED_RECTANGLE_GEOMETRY, rounded[i]);
        fill(got, 7);
        SLOT(CALL1, made, SHAPE_GET)(made, (DWORD)got);
        words("rounded.get", got, 7);
        if (i == 0) {
            faces("rounded", made);
            owned("rounded", made);
        }
        line("rounded.release", SLOT(CALL0, made, GEOMETRY_RELEASE)(made));
    }
    for (i = 0; i < sizeof ellipses / sizeof ellipses[0]; i++) {
        made = create("ellipse", FACTORY_CREATE_ELLIPSE_GEOMETRY, ellipses[i]);
        fill(got, 7);
        SLOT(CALL1, made, SHAPE_GET)(made, (DWORD)got);
        words("ellipse.get", got, 5);
        if (i == 0) {
            faces("ellipse", made);
            owned("ellipse", made);
        }
        line("ellipse.release", SLOT(CALL0, made, GEOMETRY_RELEASE)(made));
    }
}

static void *rectangle_of(void *from) {
    static const DWORD rect[4] = {ZERO, ZERO, TEN, TEN};
    void *made = NULL;
    SLOT(CALL2, from, FACTORY_CREATE_RECTANGLE_GEOMETRY)(from, (DWORD)rect, (DWORD)&made);
    return made;
}

static void groups(void) {
    static const DWORD modes[] = {ALTERNATE, WINDING, 2, 0xFFFFFFFFu};
    void *members[3], *made, *got[4];
    DWORD i, count, same;
    members[0] = rectangle_of(factory);
    members[1] = rectangle_of(factory);
    members[2] = members[0];
    for (i = 0; i < sizeof modes / sizeof modes[0]; i++) {
        made = UNTOUCHED;
        made_line("group", SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, modes[i], (DWORD)members, 3, (DWORD)&made), &made);
        if (kind_of(made) != 1) {
            continue;
        }
        line("group.mode", SLOT(CALL0, made, GROUP_GET_FILL_MODE)(made));
        line("group.count", SLOT(CALL0, made, GROUP_GET_SOURCE_GEOMETRY_COUNT)(made));
        line("group.member.refs", references(members[0]));
        for (count = 0; count < 5; count++) {
            DWORD at;
            for (at = 0; at < 4; at++) {
                got[at] = UNTOUCHED;
            }
            SLOT(CALL2, made, GROUP_GET_SOURCE_GEOMETRIES)(made, (DWORD)got, count);
            same = 0;
            for (at = 0; at < 4; at++) {
                same = same * 16 + (at < 3 && got[at] == members[at] ? 8 : kind_of(got[at]));
                if (kind_of(got[at]) == 1) {
                    SLOT(CALL0, got[at], GEOMETRY_RELEASE)(got[at]);
                }
            }
            line("group.sources", same);
        }
        if (i == 0) {
            faces("group", made);
            owned("group", made);
        }
        line("group.release", SLOT(CALL0, made, GEOMETRY_RELEASE)(made));
        line("group.member.after", references(members[0]));
    }
    made = UNTOUCHED;
    made_line("group.empty", SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, ALTERNATE, (DWORD)members, 0, (DWORD)&made), &made);
    if (kind_of(made) == 1) {
        line("group.empty.count", SLOT(CALL0, made, GROUP_GET_SOURCE_GEOMETRY_COUNT)(made));
        SLOT(CALL0, made, GEOMETRY_RELEASE)(made);
    }
    members[2] = rectangle_of(other);
    made = UNTOUCHED;
    made_line("group.foreign", SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, ALTERNATE, (DWORD)members, 3, (DWORD)&made), &made);
    line("group.foreign.refs", references(members[0]));
    made = UNTOUCHED;
    made_line("group.foreign.mode", SLOT(CALL4, factory, FACTORY_CREATE_GEOMETRY_GROUP)(factory, 2, (DWORD)members, 3, (DWORD)&made), &made);
    for (i = 0; i < 3; i++) {
        line("member.release", SLOT(CALL0, members[i], GEOMETRY_RELEASE)(members[i]));
    }
}

static void transformed(void) {
    static const DWORD matrices[][6] = {{TWO, ZERO, ONE, MINUS, TEN, ONE}, {ZERO, ZERO, ZERO, ZERO, ZERO, ZERO}, {NAN, ENDLESS, ONE, ONE, ONE, ONE}};
    void *source = rectangle_of(factory), *foreign = rectangle_of(other), *made, *got;
    DWORD read[7], i;
    for (i = 0; i < sizeof matrices / sizeof matrices[0]; i++) {
        made = UNTOUCHED;
        made_line("transformed", SLOT(CALL3, factory, FACTORY_CREATE_TRANSFORMED_GEOMETRY)(factory, (DWORD)source, (DWORD)matrices[i], (DWORD)&made), &made);
        if (kind_of(made) != 1) {
            continue;
        }
        line("transformed.source.refs", references(source));
        got = UNTOUCHED;
        SLOT(CALL1, made, TRANSFORMED_GET_SOURCE_GEOMETRY)(made, (DWORD)&got);
        line("transformed.source.same", (DWORD)(got == source));
        line("transformed.source.release", SLOT(CALL0, got, GEOMETRY_RELEASE)(got));
        fill(read, 7);
        SLOT(CALL1, made, TRANSFORMED_GET_TRANSFORM)(made, (DWORD)read);
        words("transformed.matrix", read, 7);
        if (i == 0) {
            faces("transformed", made);
            owned("transformed", made);
        }
        line("transformed.release", SLOT(CALL0, made, GEOMETRY_RELEASE)(made));
    }
    made = UNTOUCHED;
    made_line("transformed.foreign", SLOT(CALL3, factory, FACTORY_CREATE_TRANSFORMED_GEOMETRY)(factory, (DWORD)foreign, (DWORD)matrices[0], (DWORD)&made), &made);
    line("source.release", SLOT(CALL0, source, GEOMETRY_RELEASE)(source));
    line("foreign.release", SLOT(CALL0, foreign, GEOMETRY_RELEASE)(foreign));
}

static void counts(const char *name, void *path) {
    DWORD segments = FILL, figures = FILL, hr;
    put(name);
    put(".segments=");
    hr = SLOT(CALL1, path, PATH_GET_SEGMENT_COUNT)(path, (DWORD)&segments);
    put_hex(hr);
    put(" ");
    put_hex(segments);
    put(" figures=");
    hr = SLOT(CALL1, path, PATH_GET_FIGURE_COUNT)(path, (DWORD)&figures);
    put_hex(hr);
    put(" ");
    put_hex(figures);
    put("\r\n");
}

/* 口への一つの呼び出し (文字ごと): b 塗る図形・h 塗らない図形を始める、l 線、L 三つの線、c 曲線、q 二次の曲線、a 弧、e 開いて・z 閉じて
 * 終わる、x 知らない終わり方、g 知らない始め方、r 始めの点への線、d NaN と無限大への線、n 点の無い線、v 点の無い曲線、B 二つの曲線、D 三つの
 * 二次の曲線、A 知らない向きと大きさの弧、S 知らない向きの弧、Z 知らない大きさの弧、N NaN と無限大の弧、H 負の縦の半径、I -0 の半径、J 負の NaN の半径、0 から 9 は arcs の弧、w 巻き数の塗り、f 知らない塗り、s 線の旗、t 知らない旗、C 閉じる。 */
static void feed(void *sink, const char *steps) {
    static const DWORD points[12] = {ONE, TWO, TEN, TWO, TEN, TEN, TWO, TWO, ONE, ONE, ZERO, TEN};
    static const DWORD arc[7] = {TEN, TEN, ONE, TWO, ZERO, 1, 0};
    static const DWORD strange[7] = {TEN, TEN, ONE, TWO, ZERO, 7, 7};
    static const DWORD swept[7] = {TEN, TEN, ONE, TWO, ZERO, 7, 0};
    static const DWORD sized[7] = {TEN, TEN, ONE, TWO, ZERO, 0, 7};
    static const DWORD low[7] = {TEN, TEN, ONE, MINUS, ZERO, 1, 0};
    static const DWORD negative_zero[7] = {TEN, TEN, 0x80000000u, 0x80000000u, ZERO, 1, 0};
    static const DWORD negative_nan[7] = {TEN, TEN, 0xFFC01234u, TWO, ZERO, 1, 0};
    static const DWORD endless[7] = {NAN, TEN, MINUS, ENDLESS, NAN, 1, 1};
    /* 点・半径・傾き・向き・大きさ。一つの欄だけを変えた弧と、始めの点で終わる弧と、大きい弧。 */
    static const DWORD arcs[10][7] = {
        {NAN, TEN, ONE, TWO, ZERO, 1, 0}, {ENDLESS, TEN, ONE, TWO, ZERO, 1, 0}, {TEN, TEN, NAN, TWO, ZERO, 1, 0}, {TEN, TEN, ENDLESS, TWO, ZERO, 1, 0},
        {TEN, TEN, MINUS, TWO, ZERO, 1, 0}, {TEN, TEN, ZERO, TWO, ZERO, 1, 0}, {TEN, TEN, ONE, TWO, NAN, 1, 0}, {TEN, TEN, ONE, TWO, ENDLESS, 1, 0},
        {ZERO, ZERO, ONE, TWO, ZERO, 1, 0}, {HUGE, HUGE, HUGE, HUGE, ZERO, 1, 0},
    };
    for (; *steps != 0; steps++) {
        switch (*steps) {
        case 'b': SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, ZERO, ZERO, 0); break;
        case 'h': SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, ZERO, ZERO, 1); break;
        case 'l': SLOT(CALL2, sink, SINK_ADD_LINE)(sink, TEN, ONE); break;
        case 'L': SLOT(CALL2, sink, SINK_ADD_LINES)(sink, (DWORD)points, 3); break;
        case 'c': SLOT(CALL1, sink, SINK_ADD_BEZIER)(sink, (DWORD)points); break;
        case 'q': SLOT(CALL1, sink, SINK_ADD_QUADRATIC_BEZIER)(sink, (DWORD)points); break;
        case 'a': SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)arc); break;
        case 'e': SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 0); break;
        case 'z': SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 1); break;
        case 'x': SLOT(CALL1, sink, SINK_END_FIGURE)(sink, 7); break;
        case 'w': SLOT(CALL1, sink, SINK_SET_FILL_MODE)(sink, 1); break;
        case 'f': SLOT(CALL1, sink, SINK_SET_FILL_MODE)(sink, 7); break;
        case 's': SLOT(CALL1, sink, SINK_SET_SEGMENT_FLAGS)(sink, 1); break;
        case 't': SLOT(CALL1, sink, SINK_SET_SEGMENT_FLAGS)(sink, 16); break;
        case 'g': SLOT(CALL3, sink, SINK_BEGIN_FIGURE)(sink, ZERO, ZERO, 7); break;
        case 'r': SLOT(CALL2, sink, SINK_ADD_LINE)(sink, ZERO, ZERO); break;
        case 'd': SLOT(CALL2, sink, SINK_ADD_LINE)(sink, NAN, ENDLESS); break;
        case 'n': SLOT(CALL2, sink, SINK_ADD_LINES)(sink, (DWORD)points, 0); break;
        case 'v': SLOT(CALL2, sink, SINK_ADD_BEZIERS)(sink, (DWORD)points, 0); break;
        case 'B': SLOT(CALL2, sink, SINK_ADD_BEZIERS)(sink, (DWORD)points, 2); break;
        case 'D': SLOT(CALL2, sink, SINK_ADD_QUADRATIC_BEZIERS)(sink, (DWORD)points, 3); break;
        case 'A': SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)strange); break;
        case 'S': SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)swept); break;
        case 'Z': SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)sized); break;
        case 'N': SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)endless); break;
        case 'H': SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)low); break;
        case 'I': SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)negative_zero); break;
        case 'J': SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)negative_nan); break;
        case 'C': line("sink.close", SLOT(CALL0, sink, SINK_CLOSE)(sink)); break;
        default:
            if (*steps >= '0' && *steps <= '9') {
                SLOT(CALL1, sink, SINK_ADD_ARC)(sink, (DWORD)arcs[*steps - '0']);
            }
            break;
        }
    }
}

static void *path(void) {
    void *made = UNTOUCHED;
    made_line("path", SLOT(CALL1, factory, FACTORY_CREATE_PATH_GEOMETRY)(factory, (DWORD)&made), &made);
    return made;
}

static void paths(void) {
    static const char *const steps[] = {
        "C", "blzC", "bleC", "bLzbceC", "hlzC", "bqzC", "bazC", "bzC", "beC", "bC", "blC", "lC", "zC", "bblzC", "blzzC", "blzlC",
        "wblzC", "blwzC", "blzwC", "fblzC", "sblzC", "tblzC", "bslsLzC", "blxC", "blzCC", "blzCblzC", "blzCw",
        "gC", "glzC", "bglzC", "xC", "bxzC", "blrzC", "brzC", "bdzC", "bnzC", "nC", "bvzC", "bBzC", "bDzC", "bAzC", "AC", "bSzC", "bZzC", "bNzC", "bAlzxC", "ACbA", "blAfC", "b0zC", "b1zC", "b2zC", "b3zC", "b4zC", "b5zC", "b6zC", "b7zC", "b8zC", "b9zC", "bdazC", "bdlazC", "bHzC", "bIzC", "bJzC", "fbC", "bfC", "lfzC", "flC", "bfe",
        "blzgC", "blzfC", "bzbzC", "bcqazC",
    };
    void *made, *sink, *again;
    DWORD i;
    made = path();
    faces("path", made);
    owned("path", made);
    counts("path.new", made);
    sink = UNTOUCHED;
    made_line("path.open", SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)&sink), &sink);
    line("path.open.refs", references(made));
    faces("sink", sink);
    again = UNTOUCHED;
    made_line("path.open.again", SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)&again), &again);
    counts("path.opened", made);
    line("sink.release", SLOT(CALL0, sink, SINK_RELEASE)(sink));
    counts("path.dropped", made);
    again = UNTOUCHED;
    made_line("path.open.dropped", SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)&again), &again);
    line("path.release", SLOT(CALL0, made, GEOMETRY_RELEASE)(made));
    for (i = 0; i < sizeof steps / sizeof steps[0]; i++) {
        put("steps ");
        put(steps[i]);
        put("\r\n");
        made = path();
        sink = NULL;
        SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)&sink);
        feed(sink, steps[i]);
        counts("path.after", made);
        line("path.after.refs", references(made));
        again = UNTOUCHED;
        made_line("path.reopen", SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)&again), &again);
        line("sink.release", SLOT(CALL0, sink, SINK_RELEASE)(sink));
        line("path.release", SLOT(CALL0, made, GEOMETRY_RELEASE)(made));
    }
    /* 図形を先に放した口。 */
    made = path();
    sink = NULL;
    SLOT(CALL1, made, PATH_OPEN)(made, (DWORD)&sink);
    line("path.first.release", SLOT(CALL0, made, GEOMETRY_RELEASE)(made));
    feed(sink, "blzC");
    line("sink.last.release", SLOT(CALL0, sink, SINK_RELEASE)(sink));
}

static void style(const char *name, const DWORD *properties, const DWORD *dashes, DWORD count) {
    typedef float(WINAPI *GET)(void *);
    static const DWORD getters[] = {STROKE_GET_START_CAP, STROKE_GET_END_CAP, STROKE_GET_DASH_CAP, STROKE_GET_LINE_JOIN, STROKE_GET_DASH_STYLE, STROKE_GET_DASHES_COUNT};
    void *made = UNTOUCHED;
    DWORD got[8], i;
    float value;
    made_line(name, SLOT(CALL4, factory, FACTORY_CREATE_STROKE_STYLE)(factory, (DWORD)properties, (DWORD)dashes, count, (DWORD)&made), &made);
    if (kind_of(made) != 1) {
        return;
    }
    for (i = 0; i < 6; i++) {
        got[i] = SLOT(CALL0, made, getters[i])(made);
    }
    value = SLOT(GET, made, STROKE_GET_MITER_LIMIT)(made);
    got[6] = *(const DWORD *)&value;
    value = SLOT(GET, made, STROKE_GET_DASH_OFFSET)(made);
    got[7] = *(const DWORD *)&value;
    words("style.get", got, 8);
    for (i = 0; i < 8; i += 3) {
        fill(got, 8);
        SLOT(CALL2, made, STROKE_GET_DASHES)(made, (DWORD)got, i);
        words("style.dashes", got, 8);
    }
    if (properties[5] == 1 && properties[0] == 0) {
        faces("style", made);
        owned("style", made);
    }
    line("style.release", SLOT(CALL0, made, STROKE_RELEASE)(made));
}

static void styles(void) {
    /* 始めの端・終わりの端・点線の端・角・尖りの限り・点線の種類・ずれ。 */
    static const DWORD usual[7] = {0, 0, 0, 0, TEN, 0, ZERO};
    static const DWORD dashes[7] = {ONE, TWO, ZERO, MINUS, NAN, ENDLESS, TEN};
    DWORD properties[7], field, value, count;
    for (field = 0; field < 7; field++) {
        static const DWORD floats[] = {ZERO, MINUS, NAN, ENDLESS};
        DWORD limit = field == 4 || field == 6 ? 4 : 7;
        for (value = 0; value < limit; value++) {
            DWORD at;
            for (at = 0; at < 7; at++) {
                properties[at] = usual[at];
            }
            properties[field] = field == 4 || field == 6 ? floats[value] : value;
            style("style", properties, NULL, 0);
        }
    }
    for (value = 0; value < 7; value++) {
        for (count = 0; count < 8; count += 7) {
            DWORD at;
            for (at = 0; at < 7; at++) {
                properties[at] = usual[at];
            }
            properties[5] = value;
            style("style.custom", properties, dashes, count);
            style("style.missing", properties, NULL, count);
        }
    }
}

static void blocks(void) {
    static const DWORD description[13] = {1, 2, 3, 4, 5, 6, TWO, ONE, ZERO, NAN, TEN, MINUS, 99};
    static const DWORD plain[13] = {0, 0, 0, 0, 0, 0, ONE, ZERO, ZERO, ONE, ZERO, ZERO, 99};
    void *made = UNTOUCHED, *text;
    DWORD got[13], pass;
    for (pass = 0; pass < 3; pass++) {
        const DWORD *from = pass == 0 ? NULL : (pass == 1 ? description : plain);
        made = UNTOUCHED;
        made_line("block", SLOT(CALL3, factory, FACTORY_CREATE_DRAWING_STATE_BLOCK)(factory, (DWORD)from, 0, (DWORD)&made), &made);
        if (kind_of(made) != 1) {
            continue;
        }
        fill(got, 13);
        SLOT(CALL1, made, BLOCK_GET_DESCRIPTION)(made, (DWORD)got);
        words("block.get", got, 13);
        SLOT(CALL1, made, BLOCK_SET_DESCRIPTION)(made, (DWORD)(pass == 1 ? plain : description));
        fill(got, 13);
        SLOT(CALL1, made, BLOCK_GET_DESCRIPTION)(made, (DWORD)got);
        words("block.set", got, 13);
        text = UNTOUCHED;
        SLOT(CALL1, made, BLOCK_GET_TEXT_RENDERING_PARAMS)(made, (DWORD)&text);
        line("block.text", kind_of(text));
        if (pass == 0) {
            faces("block", made);
            owned("block", made);
        }
        line("block.release", SLOT(CALL0, made, BLOCK_RELEASE)(made));
    }
}

void entry(void) {
    DWORD dpi[3];
    void *left;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2dfact: start\r\n");
    factories();
    factory_errors("factory.errors.alone");
    factory_orders();
    made_line("factory", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &factory), &factory);
    made_line("other", D2D1CreateFactory(0, d2d_faces[1].iid, NULL, &other), &other);
    line("other.same", (DWORD)(factory == other));
    factory_errors("factory.errors.kept");
    faces("factory", factory);
    fill(dpi, 3);
    SLOT(CALL2, factory, FACTORY_GET_DESKTOP_DPI)(factory, (DWORD)&dpi[0], (DWORD)&dpi[1]);
    words("dpi", dpi, 3);
    line("reload", SLOT(CALL0, factory, FACTORY_RELOAD_SYSTEM_METRICS)(factory));
    SetLastError(1234);
    shapes();
    groups();
    transformed();
    paths();
    styles();
    blocks();
    line("last_error", GetLastError());
    /* 工場を先に放しても、図形は工場を持ち続ける。 */
    left = rectangle_of(factory);
    line("factory.release", SLOT(CALL0, factory, FACTORY_RELEASE)(factory));
    owned("left", left);
    line("left.release", SLOT(CALL0, left, GEOMETRY_RELEASE)(left));
    line("other.release", SLOT(CALL0, other, FACTORY_RELEASE)(other));
    put("d2dfact: end\r\n");
    ExitProcess(42);
}
