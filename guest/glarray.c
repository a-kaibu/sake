/*
 * 頂点の配列 (opengl32 の「GDI Generic」)。
 *
 * - point.*: 配列の番地・大きさ・型・間隔の、覚え方と誤りの順。
 * - weave.*: glInterleavedArrays の並びと誤り。
 * - push.*: glPushClientAttrib が覚えるもの。
 * - element.*: glArrayElement が変える今の値と、型ごとの読み方。
 * - draw.*: glDrawArrays と glDrawElements の誤りの順と、残す今の値。
 * - list.*: リストを作っている間の配列。
 */
#include "glbits.h"
#include "wgl.h"

#define COUNT(list) (sizeof(list) / sizeof(list)[0])

static BYTE *pixels;

static void word(DWORD value) {
    put(" ");
    put_hex(value);
}

static void close_line(void) {
    word(glGetError());
    put("\r\n");
}

static DWORD held(DWORD name) {
    int value = -1;
    glGetIntegerv(name, &value);
    return *(volatile DWORD *)&value;
}

/* 六つの配列の、有効か・大きさ・型・間隔・番地。 */
static void arrays(const char *name) {
    static const DWORD caps[] = {0x8074, 0x8075, 0x8076, 0x8077, 0x8078, 0x8079};
    static const DWORD states[] = {0x807A, 0x807B, 0x807C, 0x807E, 0x807F, 0x8081, 0x8082, 0x8083, 0x8085, 0x8086, 0x8088, 0x8089, 0x808A, 0x808C};
    static const DWORD places[] = {0x808E, 0x808F, 0x8090, 0x8091, 0x8092, 0x8093};
    DWORD i;
    put(name);
    for (i = 0; i < COUNT(caps); i++) {
        put(glIsEnabled(caps[i]) ? " +" : " -");
    }
    for (i = 0; i < COUNT(states); i++) {
        word(held(states[i]));
    }
    for (i = 0; i < COUNT(places); i++) {
        const void *at = &places;
        glGetPointerv(places[i], &at);
        word(*(volatile DWORD *)&at);
    }
    close_line();
}

static void points(void) {
    static const DWORD kinds[] = {0x1400, 0x1401, 0x1402, 0x1403, 0x1404, 0x1405, GL_FLOAT, 0x140A, 0, 0x1407};
    static const int strides[] = {0, 1, 255, -1, 0x7FFFFFFF};
    const void *mark = (const void *)0x100;
    const void *at = NULL;
    DWORD i;
    int size;
    arrays("point.start");
    for (i = 0; i < COUNT(kinds); i++) {
        put("point.kind");
        word(kinds[i]);
        for (size = 0; size < 6; size++) {
            glVertexPointer(size, kinds[i], 0, mark);
            word(glGetError());
            glColorPointer(size, kinds[i], 0, mark);
            word(glGetError());
            glTexCoordPointer(size, kinds[i], 0, mark);
            word(glGetError());
        }
        glNormalPointer(kinds[i], 0, mark);
        word(glGetError());
        glIndexPointer(kinds[i], 0, mark);
        close_line();
        arrays("point.kind");
    }
    for (i = 0; i < COUNT(strides); i++) {
        put("point.stride");
        glVertexPointer(2, GL_FLOAT, strides[i], NULL);
        word(glGetError());
        glVertexPointer(9, GL_FLOAT, strides[i], NULL);
        word(glGetError());
        glVertexPointer(2, 0, strides[i], NULL);
        word(glGetError());
        glVertexPointer(9, 0, strides[i], NULL);
        word(glGetError());
        glNormalPointer(0, strides[i], NULL);
        word(glGetError());
        glColorPointer(9, 0, strides[i], NULL);
        word(glGetError());
        glIndexPointer(0, strides[i], NULL);
        word(glGetError());
        glEdgeFlagPointer(strides[i], NULL);
        close_line();
        arrays("point.stride");
    }
    glEnableClientState(0);
    line("point.cap", glGetError());
    glDisableClientState(0xDE1);
    line("point.cap", glGetError());
    glEnable(0x8074);
    line("point.enable", glGetError());
    glGetPointerv(0, &at);
    line("point.get", glGetError());
    glGetPointerv(0xDF0, &at);
    line("point.feedback", *(volatile DWORD *)&at);
    glGetPointerv(0xDF3, &at);
    line("point.select", *(volatile DWORD *)&at);
    glBegin(0);
    glVertexPointer(3, GL_FLOAT, 12, mark);
    glEnableClientState(0x8074);
    glNormalPointer(0, 0, mark);
    glGetPointerv(0x808E, &at);
    glEnd();
    line("point.inside", glGetError());
    arrays("point.inside");
    glDisableClientState(0x8074);
    glBegin(0);
    glGetPointerv(0x808E, &at);
    glEnd();
    line("point.inside.get", glGetError());
    glBegin(0);
    glDisableClientState(0x8074);
    glEnd();
    line("point.inside.disable", glGetError());
}

static void weaves(void) {
    DWORD form;
    for (form = 0x2A1F; form <= 0x2A2E; form++) {
        glEnableClientState(0x8077);
        glEnableClientState(0x8079);
        glInterleavedArrays(form, form & 1 ? 0 : 100, (const void *)0x100);
        line("weave.form", form);
        arrays("weave");
    }
    glInterleavedArrays(0x2A20, -1, NULL);
    line("weave.error", glGetError());
    glInterleavedArrays(0, -1, NULL);
    line("weave.error", glGetError());
    glBegin(0);
    glInterleavedArrays(0x2A21, 0, (const void *)0x200);
    glEnd();
    line("weave.inside", glGetError());
    arrays("weave.inside");
    /* 表の後の語: 全部の配列を使い、並びを別の値にしてから渡す。 */
    for (form = 0; form < 9; form++) {
        static const DWORD past[] = {0x2A1E, 0x2A32, 0x2A40, 0x2A60, 0x2B20, 0x3000, 0x12A20, 0x80002A20u, 0xFFFFFFFFu};
        static const int strides[] = {8};
        DWORD i;
        for (i = 0; i < COUNT(strides); i++) {
            DWORD cap;
            glVertexPointer(2, 0x1402, 4, (const void *)0x10);
            glNormalPointer(0x1402, 4, (const void *)0x20);
            glColorPointer(3, 0x1402, 4, (const void *)0x30);
            glTexCoordPointer(2, 0x1402, 4, (const void *)0x40);
            glIndexPointer(0x1402, 4, (const void *)0x50);
            glEdgeFlagPointer(4, (const void *)0x60);
            for (cap = 0x8074; cap <= 0x8079; cap++) {
                glEnableClientState(cap);
            }
            line("weave.form", past[form]);
            glInterleavedArrays(past[form], strides[i], (const void *)0x200);
            line("weave.past", glGetError());
            arrays("weave.past");
        }
    }
}

static void pushes(void) {
    static const DWORD masks[] = {0, 1, 2, 3, 0xFFFFFFFFu, 4};
    DWORD i;
    for (i = 0; i < COUNT(masks); i++) {
        glInterleavedArrays(0x2A25, 0, (const void *)0x300);
        glPixelStorei(0xCF2, 3);
        glPixelStorei(0xD02, 5);
        glPushClientAttrib(masks[i]);
        line("push.depth", held(0xBB1));
        glInterleavedArrays(0x2A2D, 64, (const void *)0x400);
        glPixelStorei(0xCF2, 0);
        glPixelStorei(0xD02, 0);
        glPushAttrib(0xFFFFFFFFu);
        glPopAttrib();
        glPopClientAttrib();
        line("push.mask", masks[i]);
        arrays("push");
        line("push.unpack", held(0xCF2));
        line("push.pack", held(0xD02));
        line("push.depth", held(0xBB1));
    }
    glPopClientAttrib();
    line("push.under", glGetError());
    for (i = 0; i < 17; i++) {
        glPushClientAttrib(0);
    }
    line("push.over", glGetError());
    line("push.over", held(0xBB1));
    line("push.limit", held(0xD3B));
    for (i = 0; i < 16; i++) {
        glPopClientAttrib();
    }
    glBegin(0);
    glPushClientAttrib(1);
    glPopClientAttrib();
    glEnd();
    line("push.inside", glGetError());
    glPixelStorei(0xCF2, 0);
    glPixelStorei(0xD02, 0);
}

/* 今の色・法線・番号・テクスチャの座標・縁。 */
static void current(const char *name) {
    static float values[16];
    BYTE edge = 9;
    int i;
    glGetFloatv(0xB00, values);
    glGetFloatv(0xB02, values + 4);
    glGetFloatv(0xB01, values + 7);
    glGetFloatv(0xB03, values + 8);
    glGetBooleanv(0xB43, &edge);
    put(name);
    for (i = 0; i < 12; i++) {
        word(((volatile DWORD *)values)[i]);
    }
    word(*(volatile BYTE *)&edge);
    close_line();
}

static void reset(void) {
    glColor4f(0.125f, 0.25f, 0.375f, 0.5f);
    glNormal3f(0.0f, 0.0f, 1.0f);
    glIndexf(3.0f);
    glTexCoord4f(5.0f, 6.0f, 7.0f, 8.0f);
    glEdgeFlag(1);
}

static void every(BOOL is_on) {
    DWORD cap;
    for (cap = 0x8074; cap <= 0x8079; cap++) {
        if (is_on) {
            glEnableClientState(cap);
        } else {
            glDisableClientState(cap);
        }
    }
}

static void elements(void) {
    static const DWORD colors[] = {0x1400, 0x1401, 0x1402, 0x1403, 0x1404, 0x1405, GL_FLOAT, 0x140A};
    static const DWORD others[] = {0x1400, 0x1402, 0x1404, GL_FLOAT, 0x140A};
    static double source[32];
    DWORD i;
    int size;
    for (i = 0; i < 32; i++) {
        ((volatile double *)source)[i] = 0.5 * (double)(int)i - 3.25;
    }
    every(FALSE);
    glGetError();
    for (i = 0; i < COUNT(colors); i++) {
        for (size = 3; size < 5; size++) {
            glEnableClientState(0x8076);
            glColorPointer(size, colors[i], 0, source);
            reset();
            glArrayElement(1);
            line("element.color", colors[i]);
            current("element.color");
            glColorPointer(size, colors[i], 37, (const BYTE *)source + 1);
            glArrayElement(2);
            current("element.color.odd");
        }
    }
    glDisableClientState(0x8076);
    for (i = 0; i < COUNT(others); i++) {
        reset();
        glEnableClientState(0x8075);
        glNormalPointer(others[i], 0, source);
        glArrayElement(1);
        glDisableClientState(0x8075);
        if (others[i] != 0x1400) {
            glEnableClientState(0x8077);
            glIndexPointer(others[i], 0, source);
            glArrayElement(2);
            glDisableClientState(0x8077);
            glEnableClientState(0x8078);
            for (size = 1; size < 5; size++) {
                glTexCoordPointer(size, others[i], 0, source);
                glArrayElement(1);
                current("element.coord");
            }
            glDisableClientState(0x8078);
        }
        line("element.kind", others[i]);
        current("element.kind");
    }
    glEnableClientState(0x8077);
    glIndexPointer(0x1401, 0, source);
    glArrayElement(9);
    glDisableClientState(0x8077);
    glEnableClientState(0x8079);
    for (i = 0; i < 4; i++) {
        glEdgeFlagPointer((int)i, source);
        glArrayElement(6);
        current("element.edge");
    }
    glDisableClientState(0x8079);
    glEnableClientState(0x8076);
    glColorPointer(3, 0x1401, 0, (const BYTE *)source + 64);
    glArrayElement(-2);
    current("element.negative");
    glEnableClientState(0x8074);
    glVertexPointer(2, GL_FLOAT, 0, source);
    glArrayElement(0);
    current("element.outside");
    every(FALSE);
}

static void picture(const char *name) {
    glFinish();
    dump(name, pixels, 32, 8);
    glClear(GL_COLOR_BUFFER_BIT);
}

static void draws(void) {
    static const float corners[] = {-1.0f, -1.0f, 1.0f, -1.0f, 1.0f, 1.0f, -1.0f, 1.0f};
    static const BYTE paints[] = {255, 0, 0, 0, 255, 0, 0, 0, 255, 255, 255, 0};
    static const BYTE order[] = {2, 1, 0, 3};
    static const WORD wide[] = {2, 1, 0, 3};
    static const DWORD whole[] = {2, 1, 0, 3};
    static const DWORD modes[] = {4, 10, 0xFFFFFFFFu};
    static const int counts[] = {3, 0, -1};
    static const DWORD kinds[] = {0x1401, 0x1403, 0x1405, 0x1404, 0};
    DWORD mode;
    DWORD count;
    DWORD kind;
    every(FALSE);
    glVertexPointer(2, GL_FLOAT, 0, corners);
    glColorPointer(3, 0x1401, 0, paints);
    glClear(GL_COLOR_BUFFER_BIT);
    for (mode = 0; mode < COUNT(modes); mode++) {
        for (count = 0; count < COUNT(counts); count++) {
            put("draw.error");
            glDrawArrays(modes[mode], 0, counts[count]);
            word(glGetError());
            glDrawArrays(modes[mode], -1, counts[count] == 3 ? 0 : counts[count]);
            word(glGetError());
            for (kind = 0; kind < COUNT(kinds); kind++) {
                glDrawElements(modes[mode], counts[count], kinds[kind], whole);
                word(glGetError());
            }
            close_line();
        }
    }
    reset();
    glDrawArrays(4, 0, 3);
    current("draw.none");
    picture("draw.none");
    glEnableClientState(0x8074);
    glDrawArrays(4, 0, 3);
    current("draw.plain");
    picture("draw.plain");
    glEnableClientState(0x8076);
    glDrawArrays(4, 1, 3);
    current("draw.color");
    picture("draw.color");
    reset();
    glDrawArrays(4, 0, 0);
    current("draw.zero");
    glDrawArrays(4, 0, 4);
    current("draw.four");
    picture("draw.four");
    reset();
    glDrawElements(4, 4, 0x1401, order);
    current("draw.bytes");
    picture("draw.bytes");
    glDrawElements(4, 3, 0x1403, wide);
    current("draw.words");
    picture("draw.words");
    glDrawElements(7, 4, 0x1405, whole);
    current("draw.dwords");
    picture("draw.dwords");
    reset();
    glBegin(4);
    glDrawArrays(4, 0, 3);
    glDrawElements(4, 3, 0x1401, order);
    line("draw.inside", 0);
    glArrayElement(0);
    glArrayElement(1);
    glArrayElement(2);
    glEnd();
    current("draw.inside");
    picture("draw.inside");
    /* リストを作っている間に配列を読み、呼ぶときは読まない。 */
    glNewList(1, 0x1300);
    glDrawArrays(4, 0, 3);
    current("list.made");
    glDrawElements(4, 3, 0x1401, order);
    glBegin(4);
    glArrayElement(1);
    glArrayElement(2);
    glArrayElement(3);
    glEnd();
    glDrawArrays(99, 0, 3);
    glDrawArrays(4, 0, -1);
    glDrawElements(4, 3, 0, order);
    line("list.made", glGetError());
    glEndList();
    reset();
    every(FALSE);
    glVertexPointer(2, GL_FLOAT, 0, NULL);
    glColorPointer(3, 0x1401, 0, NULL);
    line("list.end", glGetError());
    glCallList(1);
    current("list.called");
    picture("list.called");
    glNormalPointer(GL_FLOAT, 0, NULL);
    glTexCoordPointer(4, GL_FLOAT, 0, NULL);
    glIndexPointer(GL_FLOAT, 0, NULL);
    glEdgeFlagPointer(0, NULL);
    glNewList(2, 0x1300);
    glInterleavedArrays(0x2A20, 0, (const void *)0x500);
    glEndList();
    arrays("list.weave");
    reset();
    glNewList(3, 0x1300);
    glDrawArrays(99, 0, 3);
    glEndList();
    line("list.mode", glGetError());
    glCallList(3);
    line("list.mode", glGetError());
    glNewList(3, 0x1300);
    glDrawArrays(4, 0, -1);
    glEndList();
    line("list.count", glGetError());
    glCallList(3);
    line("list.count", glGetError());
    glNewList(3, 0x1300);
    glDrawElements(4, 3, 0, order);
    glEndList();
    line("list.kind", glGetError());
    glCallList(3);
    line("list.kind", glGetError());
    /* 変えていない今の値を、配列は残すか。 */
    glEnableClientState(0x8074);
    glVertexPointer(2, GL_FLOAT, 0, corners);
    glNewList(4, 0x1300);
    glDrawArrays(4, 0, 3);
    glEndList();
    glColor3f(0.0f, 1.0f, 1.0f);
    glCallList(4);
    current("list.color");
    picture("list.color");
    every(FALSE);
}

void entry(void) {
    HBITMAP bitmap;
    HDC dc;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    dc = gl_surface(32, FALSE, 8, 8, &bitmap, &pixels);
    line("format", (DWORD)pick(dc, PFD_DRAW_TO_BITMAP, 32, 0, 0));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    points();
    weaves();
    pushes();
    elements();
    draws();
    put("glarray: exit\r\n");
    ExitProcess(42);
}
