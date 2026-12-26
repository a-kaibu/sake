/*
 * テクスチャを貼った形と画像 (opengl32 の「GDI Generic」) のうち、kikizake の照合に無いところ。
 *
 * - 名前は描くものの種類。種類ごとに、乱数のテクスチャ (次元・大きさ・縁・形式・拾い方・繰り返し方・合わせ方) と、
 *   霧・光・座標の作り方の組を貼って描き、面のバイトを読む。乱数は同じ種の線形合同法で作る。
 * - indexed: 色の番号の面では、テクスチャが付いていても変わらないこと。色を持つ画像は描けず、他の誤りと重なると
 *   どれが残るか。
 */
#include "glbits.h"

#define WIDE 12
#define HIGH 8
#define ONE 0xDE0u
#define TWO 0xDE1u

static BYTE *pixels;
static BYTE source[2048];
static DWORD seed = 7;

static DWORD next(DWORD below) {
    seed = seed * 214013u + 2531011u;
    return (seed >> 16) % below;
}

/* -limit から limit まで。二進で割り切れない数。 */
static float number(DWORD limit) {
    return (float)((int)next(2 * limit * 317 + 1) - (int)(limit * 317)) / 317.0f;
}

static float part(void) {
    return (float)next(256) / 255.0f;
}

static void turn(DWORD cap, BOOL is_on) {
    if (is_on) {
        glEnable(cap);
    } else {
        glDisable(cap);
    }
}

static int halved(int size) {
    return size > 1 ? size / 2 : 1;
}

/* 対象 `target` の、段のそろったテクスチャ。 */
static void cloth(DWORD target) {
    static const DWORD inner[] = {4, 3, 1, 2, 0x8049, 0x803C, 0x805B, 0x8045};
    static const DWORD smaller[] = {0x2600, 0x2601, 0x2700, 0x2701, 0x2702, 0x2703};
    static const DWORD wraps[] = {0x2900, 0x2901};
    static const DWORD modes[] = {0x2100, 0x2100, 0x2101, 0xBE2, 0x1E01};
    DWORD format = inner[next(8)];
    int border = (int)next(2);
    int width = 1 << next(4);
    int height = target == ONE ? 1 : 1 << next(4);
    int level = 0;
    float color[4];
    for (;;) {
        const BYTE *from = source + next(256);
        if (target == ONE) {
            glTexImage1D(ONE, level, (int)format, width + 2 * border, border, GL_RGBA, GL_UNSIGNED_BYTE, from);
        } else {
            glTexImage2D(TWO, level, (int)format, width + 2 * border, height + 2 * border, border, GL_RGBA, GL_UNSIGNED_BYTE, from);
        }
        if (width == 1 && height == 1) {
            break;
        }
        width = halved(width);
        height = halved(height);
        level++;
    }
    glTexParameteri(target, 0x2801, (int)smaller[next(6)]);
    glTexParameteri(target, 0x2800, (int)smaller[next(2)]);
    glTexParameteri(target, 0x2802, (int)wraps[next(2)]);
    glTexParameteri(target, 0x2803, (int)wraps[next(2)]);
    color[0] = part();
    color[1] = part();
    color[2] = part();
    color[3] = part();
    glTexParameterfv(target, 0x1004, color);
    color[0] = part();
    color[3] = part();
    glTexEnvfv(0x2300, 0x2201, color);
    glTexEnvi(0x2300, 0x2200, (int)modes[next(5)]);
}

/* 霧と光と、座標の作り方。 */
static void weather(void) {
    static const DWORD modes[] = {0x2601, 0x800, 0x801};
    static const DWORD ways[] = {0x2400, 0x2401, 0x2402};
    float color[4];
    turn(0xB60, next(2) == 0);
    glFogi(0xB65, (int)modes[next(3)]);
    glFogf(0xB62, 0.15f);
    glFogf(0xB63, 1.0f);
    glFogf(0xB64, 7.0f);
    color[0] = part();
    color[1] = part();
    color[2] = part();
    color[3] = part();
    glFogfv(0xB66, color);
    turn(0xB50, next(4) == 0);
    glEnable(0x4000);
    turn(0xC60, next(4) == 0);
    turn(0xC61, next(4) == 0);
    glTexGeni(0x2000, 0x2500, (int)ways[next(3)]);
    glTexGeni(0x2001, 0x2500, (int)ways[next(3)]);
    color[0] = number(1);
    color[1] = number(1);
    glTexGenfv(0x2000, 0x2501, color);
    glTexGenfv(0x2001, 0x2502, color);
    glNormal3f(number(1), number(1), 1.0f);
    glShadeModel(next(4) == 0 ? 0x1D00 : 0x1D01);
}

static void coords(BOOL is_far) {
    float by = next(3) == 0 ? 1.0f + number(1) / 2.0f : 1.0f;
    glColor4f(part(), part(), part(), part());
    glTexCoord4f(number(is_far ? 3 : 1), number(is_far ? 3 : 1), 0.0f, by);
}

static void corner(void) {
    coords(TRUE);
    glVertex3f((float)next(130) / 10.0f, (float)next(90) / 10.0f, -(float)next(70) / 10.0f);
}

static void shape(DWORD primitive, int corners) {
    int i;
    glBegin(primitive);
    for (i = 0; i < corners; i++) {
        corner();
    }
    glEnd();
}

static void place(void) {
    coords(FALSE);
    glRasterPos3f((float)next(30) / 10.0f, (float)next(20) / 10.0f, -(float)next(70) / 10.0f);
}

static void shown(const char *name) {
    glFinish();
    dump(name, pixels, WIDE * 4 * HIGH, 1);
}

typedef void (*Drawing)(void);

static void points(void) {
    glPointSize(1.0f);
    shape(0, 12);
}

static void wide_points(void) {
    glPointSize(3.0f);
    shape(0, 4);
}

static void round_points(void) {
    glEnable(0xB10);
    glPointSize(3.5f);
    shape(0, 4);
    glDisable(0xB10);
}

static void lines(void) {
    glLineWidth(1.0f);
    shape(3, 4);
}

static void wide_lines(void) {
    glLineWidth(3.0f);
    shape(3, 3);
    glLineWidth(1.0f);
}

static void smooth_lines(void) {
    glEnable(0xB20);
    glLineWidth(next(2) == 0 ? 1.0f : 2.5f);
    shape(3, 3);
    glLineWidth(1.0f);
    glDisable(0xB20);
}

static void triangles(void) {
    shape(4, 6);
}

static void smooth_triangles(void) {
    glEnable(0xB41);
    shape(4, 3);
    glDisable(0xB41);
}

static void outlines(void) {
    glPolygonMode(0x408, 0x1B00 + next(2));
    shape(9, 4);
    glPolygonMode(0x408, 0x1B02);
}

static void images(void) {
    place();
    glDrawPixels(6, 5, GL_RGBA, GL_UNSIGNED_BYTE, source + next(64));
}

static void zoomed(void) {
    place();
    glPixelZoom(1.5f, 2.0f);
    glDrawPixels(4, 3, GL_RGBA, GL_UNSIGNED_BYTE, source + next(64));
    glPixelZoom(1.0f, 1.0f);
}

static void copied(void) {
    shape(4, 3);
    place();
    glCopyPixels(4, 2, 6, 5, 0x1800);
}

static void bitmaps(void) {
    place();
    glBitmap(8, 6, 0.0f, 0.0f, 0.0f, 0.0f, source + next(64));
}

/* 一行の名前ごとの、面を書き出さない回 (ビット i が回 i)。どの回も描いて乱数は進める。 */
static const struct {
    const char *name;
    DWORD rounds;
} WITHHELD[] = {
    {"points", 0x4u},
    {"points.round", 0x19u},
    {"lines", 0xBFu},
    {"lines.wide", 0x7u},
    {"lines.smooth", 0xC5u},
    {"triangles", 0x1000u},
    {"triangles.smooth", 0x15u},
    {"outlines", 0x3Au},
    {"images", 0x4u},
    {"images.zoomed", 0x4u},
};

static BOOL is_written(const char *name, DWORD round) {
    DWORD i;
    for (i = 0; i < sizeof WITHHELD / sizeof WITHHELD[0]; i++) {
        const char *a = WITHHELD[i].name;
        const char *b = name;
        while (*a != 0 && *a == *b) {
            a++;
            b++;
        }
        if (*a == *b) {
            return (WITHHELD[i].rounds >> round & 1u) == 0;
        }
    }
    return TRUE;
}

static void rounds(const char *name, Drawing drawing, DWORD count) {
    DWORD i;
    for (i = 0; i < count; i++) {
        BOOL is_line = next(4) == 0;
        turn(ONE, is_line || next(4) == 0);
        turn(TWO, !is_line);
        cloth(ONE);
        cloth(TWO);
        weather();
        glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
        drawing();
        if (is_written(name, i)) {
            shown(name);
        }
        line(name, glGetError());
    }
}

static HDC start(int bits, int format) {
    PIXELFORMATDESCRIPTOR want;
    HBITMAP bitmap;
    HDC dc = gl_surface(bits, FALSE, WIDE, HIGH, &bitmap, &pixels);
    DescribePixelFormat(dc, format, sizeof want, &want);
    SetPixelFormat(dc, format, &want);
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glDisable(GL_DITHER);
    glMatrixMode(0x1701);
    glLoadIdentity();
    glOrtho(0.0, WIDE, 0.0, HIGH, -8.0, 8.0);
    glMatrixMode(0x1702);
    glScalef(1.25f, 0.75f, 1.0f);
    glMatrixMode(0x1700);
    glClearColor(0.2f, 0.3f, 0.4f, 0.5f);
    return dc;
}

static void all(void) {
    rounds("points", points, 6);
    rounds("points.wide", wide_points, 6);
    rounds("points.round", round_points, 6);
    rounds("lines", lines, 8);
    rounds("lines.wide", wide_lines, 6);
    rounds("lines.smooth", smooth_lines, 8);
    rounds("triangles", triangles, 16);
    rounds("triangles.smooth", smooth_triangles, 6);
    rounds("outlines", outlines, 6);
    rounds("images", images, 6);
    rounds("images.zoomed", zoomed, 4);
    rounds("images.copied", copied, 4);
    rounds("bitmaps", bitmaps, 6);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    wash(source, sizeof source);
    start(32, 1);
    all();
    start(8, 29);
    rounds("indexed", triangles, 2);
    rounds("indexed", images, 2);
    glDrawPixels(6, 5, GL_RGBA, 0x1A00, source);
    line("indexed.bits", glGetError());
    glDrawPixels(-1, 5, GL_RGBA, GL_UNSIGNED_BYTE, source);
    line("indexed.size", glGetError());
    wglMakeCurrent(NULL, NULL);
    put("gltexdraw: exit\r\n");
    ExitProcess(42);
}
