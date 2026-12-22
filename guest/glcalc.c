/*
 * 描画の文脈の計算と丸めの縦断シナリオ (opengl32 の「GDI Generic」)。乱数は同じ種の線形合同法で作る。
 *
 * - inverse: 行列と、その行列で切り取る面 (四つの単位の式と一つの任意の式) を目の座標にした語。逆行列の列そのもの。
 * - aim: 光の位置と円錐の向きを、行列ごとに読み返した語。
 * - stale.*: 逆の無い行列のとき、どの行列の逆を使うか。
 * - project: glFrustum と glOrtho。turn: glRotatef。
 * - maps: 評価器の機能 (0xD90 からの 9 個と 0xDB0 からの 9 個) を入れ切りし、積んで戻したときに入っているもの。
 * - inside: glBegin と glEnd の間の、読む関数の答え。
 * - index・store: 色の番号と、画像の並びの整数への変え方。
 */
#include "out.h"
#include "glcanvas.h"
#include "glread.h"

static DWORD seed = 1;

static DWORD next(DWORD below) {
    seed = seed * 214013u + 2531011u;
    return (seed >> 16) % below;
}

/* -limit から limit まで。二進で割り切れない数。 */
static float number(DWORD limit) {
    return (float)((int)next(2 * limit * 317 + 1) - (int)(limit * 317)) / 317.0f;
}

static void singles(const float *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(word(values, i));
    }
}

/* 読み返す倍精度は、どれも単精度を広げた値。違えば全ての語を書く。 */
static void doubles(const double *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        float narrow = (float)values[i];
        double wide = narrow;
        put(" ");
        put_hex(word(&narrow, 0));
        if (word(&wide, 0) != word(values, 2 * i) || word(&wide, 1) != word(values, 2 * i + 1)) {
            put("=");
            put_hex(word(values, 2 * i + 1));
            put_hex(word(values, 2 * i));
        }
    }
}

enum { SCALE, FLAT_XY, XY, AFFINE, ANY, KINDS };

static void make(float *m, DWORD kind) {
    DWORD i;
    for (i = 0; i < 16; i++) {
        DWORD column = i / 4;
        DWORD row = i % 4;
        BOOL used = kind == ANY || (row < 3 && (column == 3 || column == row || kind == AFFINE || (kind == XY && column < 2 && row < 2)));
        if (kind == FLAT_XY) {
            used = row < 2 && (column == 3 || column < 2);
        }
        m[i] = used ? number(2) : (float)(column == row);
    }
}

static void plane(const char *kind, const double *equation) {
    double got[4];
    glClipPlane(0x3000, equation);
    glGetClipPlane(0x3000, got);
    put(kind);
    doubles(got, 4);
}

static void inverses(void) {
    static const double units[4][4] = {{1, 0, 0, 0}, {0, 1, 0, 0}, {0, 0, 1, 0}, {0, 0, 0, 1}};
    DWORD round;
    DWORD i;
    for (round = 0; round < 40; round++) {
        float m[16];
        float place[4];
        float aim[4];
        double any[4];
        make(m, round % KINDS);
        glLoadMatrixf(m);
        put("inverse");
        singles(m, 16);
        put("\r\n");
        for (i = 0; i < 4; i++) {
            plane(" |", units[i]);
            any[i] = number(3);
        }
        for (i = 0; i < 4; i++) {
            place[i] = number(3);
            aim[i] = number(3);
        }
        put("\r\nplane");
        doubles(any, 4);
        plane(" |", any);
        put("\r\naim");
        singles(place, 4);
        put(" |");
        singles(aim, 3);
        put(" |");
        glLightfv(0x4001, 0x1203, place);
        glLightfv(0x4001, 0x1204, aim);
        glGetLightfv(0x4001, 0x1203, place);
        glGetLightfv(0x4001, 0x1204, aim);
        singles(place, 4);
        put(" |");
        singles(aim, 3);
        put("\r\n");
    }
    line("inverse.error", glGetError());
}

static void stale(void) {
    static const double one[4] = {1, 1, 1, 1};
    static const float flat[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1};
    glLoadIdentity();
    glScalef(2, 4, 8);
    plane("stale.used", one);
    glLoadMatrixf(flat);
    plane("\r\nstale.after_used", one);
    glLoadIdentity();
    glLoadMatrixf(flat);
    plane("\r\nstale.after_unused_identity", one);
    glLoadIdentity();
    glScalef(2, 2, 2);
    glLoadMatrixf(flat);
    plane("\r\nstale.after_unused_scale", one);
    glLoadIdentity();
    glScalef(16, 16, 16);
    plane("\r\nstale.sixteen", one);
    glPushMatrix();
    glLoadMatrixf(flat);
    plane("\r\nstale.pushed", one);
    glLoadIdentity();
    glScalef(4, 4, 4);
    plane("\r\nstale.four", one);
    glPushMatrix();
    glPushMatrix();
    glPopMatrix();
    glPopMatrix();
    glPopMatrix();
    plane("\r\nstale.popped", one);
    glPushMatrix();
    glPushMatrix();
    glLoadMatrixf(flat);
    plane("\r\nstale.deeper", one);
    glPopMatrix();
    glLoadMatrixf(flat);
    plane("\r\nstale.second_flat", one);
    glPopMatrix();
    glScalef(1, 1, 0);
    plane("\r\nstale.scaled_flat", one);
    glLoadIdentity();
    glRotatef(90, 0, 0, 1);
    glTranslatef(1, 2, 3);
    plane("\r\nstale.steps", one);
    glLoadIdentity();
    put("\r\n");
    line("stale.error", glGetError());
}

static void projections(void) {
    DWORD round;
    DWORD i;
    float got[16];
    for (round = 0; round < 24; round++) {
        double edges[6];
        for (i = 0; i < 6; i++) {
            edges[i] = (double)(int)(next(6001) + (i < 4 ? 0 : 6002)) / 1000.0 - (i < 4 ? 3.0 : 5.9);
        }
        put(round % 2 ? "ortho" : "frustum");
        for (i = 0; i < 6; i++) {
            put(" ");
            put_hex(word(edges, 2 * i + 1));
            put_hex(word(edges, 2 * i));
        }
        put(" |");
        glLoadIdentity();
        if (round % 2) {
            glOrtho(edges[0], edges[1], edges[2], edges[3], edges[4], edges[5]);
        } else {
            glFrustum(edges[0], edges[1], edges[2], edges[3], edges[4], edges[5]);
        }
        glGetFloatv(0xBA6, got);
        singles(got, 16);
        put("\r\n");
    }
    for (round = 0; round < 16; round++) {
        float turn[4];
        turn[0] = number(400);
        for (i = 1; i < 4; i++) {
            turn[i] = round % 4 == i ? 0.0f : number(2);
        }
        if (round > 12) {
            turn[1] = turn[2] = turn[3] = 0.0f;
        }
        put("turn");
        singles(turn, 4);
        put(" |");
        glLoadIdentity();
        glRotatef(turn[0], turn[1], turn[2], turn[3]);
        glGetFloatv(0xBA6, got);
        singles(got, 16);
        put("\r\n");
    }
    glLoadIdentity();
    line("project.error", glGetError());
}

static void on(DWORD base) {
    DWORD bits = 0;
    DWORD i;
    for (i = 0; i < 9; i++) {
        bits |= (DWORD)(glIsEnabled(base + i) != 0) << i;
    }
    put(" ");
    put_hex(bits);
}

static void maps(DWORD base) {
    DWORD round;
    DWORD i;
    for (i = 0; i < 9; i++) {
        glDisable(base + i);
    }
    put("maps");
    on(base);
    put("\r\n");
    for (round = 0; round < 120; round++) {
        DWORD cap = base + next(9);
        DWORD kind = next(8);
        if (kind == 0) {
            put("push 0x00000000");
            glPushAttrib(0x10000);
        } else if (kind == 1) {
            put("pop 0x00000000");
            glPopAttrib();
        } else {
            put(kind < 5 ? "enable " : "disable ");
            put_hex(cap);
            if (kind < 5) {
                glEnable(cap);
            } else {
                glDisable(cap);
            }
        }
        on(base);
        put("\r\n");
    }
    while (glGetError() == 0x503 || glGetError() == 0x504) {
    }
    for (i = 0; i < 16; i++) {
        glPopAttrib();
    }
    line("maps.error", glGetError());
}

static const float amounts[] = {0.0f, 0.03125f, 0.0625f, 0.09f, 0.25f, 0.4f, 0.5f, 0.75f, 1.5f, 2.5f, 3.72f, 254.99f, 255.0f, 255.97f, 256.0f, 4095.97f, 70000.3f, 1e9f, 3e9f, 1e30f};

static void indexes(const char *name) {
    Answer answer;
    DWORD i;
    DWORD sign;
    for (i = 0; i < sizeof amounts / sizeof amounts[0]; i++) {
        for (sign = 0; sign < 2; sign++) {
            float amount = sign ? -amounts[i] : amounts[i];
            glClearIndex(amount);
            glIndexf(amount);
            put(name);
            singles(&amount, 1);
            read(0xC20, &answer);
            put(" ");
            put_hex((DWORD)answer.integers[0]);
            singles(answer.singles, 1);
            read(0xB01, &answer);
            put(" ");
            put_hex((DWORD)answer.integers[0]);
            singles(answer.singles, 1);
            put("\r\n");
        }
    }
    glIndexMask(0xFFFFFFFFu);
    read(0xC21, &answer);
    show(name, 0xC21, &answer);
    glIndexMask(0x12345678u);
    read(0xC21, &answer);
    show(name, 0xC21, &answer);
    for (i = 0; i < 4; i++) {
        static const float color[4] = {0.2f, 0.668f, -3.0f, 100.0f};
        glLightfv(0x4000, 0x1200, color);
        glLightModelfv(0xB53, color);
        glMaterialfv(0x404, 0x1600, color);
        glFogfv(0xB66, color);
    }
    read(0xB53, &answer);
    show(name, 0xB53, &answer);
    read(0xB66, &answer);
    show(name, 0xB66, &answer);
    glGetLightfv(0x4000, 0x1200, answer.singles);
    glGetMaterialfv(0x404, 0x1600, answer.singles + 4);
    put(name);
    put(" colors");
    singles(answer.singles, 8);
    put("\r\n");
    line("index.error", glGetError());
}

static void stores(void) {
    static const DWORD names[] = {0xCF0, 0xCF1, 0xCF2, 0xCF5, 0xD10, 0xD12};
    DWORD i;
    DWORD n;
    DWORD sign;
    for (n = 0; n < 6; n++) {
        for (i = 0; i < sizeof amounts / sizeof amounts[0]; i++) {
            for (sign = 0; sign < 2; sign++) {
                float amount = sign ? -amounts[i] : amounts[i];
                int now = 0;
                if (names[n] < 0xD00) {
                    glPixelStoref(names[n], amount);
                } else {
                    glPixelTransferf(names[n], amount);
                }
                put("store ");
                put_hex(names[n]);
                singles(&amount, 1);
                put(" ");
                put_hex(glGetError());
                glGetIntegerv(names[n], &now);
                put(" ");
                put_hex((DWORD)now);
                put("\r\n");
            }
        }
    }
}

#define INSIDE(call)                        \
    do {                                    \
        glBegin(4);                         \
        put("inside " #call " ");           \
        put_hex((DWORD)(call));             \
        glEnd();                            \
        put(" ");                           \
        put_hex(glGetError());              \
        put(" ");                           \
        put_hex(glGetError());              \
        put("\r\n");                        \
    } while (0)

/* glBegin と glEnd の間の、読む関数一つごとの答えと誤り。 */
static void inside(void) {
    int value = 0x55;
    INSIDE(glGetError());
    INSIDE(glGetString(0x1F00) != NULL);
    INSIDE(glGetString(0x1F05) != NULL);
    INSIDE(glIsEnabled(0xBD0));
    INSIDE(glIsEnabled(1));
    INSIDE((glGetIntegerv(0xD36, &value), value));
    INSIDE((glFlush(), 0));
    glEnable(1);
    INSIDE(glGetError());
    glEnable(1);
    INSIDE(glGetString(0x1F00) != NULL);
}

static HGLRC start(int bits, int format) {
    PIXELFORMATDESCRIPTOR want;
    HBITMAP bitmap;
    HDC dc = gl_dib(bits, 16, 16, &bitmap);
    HGLRC context;
    DescribePixelFormat(dc, format, sizeof want, &want);
    line("set", (DWORD)SetPixelFormat(dc, format, &want));
    context = wglCreateContext(dc);
    line("current", (DWORD)wglMakeCurrent(dc, context));
    return context;
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    start(32, 1);
    inverses();
    stale();
    projections();
    maps(0xD90);
    maps(0xDB0);
    indexes("color");
    stores();
    inside();
    start(32, 9);
    indexes("index32");
    start(8, 29);
    indexes("index8");
    start(4, 36);
    indexes("index4");
    wglMakeCurrent(NULL, NULL);
    put("glcalc: exit\r\n");
    ExitProcess(42);
}
