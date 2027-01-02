/*
 * 選択 (glRenderMode の GL_SELECT) と名前の積み場 (opengl32 の「GDI Generic」)。
 *
 * - state.*: 描き方と名前の積み場の状態と誤り。
 * - hit.*: 名前の積み場を変えたときに書く記録と、glRenderMode の返す数。
 * - depth.*: 記録の奥行きの値。
 * - shape.*: どの形が当たりになるか。
 * - full.*: バッファに入り切らない記録。
 * - list.*: 表示リストの中の呼び出し。
 */
#ifndef SAKE_GUEST_SELECT_H
#define SAKE_GUEST_SELECT_H

#include "glbits.h"
#include "wgl.h"

#define RENDER 0x1C00u
#define FEEDBACK 0x1C01u
#define SELECT 0x1C02u
#define RENDER_MODE 0xC40u
#define NAME_DEPTH 0xD70u
#define MAX_NAME_DEPTH 0xD37u
#define SELECTION_SIZE 0xDF4u
#define CULL_FACE 0xB44u
#define CLIP_PLANE0 0x3000u
#define BACK 0x405u
#define FRONT_AND_BACK 0x408u
#define POINT_MODE 0x1B00u
#define LINE_MODE 0x1B01u
#define FILL_MODE 0x1B02u
#define VERTEX_ARRAY 0x8074u
#define WORDS 40

static DWORD buffer[WORDS];

static void word(DWORD value) {
    put(" ");
    put_hex(value);
}

static DWORD held(DWORD name) {
    int value = -1;
    glGetIntegerv(name, &value);
    return *(volatile DWORD *)&value;
}

static void end_line(void) {
    word(glGetError());
    word(glGetError());
    put("\r\n");
}

/* 描き方、名前の数、バッファの大きさ。 */
static void state(const char *name) {
    put(name);
    word(held(RENDER_MODE));
    word(held(NAME_DEPTH));
    word(held(SELECTION_SIZE));
    end_line();
}

/* 描き方とバッファの大きさ。名前の数が決まらない間のもの。 */
static void unnamed(const char *name) {
    put(name);
    word(held(RENDER_MODE));
    word(held(SELECTION_SIZE));
    end_line();
}

static void single(const char *name, DWORD value) {
    put(name);
    word(value);
    end_line();
}

/* 選択を始める。名前は `name` を一つ積む。 */
static void start(int size, DWORD name) {
    int i;
    for (i = 0; i < WORDS; i++) {
        ((volatile DWORD *)buffer)[i] = 0xCCCCCCCCu;
    }
    glSelectBuffer(size, buffer);
    glRenderMode(SELECT);
    glInitNames();
    glPushName(name);
}

/* 選択を終え、返る数と、バッファの書かれた所までを書き出す。 */
static void finish(const char *name) {
    int hits = glRenderMode(RENDER);
    int last = WORDS;
    int i;
    put(name);
    word((DWORD)hits);
    while (last > 0 && ((volatile DWORD *)buffer)[last - 1] == 0xCCCCCCCCu) {
        last--;
    }
    for (i = 0; i < last; i++) {
        word(((volatile DWORD *)buffer)[i]);
    }
    end_line();
}

static void triangle(float x, float y, float z) {
    glBegin(4);
    glVertex3f(x, y, z);
    glVertex3f(x + 0.25f, y, z);
    glVertex3f(x, y + 0.25f, z);
    glEnd();
}

static void states(void) {
    state("state.initial");
    single("state.max", held(MAX_NAME_DEPTH));
    single("state.nobuffer", (DWORD)glRenderMode(SELECT));
    unnamed("state.nobuffer.after");
    single("state.feedback", (DWORD)glRenderMode(FEEDBACK));
    single("state.badmode", (DWORD)glRenderMode(5));
    glSelectBuffer(-1, buffer);
    unnamed("state.negative");
    glPushName(1);
    glPopName();
    glLoadName(2);
    glInitNames();
    unnamed("state.render.names");
    glSelectBuffer(0, buffer);
    single("state.empty", (DWORD)glRenderMode(SELECT));
    state("state.selecting");
    glSelectBuffer(8, buffer);
    state("state.buffer.inside");
    glLoadName(3);
    state("state.load.empty");
    glPopName();
    state("state.pop.empty");
    {
        int i;
        for (i = 0; i < 65; i++) {
            glPushName((DWORD)i);
        }
    }
    state("state.push.full");
    glInitNames();
    state("state.init");
    single("state.again", (DWORD)glRenderMode(SELECT));
    single("state.leave", (DWORD)glRenderMode(RENDER));
    state("state.left");
    glBegin(4);
    single("state.inside", (DWORD)glRenderMode(SELECT));
    glInitNames();
    glPushName(1);
    glSelectBuffer(4, buffer);
    glEnd();
    state("state.inside.after");
}

static void hits(void) {
    start(WORDS, 7);
    finish("hit.none");
    start(WORDS, 7);
    triangle(0, 0, 0);
    finish("hit.one");
    start(WORDS, 7);
    triangle(0, 0, 0);
    glLoadName(8);
    triangle(0, 0, 0.5f);
    triangle(0, 0, -0.5f);
    glPushName(9);
    glPushName(10);
    triangle(0, 0, 0);
    glPopName();
    glPopName();
    glPopName();
    triangle(0, 0, 0);
    glInitNames();
    triangle(0, 0, 0);
    finish("hit.stack");
    start(WORDS, 7);
    glLoadName(8);
    glLoadName(9);
    finish("hit.nothing.between");
    start(WORDS, 7);
    glInitNames();
    glRectf(0, 0, 0.5f, 0.5f);
    finish("hit.nameless");
}

static void depths(void) {
    static const float at[] = {-1.0f, -0.999f, -0.5f, 0.0f, 0.1f, 0.5f, 0.999f, 1.0f, 0.33333334f};
    DWORD i;
    for (i = 0; i < sizeof at / sizeof at[0]; i++) {
        start(WORDS, i);
        triangle(0, 0, at[i]);
        finish("depth.at");
    }
    start(WORDS, 1);
    glDepthRange(0.25, 0.75);
    triangle(0, 0, -1.0f);
    triangle(0, 0, 1.0f);
    finish("depth.range");
    glDepthRange(1.0, 0.0);
    start(WORDS, 1);
    triangle(0, 0, -0.5f);
    finish("depth.reversed");
    glDepthRange(0.0, 1.0);
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(0, 0, -2.0f);
    glVertex3f(0.5f, 0, 0.5f);
    glVertex3f(0, 0.5f, 2.0f);
    glEnd();
    finish("depth.clipped");
}

static void square(void) {
    glRectf(-0.25f, -0.25f, 0.25f, 0.25f);
}

static void shapes(void) {
    static const double plane[4] = {1, 0, 0, -0.5};
    static const float corners[6] = {0, 0, 0.5f, 0, 0, 0.5f};
    static const BYTE bits[4] = {0xFF, 0, 0, 0};
    DWORD i;
    static const float points[][2] = {{0, 0}, {1.0f, 1.0f}, {1.01f, 0}, {-1.0f, 0}};
    for (i = 0; i < 4; i++) {
        start(WORDS, i);
        glPointSize(9.0f);
        glBegin(0);
        glVertex2f(points[i][0], points[i][1]);
        glEnd();
        glPointSize(1.0f);
        finish("shape.point");
    }
    start(WORDS, 1);
    glBegin(1);
    glVertex2f(-2, 0.5f);
    glVertex2f(2, 0.5f);
    glEnd();
    finish("shape.line.across");
    start(WORDS, 1);
    glBegin(1);
    glVertex2f(-2, 1.5f);
    glVertex2f(2, 1.5f);
    glEnd();
    finish("shape.line.out");
    start(WORDS, 1);
    glBegin(1);
    glVertex2f(0, 0);
    glEnd();
    finish("shape.line.half");
    start(WORDS, 1);
    glBegin(4);
    glVertex2f(0, 0);
    glVertex2f(0.5f, 0);
    glEnd();
    finish("shape.triangle.two");
    start(WORDS, 1);
    triangle(2, 2, 0);
    finish("shape.outside");
    start(WORDS, 1);
    glBegin(4);
    glVertex2f(-3, -3);
    glVertex2f(3, -3);
    glVertex2f(0, 3);
    glEnd();
    finish("shape.covering");
    start(WORDS, 1);
    glBegin(4);
    glVertex2f(0, 0);
    glVertex2f(0, 0);
    glVertex2f(0, 0);
    glEnd();
    finish("shape.degenerate");
    glEnable(CULL_FACE);
    start(WORDS, 1);
    triangle(0, 0, 0);
    finish("shape.cull.front.kept");
    start(WORDS, 1);
    glBegin(4);
    glVertex2f(0, 0);
    glVertex2f(0, 0.5f);
    glVertex2f(0.5f, 0);
    glEnd();
    finish("shape.cull.back");
    glCullFace(FRONT_AND_BACK);
    start(WORDS, 1);
    triangle(0, 0, 0);
    glBegin(1);
    glVertex2f(0, 0);
    glVertex2f(0.5f, 0);
    glEnd();
    finish("shape.cull.both.line");
    glCullFace(BACK);
    glDisable(CULL_FACE);
    glPolygonMode(FRONT_AND_BACK, LINE_MODE);
    start(WORDS, 1);
    glBegin(4);
    glVertex2f(-3, -3);
    glVertex2f(3, -3);
    glVertex2f(0, 3);
    glEnd();
    finish("shape.outline.around");
    glPolygonMode(FRONT_AND_BACK, POINT_MODE);
    start(WORDS, 1);
    square();
    finish("shape.corners");
    start(WORDS, 1);
    glRectf(-2, -2, 2, 2);
    finish("shape.corners.out");
    glPolygonMode(FRONT_AND_BACK, FILL_MODE);
    glEnable(CLIP_PLANE0);
    glClipPlane(CLIP_PLANE0, plane);
    start(WORDS, 1);
    square();
    finish("shape.plane.out");
    glDisable(CLIP_PLANE0);
    start(WORDS, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    finish("shape.clear");
    start(WORDS, 1);
    glRasterPos3f(0, 0, 0.5f);
    finish("shape.raster");
    start(WORDS, 1);
    glRasterPos2f(3, 0);
    finish("shape.raster.out");
    glRasterPos2f(0, 0);
    start(WORDS, 1);
    glBitmap(8, 1, 0, 0, 0, 0, bits);
    finish("shape.bitmap");
    start(WORDS, 1);
    glDrawPixels(1, 1, 0x1908, GL_UNSIGNED_BYTE, bits);
    finish("shape.pixels");
    glEnableClientState(VERTEX_ARRAY);
    glVertexPointer(2, GL_FLOAT, 0, corners);
    start(WORDS, 1);
    glDrawArrays(4, 0, 3);
    finish("shape.arrays");
}

static void full(void) {
    static const int sizes[] = {0, 1, 2, 3, 4, 5, 7, 8};
    DWORD i;
    for (i = 0; i < sizeof sizes / sizeof sizes[0]; i++) {
        start(sizes[i], 5);
        triangle(0, 0, 0);
        glLoadName(6);
        triangle(0, 0, 0.5f);
        finish("full.two");
    }
    start(3, 5);
    triangle(0, 0, 0);
    glLoadName(6);
    glLoadName(7);
    single("full.again", (DWORD)glRenderMode(SELECT));
    finish("full.after");
}

static void lists(void) {
    glNewList(1, 0x1300);
    glLoadName(4);
    triangle(0, 0, 0);
    glPushName(5);
    triangle(0, 0, 0.5f);
    glPopName();
    glEndList();
    start(WORDS, 1);
    glCallList(1);
    finish("list.called");
    start(WORDS, 1);
    glNewList(2, 0x1300);
    single("list.mode", (DWORD)glRenderMode(RENDER));
    glEndList();
    finish("list.mode.after");
}

static void more(void) {
    static const double plane[4] = {0, 0, 1, 0};
    int i;
    DWORD depth;
    glSelectBuffer(WORDS, buffer);
    glRenderMode(SELECT);
    for (i = 0; i < 130; i++) {
        glPushName((DWORD)i);
    }
    state("more.overflow");
    glLoadName(7);
    state("more.overflow.load");
    glRenderMode(RENDER);
    glRenderMode(SELECT);
    state("more.reentered");
    single("more.leave", (DWORD)glRenderMode(RENDER));
    start(WORDS, 1);
    glPushName(2);
    glRenderMode(SELECT);
    depth = held(NAME_DEPTH);
    single("more.restart.depth", depth);
    triangle(0, 0, 0);
    finish("more.restart");
    {
        const void *at = 0;
        glGetPointerv(0xDF3u, &at);
        single("more.pointer", at == buffer);
    }
    /* 奥行きと割る数の違う頂点。 */
    glMatrixMode(0x1701u);
    glLoadIdentity();
    glFrustum(-1, 1, -1, 1, 1, 10);
    glMatrixMode(0x1700u);
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(0, 0, -1.5f);
    glVertex3f(0.5f, 0, -3.0f);
    glVertex3f(0, 0.5f, -7.0f);
    glEnd();
    finish("more.perspective");
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(0, 0, -0.5f);
    glVertex3f(0.5f, 0, -3.0f);
    glVertex3f(0, 0.5f, -20.0f);
    glEnd();
    finish("more.perspective.clipped");
    start(WORDS, 1);
    glBegin(1);
    glVertex3f(0, 0, -0.5f);
    glVertex3f(0.1f, 0, -2.3f);
    glEnd();
    finish("more.line.clipped");
    glMatrixMode(0x1701u);
    glLoadIdentity();
    glMatrixMode(0x1700u);
    start(WORDS, 1);
    glBegin(7);
    glVertex3f(-2, -2, -0.9f);
    glVertex3f(2, -2, -0.3f);
    glVertex3f(2, 2, 0.7f);
    glVertex3f(-2, 2, 0.1f);
    glEnd();
    finish("more.quad.clipped");
    start(WORDS, 1);
    glBegin(9);
    glVertex3f(0, 0, 0.1f);
    glVertex3f(0.5f, 0, 0.2f);
    glVertex3f(0.5f, 0.5f, 0.3f);
    glVertex3f(0, 0.5f, 0.4f);
    glEnd();
    glBegin(5);
    glVertex3f(0, 0, -0.8f);
    glVertex3f(0.5f, 0, -0.7f);
    glVertex3f(0, 0.5f, -0.6f);
    glVertex3f(0.5f, 0.5f, -0.5f);
    glEnd();
    finish("more.polygons");
    glEnable(CLIP_PLANE0);
    glClipPlane(CLIP_PLANE0, plane);
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(0, 0, -0.5f);
    glVertex3f(0.5f, 0, 0.5f);
    glVertex3f(0, 0.5f, 0.75f);
    glEnd();
    finish("more.plane.cut");
    glDisable(CLIP_PLANE0);
    start(WORDS, 1);
    glRectf(0, 0, 0.5f, 0.5f);
    finish("more.rect");
    glViewport(0, 0, 1, 1);
    start(WORDS, 1);
    triangle(0.9f, 0.9f, 0);
    finish("more.viewport");
    glViewport(0, 0, 8, 8);
    start(WORDS, 1);
    glEnable(0xC11u);
    glScissor(0, 0, 0, 0);
    triangle(0, 0, 0);
    finish("more.scissor");
    glDisable(0xC11u);
}

static DWORD corner(void) {
    DWORD pixel = 0;
    glReadPixels(0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, &pixel);
    return pixel;
}

/* 選択の間の画素の呼び出しが、面とラスタの位置を変えるか。 */
static void pixels(void) {
    static const BYTE white[4] = {0xFF, 0xFF, 0xFF, 0xFF};
    float at[4];
    glClearColor(0, 0, 1, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    glClearColor(1, 0, 0, 1);
    start(WORDS, 1);
    glClear(GL_COLOR_BUFFER_BIT);
    finish("pixels.clear.selected");
    single("pixels.clear", corner());
    glRasterPos2f(-1.0f, -1.0f);
    start(WORDS, 1);
    glDrawPixels(1, 1, GL_RGBA, GL_UNSIGNED_BYTE, white);
    glBitmap(8, 1, 0, 0, 2.0f, 0, white);
    glCopyPixels(4, 4, 1, 1, 0x1800u);
    finish("pixels.draw.selected");
    single("pixels.draw", corner());
    glGetFloatv(0xB07u, at);
    single("pixels.raster", *(volatile DWORD *)&at[0]);
}

static void clipped(void) {
    glMatrixMode(0x1701u);
    glLoadIdentity();
    glFrustum(-1, 1, -1, 1, 1, 10);
    glMatrixMode(0x1700u);
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(0.0f, 0.0f, -3.0f);
    glVertex3f(0.5f, 0.0f, -20.0f);
    glVertex3f(0.0f, 0.5f, -5.0f);
    glEnd();
    finish("clipped.far");
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(0.0f, 0.0f, -0.5f);
    glVertex3f(0.1f, 0.0f, -3.0f);
    glVertex3f(0.0f, 0.1f, -5.0f);
    glEnd();
    finish("clipped.near");
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(0.0f, 0.0f, -2.0f);
    glVertex3f(10.0f, 0.0f, -3.0f);
    glVertex3f(0.0f, 0.5f, -7.0f);
    glEnd();
    finish("clipped.side");
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(0.0f, 0.0f, -2.0f);
    glVertex3f(10.0f, 10.0f, -3.0f);
    glVertex3f(-0.5f, 0.5f, -7.0f);
    glEnd();
    finish("clipped.corner");
    start(WORDS, 1);
    glBegin(1);
    glVertex3f(0.0f, 0.0f, -3.0f);
    glVertex3f(0.0f, 0.0f, -20.0f);
    glEnd();
    finish("clipped.farline");
    start(WORDS, 1);
    glBegin(1);
    glVertex3f(0.0f, 0.0f, -0.5f);
    glVertex3f(0.0f, 0.0f, -3.0f);
    glEnd();
    finish("clipped.nearline");
    start(WORDS, 1);
    glBegin(1);
    glVertex3f(0.0f, 0.0f, -2.0f);
    glVertex3f(10.0f, 0.0f, -7.0f);
    glEnd();
    finish("clipped.sideline");
    start(WORDS, 1);
    glBegin(1);
    glVertex3f(0.3f, 0.1f, -2.5f);
    glVertex3f(1.0f, 2.0f, -33.0f);
    glEnd();
    finish("clipped.farline2");
    glMatrixMode(0x1701u);
    glLoadIdentity();
    glMatrixMode(0x1700u);
    start(WORDS, 1);
    glBegin(1);
    glVertex3f(-0.5f, 0, -0.5f);
    glVertex3f(3.0f, 0, 0.7f);
    glEnd();
    finish("clipped.flat.line");
    start(WORDS, 1);
    glBegin(4);
    glVertex3f(-0.7f, 0, -0.3f);
    glVertex3f(3.0f, 0.2f, 0.9f);
    glVertex3f(0, 2.3f, 0.35f);
    glEnd();
    finish("clipped.flat.triangle");
}

static void scenes(void) {
    states();
    hits();
    depths();
    shapes();
    full();
    lists();
    more();
    pixels();
    clipped();
}

#endif
