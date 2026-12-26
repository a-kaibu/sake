/*
 * glu32 の立体が opengl32 に出す呼び出しを、glu32 の輸入の表を差し替えて書き出す (Windows 実機だけで動かす)。
 * 球と円柱の、法線を面ごと (GLU_FLAT) にした塗り以外の描き方は、Windows の glu32 が値を入れていないメモリを読むので呼ばない。
 */
#include "glbits.h"
#include "glu.h"
#include "wgl.h"

IMPORT HINSTANCE WINAPI GetModuleHandleA(const char *name);
IMPORT BOOL WINAPI VirtualProtect(void *at, DWORD size, DWORD protect, DWORD *old);
IMPORT void *WINAPI gluNewQuadric(void);
IMPORT void WINAPI gluQuadricDrawStyle(void *quad, DWORD style);
IMPORT void WINAPI gluQuadricNormals(void *quad, DWORD normals);
IMPORT void WINAPI gluQuadricOrientation(void *quad, DWORD orientation);
IMPORT void WINAPI gluQuadricTexture(void *quad, DWORD textured);
IMPORT void WINAPI gluQuadricCallback(void *quad, DWORD which, void (WINAPI *callback)(DWORD));
IMPORT void WINAPI gluSphere(void *quad, double radius, int slices, int stacks);
IMPORT void WINAPI gluCylinder(void *quad, double base, double top, double height, int slices, int stacks);
IMPORT void WINAPI gluDisk(void *quad, double inner, double outer, int slices, int loops);
IMPORT void WINAPI gluPartialDisk(void *quad, double inner, double outer, int slices, int loops, double start, double sweep);
IMPORT void WINAPI gluDeleteQuadric(void *quad);

static int quiet;
static DWORD counted;

static void word(DWORD value) {
    put(" ");
    put_hex(value);
}

static void logged(const char *name, const DWORD *values, int count) {
    int i;
    counted++;
    if (quiet) {
        return;
    }
    put(name);
    for (i = 0; i < count; i++) {
        word(values[i]);
    }
    put("\r\n");
}

#define BY_VALUE0(name) \
    static void(WINAPI *real_##name)(void); \
    static void WINAPI hook_##name(void) { logged(#name, 0, 0); real_##name(); }
#define BY_VALUE1(name) \
    static void(WINAPI *real_##name)(DWORD); \
    static void WINAPI hook_##name(DWORD a) { DWORD v[1]; v[0] = a; logged(#name, v, 1); real_##name(a); }
#define BY_VALUE2(name) \
    static void(WINAPI *real_##name)(DWORD, DWORD); \
    static void WINAPI hook_##name(DWORD a, DWORD b) { DWORD v[2]; v[0] = a; v[1] = b; logged(#name, v, 2); real_##name(a, b); }
#define BY_VALUE3(name) \
    static void(WINAPI *real_##name)(DWORD, DWORD, DWORD); \
    static void WINAPI hook_##name(DWORD a, DWORD b, DWORD c) { DWORD v[3]; v[0] = a; v[1] = b; v[2] = c; logged(#name, v, 3); real_##name(a, b, c); }
#define BY_POINTER(name, count) \
    static void(WINAPI *real_##name)(const DWORD *); \
    static void WINAPI hook_##name(const DWORD *at) { logged(#name, at, count); real_##name(at); }

BY_VALUE1(glBegin)
BY_VALUE0(glEnd)
BY_VALUE2(glVertex2f)
BY_VALUE3(glVertex3f)
BY_POINTER(glVertex2fv, 2)
BY_POINTER(glVertex3fv, 3)
BY_POINTER(glVertex3dv, 6)
BY_VALUE3(glNormal3f)
BY_POINTER(glNormal3fv, 3)
BY_POINTER(glNormal3dv, 6)
BY_VALUE2(glTexCoord2f)
BY_POINTER(glTexCoord2fv, 2)
BY_POINTER(glTexCoord2dv, 4)
BY_VALUE2(glPolygonMode)
BY_VALUE1(glEdgeFlag)
BY_VALUE1(glEnable)
BY_VALUE1(glDisable)
BY_VALUE1(glShadeModel)
BY_VALUE1(glFrontFace)
BY_VALUE1(glCullFace)
BY_VALUE1(glPushAttrib)
BY_VALUE0(glPopAttrib)
BY_VALUE2(glGetIntegerv)
BY_VALUE2(glGetFloatv)

#define HOOK(name) { #name, (void *)hook_##name, (void **)&real_##name }
static const struct {
    const char *name;
    void *hook;
    void **real;
} HOOKS[] = {
    HOOK(glBegin), HOOK(glEnd), HOOK(glVertex2f), HOOK(glVertex3f), HOOK(glVertex2fv), HOOK(glVertex3fv), HOOK(glVertex3dv),
    HOOK(glNormal3f), HOOK(glNormal3fv), HOOK(glNormal3dv), HOOK(glTexCoord2f), HOOK(glTexCoord2fv), HOOK(glTexCoord2dv),
    HOOK(glPolygonMode), HOOK(glEdgeFlag), HOOK(glEnable), HOOK(glDisable), HOOK(glShadeModel), HOOK(glFrontFace), HOOK(glCullFace),
    HOOK(glPushAttrib), HOOK(glPopAttrib), HOOK(glGetIntegerv), HOOK(glGetFloatv),
};

static int same(const char *a, const char *b) {
    while (*a && *a == *b) {
        a++;
        b++;
    }
    return *a == *b;
}

static void hook_glu(void) {
    BYTE *base = (BYTE *)GetModuleHandleA("glu32.dll");
    DWORD header = *(DWORD *)(base + 0x3c);
    DWORD imports = *(DWORD *)(base + header + 24 + 96 + 8);
    DWORD *entry;
    for (entry = (DWORD *)(base + imports); entry[3] != 0; entry += 5) {
        const char *library = (const char *)(base + entry[3]);
        DWORD *names = (DWORD *)(base + (entry[0] ? entry[0] : entry[4]));
        DWORD *slots = (DWORD *)(base + entry[4]);
        DWORD i;
        if ((library[0] | 32) != 'o') {
            continue;
        }
        for (; *names; names++, slots++) {
            const char *name = (const char *)(base + *names + 2);
            for (i = 0; i < sizeof HOOKS / sizeof HOOKS[0]; i++) {
                if (same(name, HOOKS[i].name)) {
                    DWORD old;
                    VirtualProtect(slots, 4, 0x04, &old);
                    *HOOKS[i].real = (void *)*slots;
                    *slots = (DWORD)HOOKS[i].hook;
                    VirtualProtect(slots, 4, old, &old);
                }
            }
        }
    }
}

static void WINAPI failed(DWORD error) {
    put("error");
    word(error);
    put("\r\n");
}

static void shapes(void *quad, int solids) {
    if (solids) {
        put("sphere\r\n");
        gluSphere(quad, 2.0, 5, 3);
        put("cylinder\r\n");
        gluCylinder(quad, 1.0, 0.5, 2.0, 5, 3);
    }
    put("disk\r\n");
    gluDisk(quad, 0.5, 1.5, 5, 2);
    put("full\r\n");
    gluDisk(quad, 0.0, 1.5, 5, 2);
    put("partial\r\n");
    gluPartialDisk(quad, 0.25, 1.0, 4, 2, 30.0, 100.0);
}

static void probe(void) {
    static const DWORD styles[] = {100012, 100011, 100010, 100013};
    static const DWORD normals[] = {100000, 100001, 100002};
    void *quad = gluNewQuadric();
    DWORD i;
    DWORD j;
    gluQuadricCallback(quad, 100103, failed);
    put("defaults\r\n");
    shapes(quad, 1);
    gluQuadricTexture(quad, 1);
    for (i = 0; i < 4; i++) {
        for (j = 0; j < 3; j++) {
            put("style");
            word(styles[i]);
            word(normals[j]);
            put("\r\n");
            gluQuadricDrawStyle(quad, styles[i]);
            gluQuadricNormals(quad, normals[j]);
            shapes(quad, styles[i] == 100012 || normals[j] != 100001);
        }
    }
    gluQuadricDrawStyle(quad, 100012);
    gluQuadricNormals(quad, 100000);
    gluQuadricOrientation(quad, 100021);
    put("inside\r\n");
    shapes(quad, 1);
    gluQuadricNormals(quad, 100001);
    put("inside.flat\r\n");
    shapes(quad, 1);
    gluQuadricNormals(quad, 100000);
    gluQuadricOrientation(quad, 100020);
    put("bad.style\r\n");
    gluQuadricDrawStyle(quad, 1);
    gluQuadricNormals(quad, 2);
    gluQuadricOrientation(quad, 3);
    gluQuadricCallback(quad, 100000, failed);
    put("edges\r\n");
    gluSphere(quad, 1.0, 1, 3);
    gluSphere(quad, 1.0, 2, 1);
    put("edges.sphere\r\n");
    gluSphere(quad, 1.0, 3, 0);
    gluSphere(quad, -1.0, 3, 2);
    gluSphere(quad, 0.0, 3, 2);
    put("edges.cylinder\r\n");
    gluCylinder(quad, -1.0, 1.0, 1.0, 3, 2);
    gluCylinder(quad, 1.0, -1.0, 1.0, 3, 2);
    gluCylinder(quad, 1.0, 1.0, -1.0, 3, 2);
    gluCylinder(quad, 0.0, 0.0, 0.0, 3, 1);
    gluCylinder(quad, 1.0, 1.0, 1.0, 1, 2);
    gluCylinder(quad, 1.0, 1.0, 1.0, 3, 0);
    put("edges.disk\r\n");
    gluDisk(quad, 2.0, 1.0, 3, 1);
    gluDisk(quad, -1.0, 1.0, 3, 1);
    gluDisk(quad, 0.0, 0.0, 3, 1);
    gluDisk(quad, 0.0, 1.0, 1, 1);
    gluDisk(quad, 0.0, 1.0, 3, 0);
    put("edges.partial\r\n");
    gluPartialDisk(quad, 0.5, 1.0, 3, 1, -45.0, -90.0);
    gluPartialDisk(quad, 0.5, 1.0, 3, 1, 400.0, 500.0);
    gluPartialDisk(quad, 0.0, 1.0, 3, 1, 10.0, -500.0);
    gluPartialDisk(quad, 0.0, 1.0, 3, 1, 10.0, 0.0);
    gluQuadricDrawStyle(quad, 100013);
    put("silhouette.partial\r\n");
    gluPartialDisk(quad, 0.0, 1.0, 3, 2, 10.0, 90.0);
    put("silhouette.full\r\n");
    gluPartialDisk(quad, 0.5, 1.0, 3, 2, 10.0, 360.0);
    gluQuadricDrawStyle(quad, 100012);
    gluQuadricTexture(quad, 0);
    quiet = 1;
    for (i = 238; i < 1100; i = i * 2 + 1) {
        counted = 0;
        gluSphere(quad, 1.0, (int)i, 2);
        put("count");
        word(i);
        word(counted);
        counted = 0;
        gluSphere(quad, 1.0, 3, (int)i);
        word(counted);
        counted = 0;
        gluDisk(quad, 0.0, 1.0, 3, (int)i);
        word(counted);
        counted = 0;
        gluCylinder(quad, 1.0, 1.0, 1.0, 3, (int)i);
        word(counted);
        counted = 0;
        gluCylinder(quad, 1.0, 1.0, 1.0, (int)i, 1);
        word(counted);
        counted = 0;
        gluDisk(quad, 0.0, 1.0, (int)i, 1);
        word(counted);
        put("\r\n");
    }
    quiet = 0;
    gluQuadricTexture(quad, 1);
    for (i = 0; i < 2; i++) {
        put("precision");
        word(i);
        put("\r\n");
        gluQuadricDrawStyle(quad, i == 0 ? 100012 : 100013);
        gluSphere(quad, 0.1, 7, 5);
        gluCylinder(quad, 0.7, 0.3, 1.9, 7, 3);
        gluCylinder(quad, 1.0 / 3.0, 16777217.0, 1.0 / 7.0, 3, 1);
        gluDisk(quad, 0.1, 1.3, 7, 3);
        gluPartialDisk(quad, 1.0 / 3.0, 2.0 / 3.0, 7, 3, 33.3, 77.7);
        gluPartialDisk(quad, 0.2, 0.9, 3, 1, -100.1, -359.9999999);
    }
    gluDeleteQuadric(quad);
    gluDeleteQuadric(0);
}

void entry(void) {
    HBITMAP bitmap;
    BYTE *pixels;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 8, 8, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    hook_glu();
    probe();
    put("gluquadric: exit\r\n");
    ExitProcess(42);
}
