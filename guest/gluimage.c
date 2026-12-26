/*
 * glu32 の画像の関数 (opengl32 の「GDI Generic」)。
 *
 * - scale.*: gluScaleImage の縮め方と伸ばし方、型と詰め物、誤り。
 * - build.*: gluBuild1DMipmaps と gluBuild2DMipmaps が渡す段の大きさと画素、誤り。
 */
#include "glbits.h"
#include "glu.h"
#include "wgl.h"

#define COUNT(list) (sizeof(list) / sizeof(list)[0])

#define GL_RGB 0x1907u
#define GL_LUMINANCE 0x1909u
#define GL_LUMINANCE_ALPHA 0x190Au
#define GL_ALPHA 0x1906u
#define GL_BGR_EXT 0x80E0u
#define GL_BGRA_EXT 0x80E1u
#define GL_BYTE 0x1400u
#define GL_SHORT 0x1402u
#define GL_UNSIGNED_SHORT 0x1403u
#define GL_INT 0x1404u
#define GL_UNSIGNED_INT 0x1405u
#define GL_TEXTURE_1D 0x0DE0u
#define GL_TEXTURE_2D 0x0DE1u

static BYTE source[64 * 1024];
static BYTE result[64 * 1024];

static void word(DWORD value) {
    put(" ");
    put_hex(value);
}

static void hex(const BYTE *bytes, int count) {
    static const char DIGITS[] = "0123456789ABCDEF";
    char pair[3];
    int i;
    pair[2] = 0;
    put(" ");
    for (i = 0; i < count; i++) {
        BYTE value = ((const volatile BYTE *)bytes)[i];
        pair[0] = DIGITS[value >> 4];
        pair[1] = DIGITS[value & 15];
        put(pair);
    }
}

/* 入力の模様: 位置で変わるバイトの並び。 */
static void pattern(void) {
    DWORD i;
    DWORD seed = 0x1234567;
    for (i = 0; i < sizeof source; i++) {
        seed = seed * 1103515245u + 12345u;
        ((volatile BYTE *)source)[i] = (BYTE)(seed >> 16);
    }
}

/* 出力に書くのは初めの 400 バイトまでなので、そこだけを埋め直す。 */
static void clear_result(void) {
    DWORD i;
    for (i = 0; i < 512; i++) {
        ((volatile BYTE *)result)[i] = 0xCD;
    }
}

static int bytes_of(DWORD type) {
    return type == GL_BYTE || type == GL_UNSIGNED_BYTE ? 1 : type == GL_SHORT || type == GL_UNSIGNED_SHORT ? 2 : 4;
}

static int parts_of(DWORD format) {
    switch (format) {
    case GL_RGB:
    case GL_BGR_EXT:
        return 3;
    case GL_RGBA:
    case GL_BGRA_EXT:
        return 4;
    case GL_LUMINANCE_ALPHA:
        return 2;
    default:
        return 1;
    }
}

static void scale(DWORD format, DWORD type_in, DWORD type_out, int wi, int hi, int wo, int ho) {
    int size = wo * ho * parts_of(format) * bytes_of(type_out) + 8;
    put("scale");
    word(format);
    word(type_in);
    word(type_out);
    word((DWORD)wi);
    word((DWORD)hi);
    word((DWORD)wo);
    word((DWORD)ho);
    clear_result();
    word((DWORD)gluScaleImage(format, wi, hi, type_in, source, wo, ho, type_out, result));
    word(glGetError());
    hex(result, size < 0 || size > 400 ? 400 : size);
    put("\r\n");
}

static void scales(void) {
    static const int sizes[][4] = {
        {4, 4, 2, 2}, {2, 2, 1, 1}, {8, 2, 4, 1}, {3, 3, 2, 2}, {5, 7, 4, 4}, {2, 2, 5, 5}, {4, 4, 4, 4}, {7, 1, 3, 1}, {1, 5, 1, 2}, {6, 6, 3, 2}, {3, 2, 8, 3},
    };
    static const DWORD formats[] = {GL_RGB, GL_RGBA, GL_LUMINANCE, GL_LUMINANCE_ALPHA, GL_ALPHA, GL_BGR_EXT, GL_BGRA_EXT};
    static const DWORD types[] = {GL_BYTE, GL_UNSIGNED_BYTE, GL_SHORT, GL_UNSIGNED_SHORT, GL_INT, GL_UNSIGNED_INT, GL_FLOAT};
    DWORD i;
    DWORD j;
    for (i = 0; i < COUNT(sizes); i++) {
        scale(GL_RGB, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, sizes[i][0], sizes[i][1], sizes[i][2], sizes[i][3]);
    }
    for (i = 0; i < COUNT(formats); i++) {
        scale(formats[i], GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 4, 4, 2, 2);
        scale(formats[i], GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 5, 3, 3, 2);
    }
    for (i = 0; i < COUNT(types); i++) {
        for (j = 0; j < COUNT(types); j++) {
            scale(GL_LUMINANCE, types[i], types[j], 3, 3, 2, 2);
        }
        scale(GL_RGB, types[i], types[i], 4, 4, 2, 2);
    }
    /* 行の詰め物と、長さの指定。 */
    for (i = 0; i < 4; i++) {
        glPixelStorei(0xCF5, 1 << i);
        glPixelStorei(0xD05, 1 << i);
        scale(GL_RGB, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 3, 3, 3, 3);
    }
    glPixelStorei(0xCF5, 4);
    glPixelStorei(0xD05, 4);
    glPixelStorei(0xCF2, 7);
    glPixelStorei(0xD02, 9);
    scale(GL_RGB, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 3, 3, 2, 2);
    glPixelStorei(0xCF2, 0);
    glPixelStorei(0xD02, 0);
    scale(GL_RGB, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, -1, 3, 2, 2);
    scale(GL_RGB, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 3, 3, 0, 2);
    scale(GL_RGB, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 0, 0, 2, 2);
    scale(0x1234, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 3, 3, 2, 2);
    scale(GL_RGB, 0x1234, GL_UNSIGNED_BYTE, 3, 3, 2, 2);
    scale(GL_RGB, GL_UNSIGNED_BYTE, 0x1234, 3, 3, 2, 2);
    glBegin(0);
    gluScaleImage(GL_RGB, 3, 3, GL_UNSIGNED_BYTE, source, 2, 2, GL_UNSIGNED_BYTE, result);
    glEnd();
    put("scale.inside");
    word(glGetError());
    put("\r\n");
}

/* 渡された段を全て読む。 */
static void levels(DWORD target) {
    int level;
    for (level = 0; level < 12; level++) {
        int width = -1;
        int height = -1;
        int format = -1;
        glGetTexLevelParameteriv(target, level, 0x1000, &width);
        glGetTexLevelParameteriv(target, level, 0x1001, &height);
        glGetTexLevelParameteriv(target, level, 0x1003, &format);
        if (*(volatile int *)&width <= 0) {
            break;
        }
        put("build.level");
        word((DWORD)level);
        word((DWORD) * (volatile int *)&width);
        word((DWORD) * (volatile int *)&height);
        word((DWORD) * (volatile int *)&format);
        clear_result();
        glPixelStorei(0xD05, 1);
        glGetTexImage(target, level, GL_RGBA, GL_UNSIGNED_BYTE, result);
        glPixelStorei(0xD05, 4);
        hex(result, *(volatile int *)&width * (target == GL_TEXTURE_1D ? 1 : *(volatile int *)&height) * 4 > 128 ? 128 : *(volatile int *)&width * (target == GL_TEXTURE_1D ? 1 : *(volatile int *)&height) * 4);
        put("\r\n");
    }
}

static void build(int components, int width, int height, DWORD format, DWORD type) {
    static DWORD name;
    DWORD target;
    for (target = GL_TEXTURE_1D; target <= GL_TEXTURE_2D; target++) {
        int made;
        glBindTexture(target, ++name);
        made = target == GL_TEXTURE_1D ? gluBuild1DMipmaps(target, components, width, format, type, source)
                                       : gluBuild2DMipmaps(target, components, width, height, format, type, source);
        put("build");
        word(target);
        word((DWORD)components);
        word((DWORD)width);
        word((DWORD)height);
        word(format);
        word(type);
        word((DWORD)made);
        word(glGetError());
        put("\r\n");
        levels(target);
    }
}

/* 比が軸ごとに違う大きさ、行と画素の飛ばし、バイトの入れ替え、色でない形式。 */
static void more(void) {
    static const int sizes[][4] = {
        {7, 2, 3, 5}, {2, 7, 5, 3}, {4, 4, 2, 5}, {3, 3, 1, 1}, {1, 1, 3, 3}, {4, 1, 2, 1}, {37, 23, 16, 20}, {11, 13, 17, 19}, {3, 3, -1, 2},
    };
    static const DWORD formats[] = {0x1900, 0x1901, 0x1902, 0x1903, 0x1904, 0x1905, 0x8000};
    static const DWORD types[] = {0x1A00, 0x1407, 0x140A};
    static const DWORD stores[][2] = {{0xCF3, 1}, {0xCF4, 2}, {0xCF0, 1}, {0xCF1, 1}, {0xD03, 1}, {0xD04, 2}, {0xD00, 1}, {0xD01, 1}};
    DWORD i;
    for (i = 0; i < COUNT(sizes); i++) {
        scale(GL_LUMINANCE, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, sizes[i][0], sizes[i][1], sizes[i][2], sizes[i][3]);
    }
    for (i = 0; i < COUNT(formats); i++) {
        scale(formats[i], GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 4, 4, 3, 3);
    }
    for (i = 0; i < COUNT(types); i++) {
        scale(GL_RGB, types[i], GL_UNSIGNED_BYTE, 4, 4, 3, 3);
        scale(0x1900, types[i], GL_UNSIGNED_BYTE, 4, 4, 3, 3);
        scale(0x1900, GL_UNSIGNED_BYTE, types[i], 4, 4, 3, 3);
    }
    for (i = 0; i < COUNT(stores); i++) {
        glPixelStorei(stores[i][0], (int)stores[i][1]);
        scale(GL_RGB, GL_UNSIGNED_SHORT, GL_UNSIGNED_SHORT, 3, 3, 2, 2);
        build(3, 4, 4, GL_RGB, GL_UNSIGNED_SHORT);
        glPixelStorei(stores[i][0], 0);
    }
    build(3, -4, 4, GL_RGB, GL_UNSIGNED_BYTE);
    build(1, 4, 4, 0x1900, GL_UNSIGNED_BYTE);
    build(1, 5, 3, 0x1902, GL_UNSIGNED_BYTE);
    build(3, 5, 3, 0x1903, GL_UNSIGNED_BYTE);
    glBegin(0);
    i = (DWORD)gluBuild2DMipmaps(GL_TEXTURE_2D, 3, 4, 4, GL_RGB, GL_UNSIGNED_BYTE, source);
    glEnd();
    put("build.inside");
    word(i);
    word(glGetError());
    put("\r\n");
}

/* 段の番号の端、色の番号の型、一ビットの色の画像、断る順、glBegin の中と文脈の無いときの答え。 */
static void edges(void) {
    static const int levels_asked[] = {-1, 10, 11, 12, 100};
    static const DWORD types[] = {GL_BYTE, GL_UNSIGNED_BYTE, GL_SHORT, GL_UNSIGNED_SHORT, GL_INT, GL_UNSIGNED_INT, GL_FLOAT};
    DWORD i;
    for (i = 0; i < COUNT(levels_asked); i++) {
        int width = -1;
        glGetError();
        glGetTexLevelParameteriv(GL_TEXTURE_2D, levels_asked[i], 0x1000, &width);
        put("level.asked");
        word((DWORD)levels_asked[i]);
        word((DWORD) * (volatile int *)&width);
        word(glGetError());
        clear_result();
        glGetTexImage(GL_TEXTURE_2D, levels_asked[i], GL_RGBA, GL_UNSIGNED_BYTE, result);
        word(glGetError());
        hex(result, 4);
        put("\r\n");
    }
    for (i = 0; i < COUNT(types); i++) {
        scale(0x1900, types[i], GL_UNSIGNED_BYTE, 4, 4, 3, 3);
        scale(0x1900, GL_UNSIGNED_BYTE, types[i], 4, 4, 3, 3);
        scale(0x1901, types[i], types[i], 4, 4, 3, 3);
    }
    scale(GL_RGB, GL_UNSIGNED_BYTE, 0x1A00, 4, 4, 3, 3);
    scale(GL_LUMINANCE_ALPHA, 0x1A00, 0x1A00, 5, 3, 7, 2);
    glPixelStorei(0xCF4, 3);
    glPixelStorei(0xCF2, 9);
    glPixelStorei(0xCF1, 1);
    scale(GL_RGB, 0x1A00, GL_UNSIGNED_BYTE, 4, 4, 3, 3);
    glPixelStorei(0xCF4, 0);
    glPixelStorei(0xCF2, 0);
    glPixelStorei(0xCF1, 0);
    scale(0x1234, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, -1, 3, 2, 2);
    scale(0x1234, GL_UNSIGNED_BYTE, GL_UNSIGNED_BYTE, 0, 3, 2, 2);
    build(3, 0, 4, 0x1234, GL_UNSIGNED_BYTE);
    build(1, 4, 4, 0x1901, GL_UNSIGNED_BYTE);
    build(3, 4, 4, GL_RGB, 0x1A00);
    build(1, 4, 4, 0x1900, 0x1A00);
    clear_result();
    glBegin(0);
    i = (DWORD)gluScaleImage(GL_RGB, 3, 3, GL_UNSIGNED_BYTE, source, 2, 2, GL_UNSIGNED_BYTE, result);
    glEnd();
    put("scale.begun");
    word(i);
    word(glGetError());
    hex(result, 16);
    put("\r\n");
    /* 前の誤りが残るか。 */
    glEnable(0x1234);
    gluScaleImage(GL_RGB, 3, 3, GL_UNSIGNED_BYTE, source, 2, 2, GL_UNSIGNED_BYTE, result);
    put("pending.scale");
    word(glGetError());
    glEnable(0x1234);
    gluBuild2DMipmaps(GL_TEXTURE_2D, 3, 0, 4, GL_RGB, GL_UNSIGNED_BYTE, source);
    put("\r\npending.refused");
    word(glGetError());
    glEnable(0x1234);
    gluBuild2DMipmaps(GL_TEXTURE_2D, 3, 4, 4, GL_RGB, GL_UNSIGNED_BYTE, source);
    put("\r\npending.built");
    word(glGetError());
    put("\r\n");
    wglMakeCurrent(0, 0);
    clear_result();
    put("scale.alone");
    word((DWORD)gluScaleImage(GL_RGB, 3, 3, GL_UNSIGNED_BYTE, source, 2, 2, GL_UNSIGNED_BYTE, result));
    hex(result, 16);
    put("\r\nbuild.alone");
    word((DWORD)gluBuild2DMipmaps(GL_TEXTURE_2D, 3, 4, 4, GL_RGB, GL_UNSIGNED_BYTE, source));
    put("\r\n");
}

static void builds(void) {
    build(3, 4, 4, GL_RGB, GL_UNSIGNED_BYTE);
    build(4, 8, 2, GL_RGBA, GL_UNSIGNED_BYTE);
    build(1, 5, 3, GL_LUMINANCE, GL_UNSIGNED_BYTE);
    build(3, 7, 7, GL_RGB, GL_UNSIGNED_BYTE);
    build(GL_RGBA, 3, 6, GL_BGRA_EXT, GL_UNSIGNED_BYTE);
    build(3, 4, 4, GL_RGB, GL_FLOAT);
    build(3, 4, 4, GL_RGB, GL_UNSIGNED_SHORT);
    build(3, 1500, 2, GL_RGB, GL_UNSIGNED_BYTE);
    build(5, 4, 4, GL_RGB, GL_UNSIGNED_BYTE);
    build(0, 4, 4, GL_RGB, GL_UNSIGNED_BYTE);
    build(3, 0, 4, GL_RGB, GL_UNSIGNED_BYTE);
    build(3, 4, -4, GL_RGB, GL_UNSIGNED_BYTE);
    build(3, 4, 4, 0x1234, GL_UNSIGNED_BYTE);
    build(3, 4, 4, GL_RGB, 0x1234);
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 8, 8, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    pattern();
    scales();
    builds();
    more();
    edges();
    put("gluimage: exit\r\n");
    ExitProcess(42);
}
