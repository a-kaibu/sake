/*
 * テクスチャの合わせ方・座標の作り方・今の座標を変えて読む関数 (opengl32 の「GDI Generic」) のうち、kikizake の照合に無いところ。
 *
 * - none: 文脈の無いとき。
 * - inside: glBegin と glEnd の間の全ての関数。
 * - coord.*: glTexCoord の 32 の形で決まる今の座標。
 * - env.*・gen.*: glTexEnv・glTexGen の全ての形と、値の丸め方と、誤り。それぞれの読む関数の全ての型で読む。
 * - attrib.*: glPushAttrib の写すもの。
 * - raster.*: ラスタの位置の、作った座標。
 */
#include "glbits.h"

#define BLANK 0x5A5A5A5Au
#define ENV 0x2300u

static void words(const void *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        put(" ");
        put_hex(((const volatile DWORD *)values)[i]);
    }
}

static void blank(void *values, DWORD n) {
    DWORD i;
    for (i = 0; i < n; i++) {
        ((volatile DWORD *)values)[i] = BLANK;
    }
}

/* 書かれた語まで。 */
static void written(const DWORD *values, DWORD n) {
    while (n > 0 && ((const volatile DWORD *)values)[n - 1] == BLANK) {
        n--;
    }
    words(values, n);
}

static void coord(const char *name) {
    float now[4];
    int whole[4];
    glGetFloatv(0xB03, now);
    glGetIntegerv(0xB03, whole);
    put("coord.");
    put(name);
    words(now, 4);
    words(whole, 4);
    put("\r\n");
}

static void coords(void) {
    static const double d[] = {7.1, 5.3, 1.7, 2.1};
    static const float f[] = {7.1f, 5.3f, 1.7f, 2.1f};
    static const int i[] = {7, -5, 16777217, 0x7FFFFFFF};
    static const short s[] = {7, 5, -32768, 32767};
    coord("start");
    glTexCoord4d(d[3], d[2], d[1], d[0]);
    coord("4d");
    glTexCoord1d(d[0]);
    coord("1d");
    glTexCoord1dv(d + 1);
    coord("1dv");
    glTexCoord1f(f[0]);
    coord("1f");
    glTexCoord1fv(f + 1);
    coord("1fv");
    glTexCoord1i(i[2]);
    coord("1i");
    glTexCoord1iv(i + 3);
    coord("1iv");
    glTexCoord1s(s[2]);
    coord("1s");
    glTexCoord1sv(s + 3);
    coord("1sv");
    glTexCoord2d(d[0], d[1]);
    coord("2d");
    glTexCoord2dv(d + 1);
    coord("2dv");
    glTexCoord2f(f[0], f[1]);
    coord("2f");
    glTexCoord2fv(f + 1);
    coord("2fv");
    glTexCoord2i(i[0], i[1]);
    coord("2i");
    glTexCoord2iv(i + 2);
    coord("2iv");
    glTexCoord2s(s[0], s[1]);
    coord("2s");
    glTexCoord2sv(s + 2);
    coord("2sv");
    glTexCoord3d(d[0], d[1], d[2]);
    coord("3d");
    glTexCoord3dv(d + 1);
    coord("3dv");
    glTexCoord3f(f[0], f[1], f[2]);
    coord("3f");
    glTexCoord3fv(f + 1);
    coord("3fv");
    glTexCoord3i(i[0], i[1], i[2]);
    coord("3i");
    glTexCoord3iv(i + 1);
    coord("3iv");
    glTexCoord3s(s[0], s[1], s[2]);
    coord("3s");
    glTexCoord3sv(s + 1);
    coord("3sv");
    glTexCoord4dv(d);
    coord("4dv");
    glTexCoord4f(f[3], f[2], f[1], f[0]);
    coord("4f");
    glTexCoord4fv(f);
    coord("4fv");
    glTexCoord4i(i[0], i[1], i[2], i[3]);
    coord("4i");
    glTexCoord4iv(i);
    coord("4iv");
    glTexCoord4s(s[0], s[1], s[2], s[3]);
    coord("4s");
    glTexCoord4sv(s);
    coord("4sv");
    glTexCoord4d(1e300, -1e300, 1e-300, 0.1);
    coord("4d.large");
}

static const float SINGLES[][4] = {
    {0x2600, 0.25f, 0.5f, 0.75f}, {0x2601, 1.5f, -0.5f, 0.1f}, {0x2700, 0, 0, 0},       {0x2703, 0, 0, 0},
    {0x2704, 0, 0, 0},            {0x2900, 0, 0, 0},           {0x2901, 0, 0, 0},       {0x2902, 0, 0, 0},
    {9728.4f, 0, 0, 0},           {9728.6f, 0, 0, 0},          {0.3f, 0.6f, 0.7f, 0.9f}, {-1.0f, 2.0f, 1e30f, -1e30f},
};
static const int WHOLES[][4] = {
    {0x2600, 0, 0, 0}, {0x2601, 1, 2, 3}, {0x2702, 0, 0, 0}, {0x2900, 0, 0, 0}, {0x2901, 0, 0, 0},
    {0x7FFFFFFF, 0x40000000, -5, -0x7FFFFFFF - 1}, {0x12345678, 0x01000001, 0x00FFFFFF, 0x55555555}, {-1, 0, 0, 0}, {1, 0, 0, 0},
};

static void env(const char *name, DWORD target, DWORD which) {
    DWORD out[6];
    put(name);
    put(".");
    put_hex(which);
    blank(out, 6);
    glGetTexEnvfv(target, which, (float *)out);
    written(out, 6);
    put(" i");
    blank(out, 6);
    glGetTexEnviv(target, which, (int *)out);
    written(out, 6);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void envs(void) {
    static const DWORD names[] = {0x2200, 0x2201, 0x2202};
    static const DWORD modes[] = {0x2100, 0x2101, 0xBE2, 0x1E01, 0x104, 0};
    DWORD i;
    DWORD k;
    for (k = 0; k < 3; k++) {
        env("env.start", ENV, names[k]);
        env("env.target", 0x2301, names[k]);
        for (i = 0; i < 6; i++) {
            glTexEnvi(ENV, names[k], (int)modes[i]);
            line("env.i", glGetError());
            env("env.i", ENV, names[k]);
            glTexEnvf(ENV, names[k], (float)modes[5 - i]);
            line("env.f", glGetError());
            env("env.f", ENV, names[k]);
        }
        for (i = 0; i < sizeof SINGLES / sizeof SINGLES[0]; i++) {
            glTexEnvfv(ENV, names[k], SINGLES[i]);
            line("env.fv", glGetError());
            env("env.fv", ENV, names[k]);
        }
        for (i = 0; i < sizeof WHOLES / sizeof WHOLES[0]; i++) {
            glTexEnviv(ENV, names[k], WHOLES[i]);
            line("env.iv", glGetError());
            env("env.iv", ENV, names[k]);
        }
    }
    glTexEnvi(0x2301, 0x2200, 0x2100);
    line("env.wrong", glGetError());
}

static void gen(const char *name, DWORD which, DWORD value) {
    DWORD out[12];
    DWORD i;
    put(name);
    put(".");
    put_hex(which);
    put(".");
    put_hex(value);
    blank(out, 6);
    glGetTexGenfv(which, value, (float *)out);
    written(out, 6);
    put(" i");
    blank(out, 6);
    glGetTexGeniv(which, value, (int *)out);
    written(out, 6);
    put(" d");
    blank(out, 12);
    glGetTexGendv(which, value, (double *)out);
    for (i = 0; i < 12; i += 2) {
        if (((volatile DWORD *)out)[i + 1] != BLANK) {
            put(" ");
            put_hex(((volatile DWORD *)out)[i + 1]);
            put("_");
            put_hex(((volatile DWORD *)out)[i]);
        }
    }
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void gens(void) {
    static const DWORD names[] = {0x2500, 0x2501, 0x2502, 0x2503};
    static const int modes[] = {0x2400, 0x2401, 0x2402, 0x2403};
    static const double planes[] = {0.1, -0.2, 1e30, 3.0, 5.0};
    static const float singles[] = {0.1f, -0.2f, 0.7f, 2.5f};
    static const int wholes[] = {3, -4, 16777217, 0x7FFFFFFF};
    static const float moved[16] = {2, 0, 0, 0, 0.5f, 1, 0, 0, 0, 0, 4, 0, 3, -1, 0.25f, 1};
    DWORD coordinate;
    DWORD i;
    DWORD k;
    for (coordinate = 0x1FFF; coordinate <= 0x2004; coordinate++) {
        for (k = 0; k < 4; k++) {
            gen("gen.start", coordinate, names[k]);
        }
        for (i = 0; i < 4; i++) {
            float single = (float)modes[i];
            double wide = modes[i];
            glTexGeni(coordinate, 0x2500, modes[i]);
            line("gen.i", glGetError());
            gen("gen.i", coordinate, 0x2500);
            glTexGenf(coordinate, 0x2500, (float)modes[3 - i]);
            line("gen.f", glGetError());
            gen("gen.f", coordinate, 0x2500);
            glTexGend(coordinate, 0x2500, modes[i] + 0.4);
            line("gen.d", glGetError());
            gen("gen.d", coordinate, 0x2500);
            glTexGeniv(coordinate, 0x2500, modes + 3 - i);
            line("gen.iv", glGetError());
            glTexGenfv(coordinate, 0x2500, &single);
            line("gen.fv", glGetError());
            gen("gen.fv", coordinate, 0x2500);
            glTexGendv(coordinate, 0x2500, &wide);
            line("gen.dv", glGetError());
        }
        for (k = 1; k < 4; k++) {
            glTexGeni(coordinate, names[k], 1);
            line("gen.single.i", glGetError());
            glTexGenf(coordinate, names[k], 1.0f);
            line("gen.single.f", glGetError());
            glTexGend(coordinate, names[k], 1.0);
            line("gen.single.d", glGetError());
            glTexGendv(coordinate, names[k], planes);
            line("gen.plane.d", glGetError());
            gen("gen.plane.d", coordinate, names[k]);
            glTexGenfv(coordinate, names[k], singles);
            line("gen.plane.f", glGetError());
            gen("gen.plane.f", coordinate, names[k]);
            glTexGeniv(coordinate, names[k], wholes);
            line("gen.plane.i", glGetError());
            gen("gen.plane.i", coordinate, names[k]);
        }
        glLoadMatrixf(moved);
        glTexGenfv(coordinate, 0x2502, singles);
        glTexGenfv(coordinate, 0x2501, singles);
        glLoadIdentity();
        line("gen.moved", glGetError());
        gen("gen.moved", coordinate, 0x2501);
        gen("gen.moved", coordinate, 0x2502);
    }
}

/* 逆の無い行列の、目の座標の面。直前の行列で何かの値を渡したときに逆行列を作っていれば、その逆行列が使われる。 */
static void inverses(void) {
    static const float twice[16] = {2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 2, 0, 0, 0, 0, 1};
    static const float plane[4] = {1, 2, 3, 4};
    static const DWORD names[] = {0x2500, 0x2501, 0x2502, 0x2503};
    static const float none[16];
    DWORD k;
    for (k = 0; k < 4; k++) {
        glLoadIdentity();
        glLoadMatrixf(twice);
        if (names[k] == 0x2500) {
            glTexGeni(0x2000, names[k], 0x2400);
        } else {
            glTexGenfv(0x2000, names[k], plane);
        }
        glLoadMatrixf(none);
        glTexGenfv(0x2000, 0x2502, plane);
        line("gen.none", glGetError());
        gen("gen.none", 0x2000, 0x2502);
    }
    glLoadIdentity();
    glLoadMatrixf(twice);
    glTexGenf(0x2000, 0x2502, 1);
    glLoadMatrixf(none);
    glTexGenfv(0x2000, 0x2502, plane);
    line("gen.none.single", glGetError());
    gen("gen.none.single", 0x2000, 0x2502);
    glLoadIdentity();
}

static void attribs(void) {
    static const float half[] = {0.5f, 0.5f, 0.5f, 0.5f};
    static const float full[] = {1.0f, 1.0f, 1.0f, 1.0f};
    glTexCoord4f(1, 2, 3, 4);
    glTexEnvfv(ENV, 0x2201, half);
    glTexGenfv(0x2000, 0x2501, half);
    glPushAttrib(0x40000);
    glTexCoord4f(5, 6, 7, 8);
    glTexEnvfv(ENV, 0x2201, full);
    glTexGenfv(0x2000, 0x2501, full);
    glPopAttrib();
    line("attrib", glGetError());
    coord("attrib");
    env("attrib.env", ENV, 0x2201);
    gen("attrib.gen", 0x2000, 0x2501);
    /* GL_CURRENT_BIT は今の座標を、GL_ENABLE_BIT は入り切りを写す。 */
    glPushAttrib(1);
    glTexCoord4f(9, 9, 9, 9);
    glPopAttrib();
    coord("attrib.current");
    glPushAttrib(0x40000);
    glEnable(0xC60);
    glPopAttrib();
    line("attrib.enable", glIsEnabled(0xC60));
}

static void raster(const char *name) {
    float now[4];
    glRasterPos4f(0.25f, -0.5f, 0.125f, 1.0f);
    glGetFloatv(0xB06, now);
    put(name);
    words(now, 4);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

/* 作り方ごとに、座標を一つずつと全て。物の座標の行列・テクスチャの行列・法線の長さも変える。 */
static void rasters(void) {
    static const int modes[] = {0x2400, 0x2401, 0x2402};
    static const float planes[4][4] = {{1, 2, 3, 4}, {0.5f, -1, 0.25f, 0.1f}, {-2, 0, 1, 1}, {0.1f, 0.2f, 0.3f, 1.5f}};
    static const float turned[16] = {0.8f, 0.6f, 0, 0, -0.6f, 0.8f, 0, 0, 0, 0, 0.5f, 0, 0.1f, 0.2f, 0.3f, 1};
    static const float woven[16] = {2, 0, 0, 0, 0.5f, 1, 0, 0.25f, 0, 0, 4, 0, 3, -1, 0.25f, 1};
    DWORD i;
    DWORD k;
    glTexCoord4f(0.7f, 0.3f, 0.2f, 0.9f);
    glNormal3f(0.3f, -0.2f, 0.9f);
    raster("raster.held");
    glMatrixMode(0x1700);
    glLoadMatrixf(turned);
    for (i = 0; i < 4; i++) {
        glTexGenfv(0x2000 + i, 0x2501, planes[i]);
        glTexGenfv(0x2000 + i, 0x2502, planes[3 - i]);
    }
    for (k = 0; k < 3; k++) {
        for (i = 0; i < 4; i++) {
            glTexGeni(0x2000 + i, 0x2500, modes[k]);
            glEnable(0xC60 + i);
            raster("raster.one");
            glDisable(0xC60 + i);
        }
        glGetError();
        for (i = 0; i < 4; i++) {
            glEnable(0xC60 + i);
        }
        raster("raster.all");
        glEnable(0xBA1);
        raster("raster.unit");
        glDisable(0xBA1);
        glMatrixMode(0x1702);
        glLoadMatrixf(woven);
        raster("raster.woven");
        glLoadIdentity();
        glMatrixMode(0x1700);
        for (i = 0; i < 4; i++) {
            glDisable(0xC60 + i);
        }
    }
    glNormal3f(0, 0, 0);
    glEnable(0xC60);
    glTexGeni(0x2000, 0x2500, 0x2402);
    raster("raster.flat");
    glDisable(0xC60);
}

/* 全ての関数を一度ずつ。文脈が無いときと、glBegin と glEnd の間のとき。 */
static void every(const char *name) {
    static DWORD out[16];
    static const float singles[] = {0x2600, 1, 1, 1};
    static const int wholes[] = {0x2600, 1, 1, 1};
    static const double wides[] = {0x2401, 1, 1, 1};
#define INSIDE(call) if (is_inside) { glBegin(0); } call; if (is_inside) { glEnd(); } line(name, glGetError())
    BOOL is_inside = name[0] == 'i';
    blank(out, 16);
    INSIDE(glTexEnvf(ENV, 0x2200, 8448.0f));
    INSIDE(glTexEnvfv(ENV, 0x2201, singles));
    INSIDE(glTexEnvi(ENV, 0x2200, 0x2101));
    INSIDE(glTexEnviv(ENV, 0x2201, wholes));
    INSIDE(glGetTexEnvfv(ENV, 0x2200, (float *)&out[6]));
    INSIDE(glGetTexEnviv(ENV, 0x2200, (int *)&out[6]));
    INSIDE(glTexGend(0x2000, 0x2500, 9217.0));
    INSIDE(glTexGendv(0x2000, 0x2500, wides));
    INSIDE(glTexGenf(0x2000, 0x2500, 9217.0f));
    INSIDE(glTexGenfv(0x2000, 0x2501, singles));
    INSIDE(glTexGeni(0x2000, 0x2500, 0x2401));
    INSIDE(glTexGeniv(0x2000, 0x2501, wholes));
    INSIDE(glGetTexGendv(0x2000, 0x2500, (double *)&out[8]));
    INSIDE(glGetTexGenfv(0x2000, 0x2500, (float *)&out[7]));
    INSIDE(glGetTexGeniv(0x2000, 0x2500, (int *)&out[7]));
    INSIDE(glTexCoord2f(3.0f, 4.0f));
    put(name);
    words(out, 16);
    put("\r\n");
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    every("none");
    dc = gl_surface(32, FALSE, 8, 4, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    coords();
    every("inside");
    coord("inside");
    envs();
    gens();
    inverses();
    attribs();
    rasters();
    wglMakeCurrent(NULL, NULL);
    put("gltexenv: exit\r\n");
    ExitProcess(42);
}
