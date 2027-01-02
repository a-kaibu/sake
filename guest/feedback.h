/*
 * フィードバック (glRenderMode の GL_FEEDBACK、opengl32 の「GDI Generic」)。
 *
 * - state.*: バッファの問い合わせと誤り。
 * - type.*: 五つの形式の点・線・三角形。
 * - shape.*: つなぎ方、切り取り、面の向き、塗り方。
 * - value.*: 色・光・テクスチャの座標・割る数。
 * - pixel.*: 画素の呼び出しの記録。
 * - full.*: バッファに入り切らない記録。
 */
#ifndef SAKE_GUEST_FEEDBACK_H
#define SAKE_GUEST_FEEDBACK_H

#include "glbits.h"
#include "wgl.h"

#define RENDER 0x1C00u
#define FEEDBACK 0x1C01u
#define SELECT 0x1C02u
#define MODE_2D 0x600u
#define MODE_3D 0x601u
#define MODE_COLOR 0x602u
#define MODE_TEXTURE 0x603u
#define MODE_FULL 0x604u
#define BUFFER_SIZE 0xDF1u
#define BUFFER_TYPE 0xDF2u
#define BUFFER_POINTER 0xDF0u
#define CULL_FACE 0xB44u
#define LIGHTING 0xB50u
#define LIGHT0 0x4000u
#define CLIP_PLANE0 0x3000u
#define TEXTURE_2D 0xDE1u
#define FLAT 0x1D00u
#define SMOOTH 0x1D01u
#define BACK 0x405u
#define FRONT 0x404u
#define FRONT_AND_BACK 0x408u
#define POINT_MODE 0x1B00u
#define LINE_MODE 0x1B01u
#define FILL_MODE 0x1B02u
#define WORDS 160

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

static void state(const char *name) {
    const void *at = 0;
    glGetPointerv(BUFFER_POINTER, &at);
    put(name);
    word(held(0xC40u));
    word(held(BUFFER_SIZE));
    word(held(BUFFER_TYPE));
    word(at == buffer);
    end_line();
}

static void single(const char *name, DWORD value) {
    put(name);
    word(value);
    end_line();
}

static void start(int size, DWORD type) {
    int i;
    for (i = 0; i < WORDS; i++) {
        ((volatile DWORD *)buffer)[i] = 0xCCCCCCCCu;
    }
    glFeedbackBuffer(size, type, (float *)buffer);
    glRenderMode(FEEDBACK);
}

static void finish(const char *name) {
    int count = glRenderMode(RENDER);
    int last = WORDS;
    int i;
    put(name);
    word((DWORD)count);
    while (last > 0 && ((volatile DWORD *)buffer)[last - 1] == 0xCCCCCCCCu) {
        last--;
    }
    for (i = 0; i < last; i++) {
        word(((volatile DWORD *)buffer)[i]);
    }
    end_line();
}

static void shape(DWORD mode, int count) {
    static const float at[6][2] = {{-0.7f, -0.6f}, {0.3f, -0.5f}, {0.55f, 0.4f}, {-0.2f, 0.65f}, {-0.6f, 0.1f}, {0.1f, 0.15f}};
    int i;
    glBegin(mode);
    for (i = 0; i < count; i++) {
        glVertex2f(at[i][0], at[i][1]);
    }
    glEnd();
}

static void states(void) {
    state("state.initial");
    single("state.nobuffer", (DWORD)glRenderMode(FEEDBACK));
    glFeedbackBuffer(8, 0x605u, (float *)buffer);
    state("state.badtype");
    glFeedbackBuffer(-1, MODE_2D, (float *)buffer);
    state("state.negative");
    glFeedbackBuffer(-1, 0x605u, (float *)buffer);
    state("state.both");
    glPassThrough(1.0f);
    state("state.render.pass");
    glFeedbackBuffer(0, MODE_3D, (float *)buffer);
    state("state.given");
    single("state.empty", (DWORD)glRenderMode(FEEDBACK));
    state("state.feeding");
    glFeedbackBuffer(8, MODE_2D, (float *)buffer);
    state("state.buffer.inside");
    single("state.again", (DWORD)glRenderMode(FEEDBACK));
    single("state.leave", (DWORD)glRenderMode(RENDER));
    glBegin(4);
    glPassThrough(2.0f);
    glFeedbackBuffer(4, MODE_2D, (float *)buffer);
    single("state.inside", (DWORD)glRenderMode(FEEDBACK));
    glEnd();
    state("state.inside.after");
    start(WORDS, MODE_2D);
    glPassThrough(3.5f);
    glBegin(0);
    glPassThrough(4.0f);
    glEnd();
    glInitNames();
    glPushName(1);
    glClear(0x4000u);
    finish("state.pass");
    glNewList(1, 0x1300u);
    glPassThrough(5.0f);
    glEndList();
    start(WORDS, MODE_2D);
    glCallList(1);
    glCallList(1);
    finish("state.list");
    glSelectBuffer(WORDS, buffer);
    glRenderMode(SELECT);
    glPassThrough(6.0f);
    single("state.select", (DWORD)glRenderMode(RENDER));
}

static void types(void) {
    static const DWORD type[5] = {MODE_2D, MODE_3D, MODE_COLOR, MODE_TEXTURE, MODE_FULL};
    int i;
    glColor4f(0.2f, 0.4f, 0.6f, 0.8f);
    glTexCoord4f(0.1f, 0.2f, 0.3f, 0.9f);
    for (i = 0; i < 5; i++) {
        start(WORDS, type[i]);
        shape(0, 1);
        shape(1, 2);
        shape(4, 3);
        finish("type");
    }
}

static void shapes(void) {
    static const int counts[10] = {2, 5, 4, 4, 6, 5, 5, 6, 6, 5};
    int mode;
    for (mode = 0; mode < 10; mode++) {
        start(WORDS, MODE_2D);
        shape((DWORD)mode, counts[mode]);
        finish("shape.mode");
    }
    glPolygonMode(FRONT_AND_BACK, LINE_MODE);
    start(WORDS, MODE_2D);
    shape(7, 4);
    finish("shape.lines.quad");
    start(WORDS, MODE_2D);
    shape(5, 4);
    finish("shape.lines.strip");
    start(WORDS, MODE_2D);
    shape(9, 5);
    finish("shape.lines.polygon");
    glPolygonMode(FRONT_AND_BACK, POINT_MODE);
    start(WORDS, MODE_2D);
    shape(9, 5);
    finish("shape.points.polygon");
    glPolygonMode(FRONT_AND_BACK, FILL_MODE);
    glEnable(CULL_FACE);
    start(WORDS, MODE_2D);
    shape(4, 3);
    glCullFace(FRONT);
    shape(4, 3);
    finish("shape.cull");
    glCullFace(BACK);
    glDisable(CULL_FACE);
    start(WORDS, MODE_3D);
    glBegin(4);
    glVertex3f(-1.7f, -0.3f, 0.2f);
    glVertex3f(0.4f, -0.6f, -0.4f);
    glVertex3f(0.3f, 1.9f, 0.7f);
    glEnd();
    finish("shape.clip.triangle");
    start(WORDS, MODE_3D);
    glBegin(1);
    glVertex3f(-1.7f, -0.3f, 0.2f);
    glVertex3f(0.4f, 1.6f, -0.4f);
    glVertex3f(1.4f, 1.6f, 0.0f);
    glVertex3f(1.9f, 1.8f, 0.0f);
    glEnd();
    finish("shape.clip.line");
    start(WORDS, MODE_2D);
    glBegin(3);
    glVertex2f(-0.5f, -0.5f);
    glVertex2f(1.5f, -0.5f);
    glVertex2f(0.5f, 0.5f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
    glVertex2f(0.0f, 0.0f);
    glBegin(0);
    glVertex2f(1.5f, 0.0f);
    glVertex2f(1.0f, 1.0f);
    glVertex2f(-1.0f, -1.0f);
    glEnd();
    finish("shape.clip.strip");
    start(WORDS, MODE_2D);
    glRectf(-0.5f, -0.25f, 0.25f, 0.5f);
    finish("shape.rect");
    glViewport(1, 2, 5, 3);
    glDepthRange(0.25, 0.75);
    start(WORDS, MODE_3D);
    shape(4, 3);
    finish("shape.viewport");
    glViewport(0, 0, 8, 8);
    glDepthRange(0.0, 1.0);
}

static void values(void) {
    glShadeModel(FLAT);
    start(WORDS, MODE_COLOR);
    glBegin(4);
    glColor4f(1, 0, 0, 1);
    glVertex2f(-0.5f, -0.5f);
    glColor4f(0, 1, 0, 0.5f);
    glVertex2f(0.5f, -0.5f);
    glColor4f(0, 0, 1, 0.25f);
    glVertex2f(0.0f, 0.5f);
    glEnd();
    glBegin(1);
    glColor4f(1, 0, 0, 1);
    glVertex2f(-0.5f, -0.5f);
    glColor4f(0, 1, 0, 1);
    glVertex2f(0.5f, -0.5f);
    glEnd();
    finish("value.flat");
    glShadeModel(SMOOTH);
    start(WORDS, MODE_COLOR);
    glColor4f(1.5f, -0.5f, 0.333f, 2.0f);
    shape(0, 1);
    glColor4ub(1, 127, 128, 254);
    shape(0, 1);
    finish("value.clamped");
    start(WORDS, MODE_COLOR);
    glBegin(1);
    glColor4f(1, 0, 0, 1);
    glVertex2f(-1.6f, 0.1f);
    glColor4f(0, 1, 0.3f, 0);
    glVertex2f(0.7f, 0.2f);
    glEnd();
    finish("value.clipped");
    glEnable(LIGHTING);
    glEnable(LIGHT0);
    start(WORDS, MODE_COLOR);
    glNormal3f(0.3f, 0.4f, 0.866f);
    shape(0, 1);
    finish("value.lit");
    start(WORDS, MODE_COLOR);
    glBegin(1);
    glNormal3f(0.3f, 0.4f, 0.866f);
    glVertex2f(-1.7f, 0.1f);
    glNormal3f(0.0f, 0.0f, 1.0f);
    glVertex2f(0.7f, 0.2f);
    glEnd();
    finish("value.lit.clipped");
    glDisable(LIGHTING);
    glDisable(LIGHT0);
    glColor4f(1, 1, 1, 1);
    glMatrixMode(0x1702u);
    glLoadIdentity();
    glTranslatef(0.5f, 0.25f, 0.0f);
    glScalef(2.0f, 3.0f, 1.0f);
    glMatrixMode(0x1700u);
    start(WORDS, MODE_TEXTURE);
    glTexCoord2f(0.1f, 0.7f);
    shape(0, 1);
    finish("value.texture.matrix");
    glMatrixMode(0x1702u);
    glLoadIdentity();
    glMatrixMode(0x1701u);
    glLoadIdentity();
    glFrustum(-1, 1, -1, 1, 1, 10);
    glMatrixMode(0x1700u);
    start(WORDS, MODE_FULL);
    glBegin(4);
    glVertex3f(0.0f, 0.0f, -1.5f);
    glVertex3f(0.5f, 0.0f, -3.0f);
    glVertex3f(0.0f, 0.5f, -7.0f);
    glEnd();
    finish("value.perspective");
    glMatrixMode(0x1701u);
    glLoadIdentity();
    glMatrixMode(0x1700u);
}

static void pixels(void) {
    static const BYTE white[4] = {0xFF, 0xFF, 0xFF, 0xFF};
    glColor4f(0.2f, 0.4f, 0.6f, 0.8f);
    glTexCoord2f(0.1f, 0.7f);
    glRasterPos3f(-0.25f, 0.5f, 0.5f);
    start(WORDS, MODE_FULL);
    glDrawPixels(1, 1, 0x1908u, 0x1401u, white);
    glBitmap(8, 1, 0, 0, 2.0f, 1.0f, white);
    glCopyPixels(4, 4, 1, 1, 0x1800u);
    glRasterPos2f(0.5f, 0.5f);
    finish("pixel.valid");
    start(WORDS, MODE_2D);
    glBitmap(0, 0, 0, 0, 1.0f, 0, white);
    glBitmap(8, 1, 0, 0, 1.0f, 0, white);
    finish("pixel.moved");
    glRasterPos2f(2.0f, 2.0f);
    start(WORDS, MODE_2D);
    glDrawPixels(1, 1, 0x1908u, 0x1401u, white);
    glBitmap(8, 1, 0, 0, 2.0f, 0, white);
    finish("pixel.invalid");
}

static void full(void) {
    int size;
    for (size = 0; size <= 7; size++) {
        start(size, MODE_2D);
        shape(1, 2);
        finish("full");
    }
}

static void colour(const char *name, DWORD pname) {
    float value[4] = {-1, -1, -1, -1};
    int i;
    glGetFloatv(pname, value);
    put(name);
    for (i = 0; i < 4; i++) {
        word(*(volatile DWORD *)&value[i]);
    }
    end_line();
}

static void fresh(void) {
    glColor4f(0.2f, 0.7f, 0.3f, 0.9f);
}

/* 今の色が、描き方の切り替えでどう変わるか。 */
static void drift(void) {
    float mix[3] = {0.5f, 0.5f, 0.5f};
    int i;
    fresh();
    colour("drift.set", 0xB00u);
    glFeedbackBuffer(WORDS, MODE_COLOR, (float *)buffer);
    colour("drift.buffer", 0xB00u);
    glRenderMode(FEEDBACK);
    colour("drift.entered", 0xB00u);
    glRenderMode(RENDER);
    colour("drift.left", 0xB00u);
    for (i = 0; i < 3; i++) {
        glRenderMode(FEEDBACK);
        glRenderMode(RENDER);
        colour("drift.again", 0xB00u);
    }
    fresh();
    start(WORDS, MODE_COLOR);
    shape(0, 1);
    colour("drift.drawn", 0xB00u);
    finish("drift.point");
    colour("drift.after", 0xB00u);
    fresh();
    shape(4, 3);
    colour("drift.render", 0xB00u);
    glClear(0x4000u);
    colour("drift.clear", 0xB00u);
    fresh();
    glSelectBuffer(WORDS, buffer);
    glRenderMode(SELECT);
    glRenderMode(RENDER);
    colour("drift.select", 0xB00u);
    fresh();
    glRasterPos2f(0.0f, 0.0f);
    colour("drift.raster", 0xB04u);
    start(WORDS, MODE_COLOR);
    glBegin(0);
    glColor4f(0.2f, 0.7f, 0.3f, 0.9f);
    glVertex2f(0.0f, 0.0f);
    glColor3f(mix[0], mix[1], mix[2]);
    glVertex2f(0.5f, 0.0f);
    glColor4f(0.1f, 0.35f, 0.65f, 0.55f);
    glVertex2f(0.0f, 0.5f);
    glEnd();
    finish("drift.vertices");
    colour("drift.kept", 0xB00u);
}

/* 切った頂点のテクスチャの座標、裏の面、霧、辺の印、奥行きのずらし。 */
static void extras(void) {
    static const BYTE texel[4] = {0xFF, 0x80, 0x40, 0xFF};
    static const float green[4] = {0.0f, 1.0f, 0.0f, 1.0f};
    glColor4f(1, 1, 1, 1);
    glTexImage2D(TEXTURE_2D, 0, 0x1908, 1, 1, 0, 0x1908u, 0x1401u, texel);
    glEnable(TEXTURE_2D);
    start(WORDS, MODE_TEXTURE);
    glBegin(1);
    glTexCoord4f(0.0f, 0.5f, 0.25f, 1.0f);
    glVertex2f(-2.0f, 0.0f);
    glTexCoord4f(1.0f, 1.0f, 0.75f, 2.0f);
    glVertex2f(0.5f, 0.5f);
    glEnd();
    glBegin(4);
    glTexCoord2f(0.0f, 0.0f);
    glVertex2f(-2.0f, -0.5f);
    glTexCoord2f(1.0f, 0.0f);
    glVertex2f(0.5f, -0.5f);
    glTexCoord2f(0.5f, 1.0f);
    glVertex2f(0.0f, 0.5f);
    glEnd();
    finish("extra.texture.clipped");
    glDisable(TEXTURE_2D);
    glEnable(LIGHTING);
    glEnable(LIGHT0);
    glMaterialfv(BACK, 0x1602u, green);
    glLightModeli(0xB52u, 1);
    start(WORDS, MODE_COLOR);
    glBegin(4);
    glNormal3f(0.0f, 0.0f, -1.0f);
    glVertex2f(-0.5f, -0.5f);
    glVertex2f(0.0f, 0.5f);
    glVertex2f(0.5f, -0.5f);
    glEnd();
    finish("extra.back.lit");
    glLightModeli(0xB52u, 0);
    glDisable(LIGHTING);
    glDisable(LIGHT0);
    glColor4f(1, 0, 0, 1);
    glEnable(0xB60u);
    glFogi(0xB65u, 0x2601);
    glFogf(0xB63u, 0.0f);
    glFogf(0xB64u, 2.0f);
    glFogfv(0xB66u, green);
    start(WORDS, MODE_COLOR);
    glBegin(0);
    glVertex3f(0.0f, 0.0f, 0.9f);
    glEnd();
    finish("extra.fog");
    glDisable(0xB60u);
    glPolygonMode(FRONT_AND_BACK, LINE_MODE);
    start(WORDS, MODE_2D);
    glBegin(9);
    glVertex2f(-1.5f, -0.5f);
    glEdgeFlag(0);
    glVertex2f(0.5f, -0.5f);
    glEdgeFlag(1);
    glVertex2f(0.5f, 0.5f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
    finish("extra.lines.clipped");
    glPolygonMode(FRONT_AND_BACK, FILL_MODE);
    glPolygonOffset(1.0f, 100.0f);
    glEnable(0x8037u);
    start(WORDS, MODE_3D);
    shape(4, 3);
    finish("extra.offset");
    glDisable(0x8037u);
}

static void twice(const char *name, int between) {
    const char white[4] = {-1, -1, -1, -1};
    int i;
    float at[4];
    fresh();
    shape(4, 3);
    for (i = 0; i < 4; i++) {
        switch (between) {
        case 1: glRenderMode(RENDER); break;
        case 2: glFeedbackBuffer(WORDS, MODE_COLOR, (float *)buffer); glRenderMode(FEEDBACK); glRenderMode(RENDER); break;
        case 3: glEnable(CULL_FACE); glDisable(CULL_FACE); break;
        case 4: glShadeModel(FLAT); glShadeModel(SMOOTH); break;
        case 5: glClear(0x4000u); glFlush(); glFinish(); break;
        case 6: glViewport(0, 0, 8, 8); glMatrixMode(0x1701u); glMatrixMode(0x1700u); break;
        case 7: glEnable(LIGHTING); glDisable(LIGHTING); break;
        case 8: glRasterPos2f(0.0f, 0.0f); break;
        case 9: glDrawPixels(1, 1, 0x1908u, 0x1401u, white); break;
        case 10: glRectf(-0.5f, -0.5f, 0.5f, 0.5f); break;
        case 11: glGetFloatv(0xB00u, at); break;
        case 12: (void)glGetError(); break;
        case 13: glFlush(); break;
        case 14: glNormal3f(0.0f, 0.0f, 1.0f); glTexCoord2f(0.0f, 0.0f); break;
        case 15: glCallList(1); break;
        case 16: (void)glIsEnabled(CULL_FACE); break;
        case 17: glVertex2f(0.0f, 0.0f); break;
        case 18: glPassThrough(1.0f); break;
        default: break;
        }
        shape(4, 3);
    }
    colour(name, 0xB00u);
}

static void twice_all(void) {
    static const char *const names[19] = {"twice.none", "twice.mode", "twice.feedback", "twice.cull", "twice.shade", "twice.clear", "twice.matrix", "twice.light", "twice.raster", "twice.pixels", "twice.rect",
        "twice.get", "twice.error", "twice.flush", "twice.attribute", "twice.list", "twice.is", "twice.vertex", "twice.pass"};
    int between;
    for (between = 0; between <= 18; between++) {
        twice(names[between], between);
    }
    fresh();
    shape(4, 3);
    glColor4f(0.2f, 0.7f, 0.3f, 0.9f);
    colour("twice.reset", 0xB00u);
    start(WORDS, MODE_COLOR);
    shape(0, 1);
    shape(0, 1);
    finish("twice.inside");
    colour("twice.left", 0xB00u);
}

static void cut(const char *name, DWORD mode, int count) {
    static const float at[6][2] = {{-1.6f, -0.6f}, {0.3f, -0.5f}, {0.55f, 1.4f}, {-0.2f, 0.65f}, {-0.6f, 0.1f}, {1.7f, 0.15f}};
    int i;
    start(WORDS, MODE_COLOR);
    glBegin(mode);
    for (i = 0; i < count; i++) {
        glColor4f(i & 1 ? 0.2f : 0.9f, i & 2 ? 0.35f : 0.65f, 0.1f * (float)i, 1.0f);
        glVertex2f(at[i][0], at[i][1]);
    }
    glEnd();
    finish(name);
}

/* 切った四角形と多角形の三角形への分け方。 */
static void cuts(void) {
    static const double plane[4] = {1.0, 1.0, 0.0, 0.5};
    cut("cut.strip", 5, 4);
    cut("cut.fan", 6, 4);
    cut("cut.quad", 7, 4);
    cut("cut.quads", 8, 4);
    cut("cut.polygon", 9, 5);
    glShadeModel(FLAT);
    cut("cut.flat.quad", 7, 4);
    cut("cut.flat.polygon", 9, 5);
    glShadeModel(SMOOTH);
    glClipPlane(CLIP_PLANE0, plane);
    glEnable(CLIP_PLANE0);
    cut("cut.plane.quad", 7, 4);
    glDisable(CLIP_PLANE0);
    start(WORDS, MODE_2D);
    glRectf(-1.5f, -0.25f, 0.25f, 1.5f);
    finish("cut.rect");
    glPolygonMode(FRONT_AND_BACK, LINE_MODE);
    cut("cut.lines.quad", 7, 4);
    cut("cut.lines.strip", 5, 4);
    glPolygonMode(FRONT_AND_BACK, POINT_MODE);
    cut("cut.points.quad", 7, 4);
    glPolygonMode(FRONT_AND_BACK, FILL_MODE);
}

static void arrays(void) {
    static const float at[3][2] = {{-0.5f, -0.5f}, {0.5f, -0.5f}, {0.0f, 0.5f}};
    glEnableClientState(0x8074u);
    glVertexPointer(2, 0x1406u, 0, at);
    fresh();
    glDrawArrays(4, 0, 3);
    glDrawArrays(4, 0, 3);
    glDrawArrays(4, 0, 3);
    colour("arrays.drawn", 0xB00u);
    fresh();
    shape(4, 3);
    glDrawArrays(4, 0, 3);
    shape(4, 3);
    colour("arrays.mixed", 0xB00u);
    glDisableClientState(0x8074u);
}

static void odd(void) {
    static const BYTE white[4] = {0xFF, 0xFF, 0xFF, 0xFF};
    static const float at[4][2] = {{1.5f, 0.3f}, {1.7f, 0.6f}, {0.31f, -0.27f}, {-0.43f, 0.59f}};
    static const double plane[4] = {0.0, -1.0, 0.0, 0.1};
    int i;
    int mode;
    glRasterPos2f(-0.3f, 0.3f);
    start(WORDS, MODE_2D);
    glBitmap(0, 0, 0, 0, 0.3f, 0.3f, white);
    glBitmap(8, 1, 0, 0, 0, 0, white);
    glRasterPos2f(0.17f, -0.77f);
    glDrawPixels(1, 1, 0x1908u, 0x1401u, white);
    glCopyPixels(0, 0, 0, 0, 0x1800u);
    finish("odd.raster");
    for (mode = 1; mode <= 3; mode++) {
        start(WORDS, MODE_2D);
        glBegin((DWORD)mode);
        for (i = 0; i < 4; i++) {
            glVertex2f(at[i][0], at[i][1]);
        }
        glEnd();
        finish("odd.lines");
    }
    glClipPlane(CLIP_PLANE0, plane);
    glEnable(CLIP_PLANE0);
    glPolygonMode(FRONT_AND_BACK, LINE_MODE);
    start(WORDS, MODE_2D);
    shape(9, 5);
    finish("odd.outline");
    glPolygonMode(FRONT_AND_BACK, FILL_MODE);
    glDisable(CLIP_PLANE0);
    start(WORDS, MODE_2D);
    glBegin(9);
    glVertex2f(-0.5f, -0.5f);
    glVertex2f(0.5f, -0.5f);
    glVertex2f(0.5f, 0.5f);
    glVertex2f(-0.5f, 0.5f);
    glEnd();
    finish("odd.square");
}

static void scenes(void) {
    states();
    types();
    shapes();
    values();
    pixels();
    full();
    drift();
    extras();
    twice_all();
    cuts();
    arrays();
    odd();
}

#endif
