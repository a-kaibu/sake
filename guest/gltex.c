/*
 * テクスチャの状態を変えて読む関数 (opengl32 の「GDI Generic」) のうち、kikizake の照合に無いところ。
 *
 * - none: 文脈の無いとき。
 * - coord.*: glTexCoord の 32 の形で決まる今の座標。
 * - param.*・env.*・gen.*: glTexParameter・glTexEnv・glTexGen の全ての形と、値の丸め方と、誤り。それぞれの読む関数の全ての型で読む。
 * - level.*: glGetTexLevelParameter の全ての名前。
 * - name.*: テクスチャの名前の付け方・消し方・覚えている印。
 * - attrib.*: glPushAttrib の GL_TEXTURE_BIT の写すもの。
 * - inside.*: glBegin と glEnd の間の全ての関数。
 */
#include "glbits.h"

#define BLANK 0x5A5A5A5Au
#define ONE 0xDE0u
#define TWO 0xDE1u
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

/* テクスチャの値の一つの名前を、二つの型で読む。 */
static void param(const char *name, DWORD target, DWORD which) {
    DWORD out[6];
    put(name);
    put(".");
    put_hex(which);
    blank(out, 6);
    glGetTexParameterfv(target, which, (float *)out);
    written(out, 6);
    put(" i");
    blank(out, 6);
    glGetTexParameteriv(target, which, (int *)out);
    written(out, 6);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static const DWORD PARAMS[] = {0x2800, 0x2801, 0x2802, 0x2803, 0x1004, 0x8066, 0x8067, 0x1000, 0x2804};
#define PARAM_COUNT (sizeof PARAMS / sizeof PARAMS[0])

static void all_params(const char *name, DWORD target) {
    DWORD i;
    for (i = 0; i < PARAM_COUNT; i++) {
        param(name, target, PARAMS[i]);
    }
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

static void params(void) {
    DWORD i;
    DWORD k;
    all_params("param.start.1d", ONE);
    all_params("param.start.2d", TWO);
    param("param.target", 0x8064, 0x2800);
    param("param.target", 0, 0x2804);
    for (k = 0; k < PARAM_COUNT; k++) {
        for (i = 0; i < sizeof SINGLES / sizeof SINGLES[0]; i++) {
            glTexParameterfv(TWO, PARAMS[k], SINGLES[i]);
            line("param.fv", glGetError());
            param("param.fv", TWO, PARAMS[k]);
            glTexParameterf(ONE, PARAMS[k], SINGLES[i][0]);
            line("param.f", glGetError());
            param("param.f", ONE, PARAMS[k]);
        }
        for (i = 0; i < sizeof WHOLES / sizeof WHOLES[0]; i++) {
            glTexParameteriv(TWO, PARAMS[k], WHOLES[i]);
            line("param.iv", glGetError());
            param("param.iv", TWO, PARAMS[k]);
            glTexParameteri(ONE, PARAMS[k], WHOLES[i][0]);
            line("param.i", glGetError());
            param("param.i", ONE, PARAMS[k]);
        }
    }
    glTexParameteri(0x8064, 0x2800, 0x2600);
    line("param.proxy", glGetError());
    glTexParameteriv(0, 0, WHOLES[0]);
    line("param.zero", glGetError());
}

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

static void level(const char *name, DWORD target, int which) {
    static const DWORD names[] = {0x1000, 0x1001, 0x1002, 0x1003, 0x1004, 0x1005, 0x805B, 0x805C, 0x805D, 0x805E, 0x805F, 0x8060, 0x8061, 0x8062};
    DWORD out[2];
    DWORD i;
    put(name);
    for (i = 0; i < sizeof names / sizeof names[0]; i++) {
        blank(out, 2);
        glGetTexLevelParameteriv(target, which, names[i], (int *)out);
        written(out, 2);
        blank(out, 2);
        glGetTexLevelParameterfv(target, which, names[i], (float *)out);
        put(" f");
        written(out, 2);
        put(" ");
        put_hex(glGetError());
    }
    put("\r\n");
}

static void levels(void) {
    static BYTE bytes[4 * 64];
    wash(bytes, sizeof bytes);
    level("level.empty.1d", ONE, 0);
    level("level.empty.2d", TWO, 10);
    level("level.empty.proxy", 0x8063, 0);
    level("level.low", TWO, -1);
    level("level.high", TWO, 11);
    level("level.target", 0, 0);
    glTexImage1D(ONE, 1, 3, 6, 1, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    line("level.1d", glGetError());
    level("level.1d", ONE, 1);
    glTexImage2D(TWO, 2, 0x8052, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    line("level.2d", glGetError());
    level("level.2d", TWO, 2);
    glTexImage2D(0x8064, 0, 0x8045, 1024, 1024, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
    line("level.proxy", glGetError());
    level("level.proxy", 0x8064, 0);
    glTexImage2D(0x8064, 0, 0x8045, 2048, 1024, 0, GL_RGBA, GL_UNSIGNED_BYTE, NULL);
    line("level.proxy.large", glGetError());
    level("level.proxy.large", 0x8064, 0);
}

static void made(const char *name, int count) {
    DWORD out[6];
    blank(out, 6);
    glGenTextures(count, out);
    put(name);
    written(out, 6);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void resident(const char *name, int count, const DWORD *names) {
    BYTE flags[8];
    DWORD i;
    for (i = 0; i < 8; i++) {
        ((volatile BYTE *)flags)[i] = 0x5A;
    }
    put(name);
    put(" ");
    put_hex(glAreTexturesResident(count, names, flags));
    dump("", flags, 8, 1);
    line(name, glGetError());
}

static void bound(const char *name) {
    int one;
    int two;
    glGetIntegerv(0x8068, &one);
    glGetIntegerv(0x8069, &two);
    put(name);
    words(&one, 1);
    words(&two, 1);
    put(" ");
    put_hex(glGetError());
    put("\r\n");
}

static void names(void) {
    static const DWORD some[] = {3, 0, 9, 3, 77};
    static const DWORD tail[] = {4, 5};
    static const DWORD known[] = {5, 9};
    static const float weights[] = {0.25f, 0.5f, 2.0f, -1.0f, 0.75f};
    static BYTE bytes[4 * 16];
    DWORD i;
    made("name.none", 0);
    made("name.negative", -1);
    made("name.three", 3);
    glBindTexture(TWO, 5);
    made("name.around", 2);
    made("name.after", 1);
    for (i = 0; i < 8; i++) {
        line("name.is", glIsTexture(i));
    }
    glBindTexture(ONE, 5);
    line("name.other", glGetError());
    glBindTexture(0x8064, 5);
    line("name.proxy", glGetError());
    glBindTexture(ONE, 9);
    bound("name.bound");
    glPrioritizeTextures(5, some, weights);
    line("name.weights", glGetError());
    param("name.weight", ONE, 0x8066);
    param("name.weight", TWO, 0x8066);
    glPrioritizeTextures(-1, some, weights);
    line("name.weights.negative", glGetError());
    resident("name.resident", 2, known);
    glTexImage1D(ONE, 0, 4, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    resident("name.resident.one", 2, known);
    resident("name.resident.unknown", 5, some);
    resident("name.resident.none", 0, some);
    resident("name.resident.negative", -1, some);
    glTexImage2D(TWO, 0, 4, 4, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, bytes);
    resident("name.resident.both", 2, known);
    glDeleteTextures(-1, some);
    line("name.delete.negative", glGetError());
    glDeleteTextures(5, some);
    bound("name.delete");
    line("name.is.deleted", glIsTexture(9));
    glDeleteTextures(2, tail);
    bound("name.delete.more");
    made("name.again", 4);
    glBindTexture(TWO, 0xFFFFFFFFu);
    bound("name.last");
    line("name.is.last", glIsTexture(0xFFFFFFFFu));
    glBindTexture(TWO, 0);
    glBindTexture(ONE, 0);
    bound("name.default");
}

static void attribs(void) {
    static const float half[] = {0.5f, 0.5f, 0.5f, 0.5f};
    static const float full[] = {1.0f, 1.0f, 1.0f, 1.0f};
    static const DWORD gone[] = {21};
    glBindTexture(ONE, 20);
    glBindTexture(TWO, 21);
    glTexParameterfv(TWO, 0x1004, half);
    glTexCoord4f(1, 2, 3, 4);
    glTexEnvfv(ENV, 0x2201, half);
    glTexGenfv(0x2000, 0x2501, half);
    glPushAttrib(0x40000);
    glTexParameterfv(TWO, 0x1004, full);
    glTexParameteri(TWO, 0x2800, 0x2600);
    glBindTexture(TWO, 22);
    glTexParameterfv(TWO, 0x1004, full);
    glTexCoord4f(5, 6, 7, 8);
    glTexEnvfv(ENV, 0x2201, full);
    glTexGenfv(0x2000, 0x2501, full);
    glPopAttrib();
    line("attrib", glGetError());
    bound("attrib.bound");
    coord("attrib");
    all_params("attrib.param", TWO);
    env("attrib.env", ENV, 0x2201);
    gen("attrib.gen", 0x2000, 0x2501);
    glBindTexture(TWO, 22);
    param("attrib.other", TWO, 0x1004);
    /* 積んだ後に消した名前と、もう一方の種類になった名前。 */
    glBindTexture(TWO, 21);
    glPushAttrib(0x40000);
    glTexParameterfv(TWO, 0x1004, full);
    glDeleteTextures(1, gone);
    bound("attrib.deleted");
    glPopAttrib();
    line("attrib.deleted", glGetError());
    bound("attrib.back");
    line("attrib.is", glIsTexture(21));
    all_params("attrib.new", TWO);
    glPushAttrib(0x40000);
    glBindTexture(TWO, 0);
    glDeleteTextures(1, gone);
    glBindTexture(ONE, 21);
    glPopAttrib();
    line("attrib.turned", glGetError());
    bound("attrib.turned");
    /* GL_CURRENT_BIT は今の座標を、GL_ENABLE_BIT は入り切りを写す。 */
    glPushAttrib(1);
    glTexCoord4f(9, 9, 9, 9);
    glPopAttrib();
    coord("attrib.current");
    glEnable(TWO);
    glPushAttrib(0x40000);
    glDisable(TWO);
    glEnable(0xC60);
    glPopAttrib();
    line("attrib.enable", glIsEnabled(TWO) | (DWORD)glIsEnabled(0xC60) << 8);
    glDisable(TWO);
    glBindTexture(ONE, 0);
    glBindTexture(TWO, 0);
}

/* 全ての関数を一度ずつ。文脈が無いときと、glBegin と glEnd の間のとき。 */
static void every(const char *name) {
    static DWORD out[16];
    static const DWORD some[] = {1, 2};
    static const float singles[] = {0x2600, 1, 1, 1};
    static const int wholes[] = {0x2600, 1, 1, 1};
    static const double wides[] = {0x2401, 1, 1, 1};
#define INSIDE(call) if (is_inside) { glBegin(0); } call; if (is_inside) { glEnd(); } line(name, glGetError())
    BOOL is_inside = name[0] == 'i';
    blank(out, 16);
    INSIDE(glBindTexture(TWO, 30));
    INSIDE(glGenTextures(2, out));
    INSIDE(glDeleteTextures(2, some));
    INSIDE(out[2] = glIsTexture(1));
    INSIDE(glPrioritizeTextures(2, some, singles));
    INSIDE(out[3] = glAreTexturesResident(2, some, (BYTE *)&out[4]));
    INSIDE(glTexParameterf(TWO, 0x2800, 9728.0f));
    INSIDE(glTexParameterfv(TWO, 0x2800, singles));
    INSIDE(glTexParameteri(TWO, 0x2800, 0x2600));
    INSIDE(glTexParameteriv(TWO, 0x2800, wholes));
    INSIDE(glGetTexParameterfv(TWO, 0x2800, (float *)&out[5]));
    INSIDE(glGetTexParameteriv(TWO, 0x2800, (int *)&out[5]));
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
    INSIDE(glGetTexLevelParameterfv(TWO, 0, 0x1003, (float *)&out[10]));
    INSIDE(glGetTexLevelParameteriv(TWO, 0, 0x1003, (int *)&out[10]));
    INSIDE(glGetTexImage(TWO, 0, GL_RGBA, GL_UNSIGNED_BYTE, &out[11]));
    INSIDE(glTexImage1D(ONE, 0, 3, 1, 0, GL_RGBA, GL_UNSIGNED_BYTE, some));
    INSIDE(glTexImage2D(TWO, 0, 3, 1, 1, 0, GL_RGBA, GL_UNSIGNED_BYTE, some));
    INSIDE(glTexSubImage1D(ONE, 0, 0, 1, GL_RGBA, GL_UNSIGNED_BYTE, some));
    INSIDE(glTexSubImage2D(TWO, 0, 0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, some));
    INSIDE(glCopyTexImage1D(ONE, 0, GL_RGBA, 0, 0, 1, 0));
    INSIDE(glCopyTexImage2D(TWO, 0, GL_RGBA, 0, 0, 1, 1, 0));
    INSIDE(glCopyTexSubImage1D(ONE, 0, 0, 0, 0, 1));
    INSIDE(glCopyTexSubImage2D(TWO, 0, 0, 0, 0, 0, 1, 1));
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
    bound("start");
    coords();
    every("inside");
    coord("inside");
    params();
    envs();
    gens();
    levels();
    names();
    attribs();
    wglMakeCurrent(NULL, NULL);
    put("gltex: exit\r\n");
    ExitProcess(42);
}
