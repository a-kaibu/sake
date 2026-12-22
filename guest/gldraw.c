/*
 * 形を描く関数 (opengl32 の「GDI Generic」) のうち、kikizake の照合に無いところ。
 *
 * - raster.*・vertex.*・rect.*: 引数の形ごとの、ラスタの位置と、描いた画素と奥行き。
 * - place.*: 見える範囲と切り取る面の外のラスタの位置と、一緒に決まる色・番号・距離。
 * - pattern.*: 多角形の模様の、glPixelStore の並びでの読み書き。
 * - inside・none: glBegin と glEnd の間と、文脈の無いとき。
 * - deep.*: 奥行きがちょうど 1 の端から変わる線と三角形の、面の値。
 * - many.*: 頂点の多い形。
 * - number.*: 範囲の外の色の番号の、ラスタの位置の番号。
 * - light・index: 乱数の光と材質での、ラスタの位置の色。乱数は同じ種の線形合同法で作る。
 */
#include "glbits.h"

#define WIDE 16
#define HIGH 12

static BYTE *pixels;
static DWORD seed = 1;

static DWORD next(DWORD below) {
    seed = seed * 214013u + 2531011u;
    return (seed >> 16) % below;
}

/* -limit から limit まで。二進で割り切れない数。 */
static float number(DWORD limit) {
    return (float)((int)next(2 * limit * 317 + 1) - (int)(limit * 317)) / 317.0f;
}

static void words(const float *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(((const volatile DWORD *)values)[i]);
    }
}

static void fresh(void) {
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
}

/* ラスタの位置と、使えるかと、誤り。 */
static void raster(const char *name) {
    float place[4];
    int valid;
    glGetFloatv(0xB07, place);
    glGetIntegerv(0xB08, &valid);
    put(name);
    words(place, 4);
    put(" ");
    put_hex((DWORD)valid);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

/* 描いた画素の、列と行と奥行き。 */
static void lit(const char *name) {
    static DWORD colors[WIDE * HIGH];
    static float depths[WIDE * HIGH];
    DWORD i;
    glReadPixels(0, 0, WIDE, HIGH, GL_RGBA, GL_UNSIGNED_BYTE, colors);
    glReadPixels(0, 0, WIDE, HIGH, GL_DEPTH_COMPONENT, GL_FLOAT, depths);
    put(name);
    for (i = 0; i < WIDE * HIGH; i++) {
        if ((colors[i] & 0xFFFFFFu) != 0) {
            put(" ");
            put_hex(i % WIDE << 16 | i / WIDE);
            words(depths + i, 1);
        }
    }
    put(" ");
    put_hex(glGetError());
    put("\r\n");
    fresh();
}

#define FORMS(call, show, begin, end)                                          \
    static void call##_forms(void) {                                           \
        static const double d[] = {7.1, 5.3, 1.7, 2.1};                        \
        static const float f[] = {7.1f, 5.3f, 1.7f, 2.1f};                     \
        static const int i[] = {7, 5, 1, 2};                                   \
        static const short s[] = {7, 5, -1, 2};                                \
        begin; call##2d(d[0], d[1]); end; show(#call "2d");                    \
        begin; call##2dv(d); end; show(#call "2dv");                           \
        begin; call##2f(f[0], f[1]); end; show(#call "2f");                    \
        begin; call##2fv(f); end; show(#call "2fv");                           \
        begin; call##2i(i[0], i[1]); end; show(#call "2i");                    \
        begin; call##2iv(i); end; show(#call "2iv");                           \
        begin; call##2s(s[0], s[1]); end; show(#call "2s");                    \
        begin; call##2sv(s); end; show(#call "2sv");                           \
        begin; call##3d(d[0], d[1], d[2]); end; show(#call "3d");              \
        begin; call##3dv(d); end; show(#call "3dv");                           \
        begin; call##3f(f[0], f[1], f[2]); end; show(#call "3f");              \
        begin; call##3fv(f); end; show(#call "3fv");                           \
        begin; call##3i(i[0], i[1], i[2]); end; show(#call "3i");              \
        begin; call##3iv(i); end; show(#call "3iv");                           \
        begin; call##3s(s[0], s[1], s[2]); end; show(#call "3s");              \
        begin; call##3sv(s); end; show(#call "3sv");                           \
        begin; call##4d(d[0], d[1], d[2], d[3]); end; show(#call "4d");        \
        begin; call##4dv(d); end; show(#call "4dv");                           \
        begin; call##4f(f[0], f[1], f[2], f[3]); end; show(#call "4f");        \
        begin; call##4fv(f); end; show(#call "4fv");                           \
        begin; call##4i(i[0], i[1], i[2], i[3]); end; show(#call "4i");        \
        begin; call##4iv(i); end; show(#call "4iv");                           \
        begin; call##4s(s[0], s[1], s[2], s[3]); end; show(#call "4s");        \
        begin; call##4sv(s); end; show(#call "4sv");                           \
        begin; call##4i(0x2000003, 0x4000005, 16777217, 0x1000001); end; show(#call "4i.large"); \
        begin; call##4d(1e30, 1e30, 0.0, 1e30); end; show(#call "4d.large");   \
        begin; call##4f(-7.0f, -5.0f, 1.0f, -1.0f); end; show(#call "4f.negative"); \
        begin; call##4f(0.0f, 0.0f, 0.0f, 0.0f); end; show(#call "4f.zero");   \
    }

FORMS(glRasterPos, raster, (void)0, (void)0)
FORMS(glVertex, lit, glBegin(0), glEnd())

static void rects(void) {
    static const double d[] = {2.6, 1.4, 5.5, 3.6};
    static const float f[] = {2.6f, 1.4f, 5.5f, 3.6f};
    static const int i[] = {2, 1, 5, 3};
    static const short s[] = {2, 1, 5, 3};
    static const BYTE off = 0;
    glRectd(d[0], d[1], d[2], d[3]);
    lit("glRectd");
    glRectdv(d, d + 2);
    lit("glRectdv");
    glRectf(f[0], f[1], f[2], f[3]);
    lit("glRectf");
    glRectfv(f, f + 2);
    lit("glRectfv");
    glRecti(i[0], i[1], i[2], i[3]);
    lit("glRecti");
    glRectiv(i, i + 2);
    lit("glRectiv");
    glRects(s[0], s[1], s[2], s[3]);
    lit("glRects");
    glRectsv(s, s + 2);
    lit("glRectsv");
    glRectiv(i + 2, i);
    lit("glRectiv.turned");
    /* 角の順で表と裏が決まり、辺の印は使わず、変えない。 */
    glEnable(0xB44);
    glRecti(5, 1, 2, 3);
    lit("rect.culled");
    glCullFace(0x404);
    glRecti(5, 1, 2, 3);
    lit("rect.back");
    glCullFace(0x405);
    glDisable(0xB44);
    glPolygonMode(0x408, 0x1B01);
    glEdgeFlagv(&off);
    glRecti(2, 1, 5, 4);
    lit("rect.outline");
    glEdgeFlag(1);
    glPolygonMode(0x408, 0x1B02);
}

/* ラスタの位置と一緒に決まる値。 */
static void place(const char *name, float x, float y, float z, float w) {
    float color[4];
    float index;
    float texture[4];
    float distance;
    glRasterPos4f(x, y, z, w);
    raster(name);
    glGetFloatv(0xB04, color);
    glGetFloatv(0xB05, &index);
    glGetFloatv(0xB06, texture);
    glGetFloatv(0xB09, &distance);
    put(" ");
    words(color, 4);
    words(&index, 1);
    words(texture, 4);
    words(&distance, 1);
    put("\r\n");
}

static void places(void) {
    static const double low[4] = {1, 0, 0, -3};
    static const float shift[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0.25f, 0.5f, 0.0f, 2.0f};
    glColor4f(0.3f, 1.7f, -0.4f, 0.6f);
    glIndexf(300.7f);
    place("place.inside", 7.5f, 4.25f, 3.0f, 1.0f);
    glColor4f(0.1f, 0.2f, 0.3f, 0.4f);
    place("place.left", -0.01f, 4.0f, 0.0f, 1.0f);
    place("place.edge", 0.0f, 12.0f, 8.0f, 1.0f);
    place("place.right", 16.01f, 4.0f, 0.0f, 1.0f);
    place("place.near", 3.0f, 4.0f, 8.01f, 1.0f);
    place("place.far", 3.0f, 4.0f, -8.0f, 1.0f);
    glClipPlane(0x3000, low);
    glEnable(0x3000);
    place("place.cut", 2.99f, 4.0f, 0.0f, 1.0f);
    place("place.on_plane", 3.0f, 4.0f, 0.0f, 1.0f);
    glDisable(0x3000);
    glDepthRange(0.75, 0.25);
    glViewport(3, 1, 7, 5);
    place("place.window", 7.5f, 4.25f, 3.0f, 1.0f);
    glViewport(0, 0, WIDE, HIGH);
    glDepthRange(0.0, 1.0);
    glMatrixMode(0x1700);
    glLoadMatrixf(shift);
    place("place.eye", 7.5f, 4.25f, 3.0f, 1.0f);
    place("place.eye4", 7.5f, 4.25f, -3.0f, 0.5f);
    glLoadIdentity();
    glMatrixMode(0x1702);
    glLoadMatrixf(shift);
    place("place.texture", 7.5f, 4.25f, 3.0f, 1.0f);
    glLoadIdentity();
    glMatrixMode(0x1700);
    glColor3f(1.0f, 1.0f, 1.0f);
}

static void patterns(void) {
    static BYTE bytes[400];
    static const int stores[][5] = {
        /* 逆のビット、行の長さ、飛ばす画素、飛ばす行、揃え */
        {0, 0, 0, 0, 4}, {1, 0, 0, 0, 1}, {0, 40, 0, 0, 8}, {0, 37, 5, 2, 1}, {1, 37, 5, 2, 2}, {1, 64, 3, 1, 4}, {0, 20, 0, 0, 1},
    };
    static const DWORD names[] = {1, 2, 4, 3, 5};
    DWORD i;
    DWORD k;
    glEnable(0xB42);
    for (i = 0; i < sizeof stores / sizeof stores[0]; i++) {
        wash(bytes, sizeof bytes);
        for (k = 0; k < 5; k++) {
            glPixelStorei(0xCF0 + names[k], stores[i][k]);
        }
        glPolygonStipple(bytes);
        line("pattern", glGetError());
        glRecti(0, 0, WIDE, HIGH);
        glFinish();
        dump("pattern.drawn", pixels, WIDE * 4, HIGH);
        glPixelStorei(0xD05, 4);
        wash(bytes, 128);
        glGetPolygonStipple(bytes);
        dump("pattern.plain", bytes, 32, 4);
        for (k = 0; k < 5; k++) {
            glPixelStorei(0xD00 + names[k], stores[i][k]);
        }
        wash(bytes, sizeof bytes);
        glGetPolygonStipple(bytes);
        dump("pattern.stored", bytes, 40, 10);
        for (k = 0; k < 4; k++) {
            glPixelStorei(0xD00 + names[k], 0);
            glPixelStorei(0xCF0 + names[k], 0);
        }
        fresh();
    }
    glPixelStorei(0xD05, 4);
    glPixelStorei(0xCF5, 4);
    glDisable(0xB42);
}

static void insides(void) {
    static BYTE bytes[128];
    static const float corner[] = {1, 2};
    glEnd();
    line("inside.end", glGetError());
    glVertex2i(3, 3);
    lit("inside.vertex");
    glRasterPos2i(1, 1);
    glBegin(0);
    glRecti(0, 0, 5, 5);
    glEnd();
    lit("inside.rect");
    glBegin(0);
    glRectfv(corner, corner);
    glRasterPos2i(5, 5);
    glVertex2f(4.5f, 4.5f);
    glPolygonStipple(bytes);
    glGetPolygonStipple(bytes);
    glEnd();
    raster("inside.raster");
    lit("inside.point");
    line("inside.bytes", bytes[0] | (DWORD)bytes[127] << 8);
}

static void nones(void) {
    static BYTE bytes[128];
    static const float corner[] = {1, 2, 3, 4};
    glBegin(0);
    glVertex4fv(corner);
    glVertex2i(1, 2);
    glEnd();
    glRectfv(corner, corner + 2);
    glRecti(0, 0, 1, 1);
    glRasterPos4fv(corner);
    glPolygonStipple(bytes);
    glGetPolygonStipple(bytes);
    line("none", glGetError());
    line("none.bytes", bytes[0]);
}

/* 画素の並びの奥行きの、32 ビットの整数。 */
static void depths(const char *name) {
    static DWORD values[WIDE * HIGH];
    DWORD x;
    DWORD y;
    glReadPixels(0, 0, WIDE, HIGH, GL_DEPTH_COMPONENT, 0x1405, values);
    for (y = 0; y < HIGH; y++) {
        for (x = 0; x < WIDE && values[y * WIDE + x] == 0xFFFFFFFFu; x++) {
        }
        if (x < WIDE) {
            put(name);
            put(" ");
            put_hex(y);
            for (x = 0; x < WIDE; x++) {
                put(" ");
                put_hex(values[y * WIDE + x]);
            }
            put("\r\n");
        }
    }
    line(name, glGetError());
    fresh();
}

static void deep(void) {
    glEnable(0xB71);
    glDepthFunc(0x207);
    glBegin(1);
    glVertex3f(1.5f, 1.5f, -8.0f);
    glVertex3f(6.5f, 2.5f, 8.0f);
    glEnd();
    depths("deep.line");
    glBegin(1);
    glVertex3f(6.5f, 2.5f, 8.0f);
    glVertex3f(1.5f, 1.5f, -8.0f);
    glEnd();
    depths("deep.back");
    glDepthRange(1.0, 0.5);
    glBegin(1);
    glVertex3f(1.5f, 1.5f, 8.0f);
    glVertex3f(1.5f, 6.5f, -8.0f);
    glEnd();
    depths("deep.upright");
    glDepthRange(0.0, 1.0);
    glBegin(4);
    glVertex3f(0.0f, 0.0f, -8.0f);
    glVertex3f(6.0f, 0.0f, -8.0f);
    glVertex3f(0.0f, 5.0f, 8.0f);
    glEnd();
    depths("deep.triangle");
    glBegin(4);
    glVertex3f(0.0f, 0.0f, -8.0f);
    glVertex3f(3.0f, 0.0f, -8.0f);
    glVertex3f(0.0f, 3.0f, -8.0f);
    glEnd();
    depths("deep.level");
    glBegin(0);
    glVertex3f(2.0f, 2.0f, -8.0f);
    glVertex3f(4.0f, 2.0f, 8.0f);
    glEnd();
    depths("deep.points");
    glRasterPos3f(3.0f, 3.0f, -8.0f);
    glDrawPixels(1, 1, GL_RGBA, GL_UNSIGNED_BYTE, pixels);
    depths("deep.pixels");
    glDepthFunc(0x201);
    glDisable(0xB71);
}

/* 頂点の多い形。色は頂点ごとに変わり、点線の数は形の終わりまで続く。 */
static void many(const char *name, DWORD mode, DWORD count, DWORD shade) {
    DWORD i;
    glShadeModel(shade);
    glBegin(mode);
    for (i = 0; i < count; i++) {
        glColor3ub((BYTE)(i * 7 + 1), (BYTE)(i * 13 + 5), (BYTE)(i * 29));
        if (mode == 2 || mode == 3 || mode == 1) {
            glVertex2f((float)(i * 5 % 31) * 0.5f, (float)(i * 3 % 23) * 0.5f);
        } else if (mode == 5 || mode == 8) {
            glVertex2f((float)(i % 97) * 0.17f, (i & 1) != 0 ? 1.0f + (float)(i / 97) : 0.0f + (float)(i / 97));
        } else {
            /* 角が増えるだけの、出っ張った形。 */
            float t = (float)i / (float)count;
            glVertex2f(16.0f * t, 12.0f * t * t);
        }
    }
    glEnd();
    line(name, glGetError());
    dump(" ", pixels, WIDE * 4, HIGH);
    glShadeModel(0x1D01);
    glColor3f(1.0f, 1.0f, 1.0f);
    fresh();
}

static void crowds(void) {
    glEnable(0xB24);
    glLineStipple(3, 0x1C47);
    many("many.strip", 3, 300, 0x1D01);
    many("many.loop", 2, 300, 0x1D00);
    many("many.lines", 1, 301, 0x1D01);
    glDisable(0xB24);
    many("many.points", 0, 700, 0x1D01);
    many("many.triangles", 5, 400, 0x1D01);
    many("many.flat", 5, 400, 0x1D00);
    many("many.quads", 8, 401, 0x1D00);
    many("many.fan", 6, 300, 0x1D00);
    many("many.polygon", 9, 300, 0x1D01);
    many("many.polygon_flat", 9, 300, 0x1D00);
}

static void vector(float *out4, DWORD limit) {
    DWORD i;
    for (i = 0; i < 4; i++) {
        out4[i] = number(limit);
    }
}

/* 乱数の光を一つ決める。 */
static void light(DWORD which) {
    float value[4];
    glEnable(0x4000 + which);
    vector(value, 1);
    glLightfv(0x4000 + which, 0x1200, value);
    vector(value, 2);
    glLightfv(0x4000 + which, 0x1201, value);
    vector(value, 2);
    glLightfv(0x4000 + which, 0x1202, value);
    vector(value, 4);
    if (next(2) == 0) {
        value[3] = (float)next(2);
    }
    glLightfv(0x4000 + which, 0x1203, value);
    vector(value, 1);
    glLightfv(0x4000 + which, 0x1204, value);
    glLightf(0x4000 + which, 0x1205, next(2) == 0 ? 0.0f : (float)next(1280) / 10.0f);
    glLightf(0x4000 + which, 0x1206, next(2) == 0 ? 180.0f : (float)next(900) / 10.0f);
    glLightf(0x4000 + which, 0x1207, next(2) == 0 ? 1.0f : (float)next(20) / 7.0f);
    glLightf(0x4000 + which, 0x1208, next(2) == 0 ? 0.0f : (float)next(20) / 17.0f);
    glLightf(0x4000 + which, 0x1209, next(2) == 0 ? 0.0f : (float)next(20) / 37.0f);
}

static void lights(DWORD rounds, BOOL is_index) {
    DWORD round;
    DWORD i;
    glEnable(0xB50);
    for (round = 0; round < rounds; round++) {
        float value[4];
        DWORD count = next(3) + 1;
        glLoadIdentity();
        if (next(2) == 0) {
            glScalef(0.5f, 0.75f, 1.25f);
        }
        for (i = 0; i < 8; i++) {
            glDisable(0x4000 + i);
        }
        for (i = 0; i < count; i++) {
            light(i * 3);
        }
        vector(value, 1);
        glLightModelfv(0xB53, value);
        glLightModeli(0xB51, (int)next(2));
        glLightModeli(0xB52, (int)next(2));
        for (i = 0x1200; i < 0x1203; i++) {
            vector(value, 1);
            glMaterialfv(0x408, i, value);
        }
        vector(value, 1);
        glMaterialfv(0x408, 0x1600, value);
        if (is_index) {
            value[0] = (float)next(40);
            value[1] = value[0] + (float)next(90) / 3.0f;
            value[2] = value[1] + (float)next(90) / 3.0f;
            glMaterialfv(0x408, 0x1603, value);
        }
        glMaterialf(0x408, 0x1601, next(4) == 0 ? 0.0f : (float)next(1280) / 10.0f);
        glNormal3f(number(1), number(1), number(1));
        if (next(2) == 0) {
            glEnable(0xBA1);
        } else {
            glDisable(0xBA1);
        }
        glRasterPos4f((float)next(160) / 10.0f, (float)next(120) / 10.0f, number(4), next(3) == 0 ? 2.0f : 1.0f);
        glGetFloatv(is_index ? 0xB05 : 0xB04, value);
        put(is_index ? "index" : "light");
        words(value, is_index ? 1 : 4);
        put("\r\n");
    }
    glLoadIdentity();
    line("light.error", glGetError());
}

/* 番号の形式の、範囲の外の番号。光の無いときと、材質の番号のとき。 */
static void numbers(void) {
    static const float values[] = {0.0f, 7.25f, 254.75f, 255.0f, 255.5f, 256.0f, 300.7f, 1000.25f, 1e10f, -0.25f, -1.0f, -9.43f, -256.0f, -300.25f, -1e10f};
    DWORD i;
    for (i = 0; i < sizeof values / sizeof values[0]; i++) {
        float index;
        float indexes[4] = {values[i], 0.0f, 2e10f, 0.0f};
        glIndexf(values[i]);
        glDisable(0xB50);
        glRasterPos2i(1, 1);
        glGetFloatv(0xB05, &index);
        put("number.current");
        words(&index, 1);
        glMaterialfv(0x408, 0x1603, indexes);
        glEnable(0xB50);
        glDisable(0x4000);
        glRasterPos2i(1, 1);
        glGetFloatv(0xB05, &index);
        words(&index, 1);
        indexes[2] = 100.0f;
        glMaterialfv(0x408, 0x1603, indexes);
        glRasterPos2i(1, 1);
        glGetFloatv(0xB05, &index);
        words(&index, 1);
        put("\r\n");
    }
    line("number.error", glGetError());
}

static HDC start(int bits, int format) {
    PIXELFORMATDESCRIPTOR want;
    HBITMAP bitmap;
    HDC dc = gl_surface(bits, FALSE, WIDE, HIGH, &bitmap, &pixels);
    DescribePixelFormat(dc, format, sizeof want, &want);
    SetPixelFormat(dc, format, &want);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    line("depth", want.depth_bits);
    glDisable(GL_DITHER);
    glMatrixMode(0x1701);
    glLoadIdentity();
    glOrtho(0.0, WIDE, 0.0, HIGH, -8.0, 8.0);
    glMatrixMode(0x1700);
    fresh();
    return dc;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    nones();
    start(32, 1);
    glEnable(0xB71);
    glRasterPos_forms();
    glVertex_forms();
    glDisable(0xB71);
    rects();
    places();
    patterns();
    insides();
    deep();
    crowds();
    lights(120, FALSE);
    start(32, 2);
    deep();
    start(8, 29);
    numbers();
    lights(80, TRUE);
    wglMakeCurrent(NULL, NULL);
    put("gldraw: exit\r\n");
    ExitProcess(42);
}
