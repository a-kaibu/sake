/*
 * 複数の標本のレンダーバッファーへの、太い線・点・滑らかな形・多角形の型・解き方と写しを確かめる。Windows の互換パックで測る。
 */
#include "glmsaa.h"

#define GL_MULTISAMPLE 0x809D
#define GL_ALPHA_TO_COVERAGE 0x809E
#define GL_SAMPLE_COVERAGE 0x80A0

static void (WINAPI *coverage)(float value, unsigned char invert);

static const int COUNTS[] = {-2, 18, 32, 33, 64, 128, 255, 256, 257, 272, 512, 999, 1000, 1024, 65536, 65537, 65540, 0x7fffffff};

static void counts(void) {
    int i;
    for (i = 0; i < (int)(sizeof COUNTS / sizeof COUNTS[0]); i++) {
        bind_buffer(0x8D41, color_of[2]);
        store_many(0x8D41, 2, 0x8058, SIDE, SIDE);
        line("count", (DWORD)COUNTS[i]);
        store_many(0x8D41, COUNTS[i], 0x8058, SIDE, SIDE);
        line("error", glGetError());
        buffer_asked("samples", 0x8CAB);
        buffer_asked("width", 0x8D42);
    }
}

/* 4 標本の的に `scene` を描き、一つの標本の的に解いて書き出す。 */
static void shown(const char *name, void (*scene)(void)) {
    line(name, 0);
    bind_frame(0x8D40, frame_of[0]);
    glClear(GL_COLOR_BUFFER_BIT | 0x100);
    scene();
    line("error", glGetError());
    bind_frame(0x8CA8, frame_of[0]);
    bind_frame(0x8CA9, frame_of[1]);
    blit(0, 0, SIDE, SIDE, 0, 0, SIDE, SIDE, 0x4000, 0x2600);
    bind_frame(0x8D40, frame_of[1]);
    seen_pixels();
}

static void lines(float x0, float y0, float x1, float y1) {
    glBegin(1);
    glColor3f(1.0f, 0.0f, 0.0f);
    corner(x0, y0, 0.0f);
    glColor3f(0.0f, 1.0f, 0.0f);
    corner(x1, y1, 0.0f);
    glEnd();
}

static void triangle(void) {
    glBegin(4);
    glColor4f(1.0f, 1.0f, 1.0f, 0.5f);
    corner(1.0f, 1.5f, 0.0f);
    corner(14.25f, 4.0f, 0.0f);
    corner(5.0f, 14.5f, 0.0f);
    glEnd();
}

static void wide(void) {
    glLineWidth(3.0f);
    lines(1.25f, 2.0f, 12.75f, 7.5f);
    lines(2.0f, 12.5f, 14.0f, 12.5f);
    glLineWidth(1.0f);
    glPointSize(3.0f);
    glBegin(0);
    corner(13.25f, 2.75f, 0.0f);
    glEnd();
    glPointSize(1.0f);
}

static void thin(void) {
    glBegin(2);
    glColor3f(1.0f, 1.0f, 1.0f);
    corner(1.25f, 1.5f, 0.0f);
    corner(13.5f, 3.25f, 0.0f);
    corner(6.75f, 14.0f, 0.0f);
    glEnd();
    lines(8.0f, 8.5f, 15.0f, 8.5f);
    lines(11.5f, 10.0f, 11.5f, 15.0f);
}

static void rounded(void) {
    glEnable(0x0B10);
    glPointSize(5.0f);
    glBegin(0);
    glColor3f(1.0f, 1.0f, 1.0f);
    corner(4.25f, 4.5f, 0.0f);
    glEnd();
    glPointSize(1.0f);
    glDisable(0x0B10);
    glEnable(0x0B20);
    glLineWidth(2.0f);
    lines(2.0f, 10.0f, 14.0f, 14.5f);
    glLineWidth(1.0f);
    glDisable(0x0B20);
}

static void single(void) {
    glDisable(GL_MULTISAMPLE);
    line("error", glGetError());
    line("enabled", glIsEnabled(GL_MULTISAMPLE));
    triangle();
    lines(9.5f, 0.5f, 15.5f, 6.25f);
    glEnable(GL_MULTISAMPLE);
}

static void covered(void) {
    glEnable(GL_SAMPLE_COVERAGE);
    coverage(0.5f, 0);
    triangle();
    glDisable(GL_SAMPLE_COVERAGE);
}

static void alphaed(void) {
    glEnable(GL_ALPHA_TO_COVERAGE);
    triangle();
    glDisable(GL_ALPHA_TO_COVERAGE);
}

static void outlined(void) {
    glPolygonMode(0x0408, 0x1B01);
    triangle();
    glPolygonMode(0x0408, 0x1B02);
}

static void stippled(void) {
    glEnable(0x0B24);
    glLineStipple(2, 0x0F0F);
    lines(1.0f, 3.5f, 15.0f, 3.5f);
    lines(1.0f, 6.0f, 14.0f, 12.0f);
    glDisable(0x0B24);
}

static void cleared(void) {
    triangle();
    glEnable(GL_SCISSOR_TEST);
    glScissor(2, 2, 6, 6);
    glClearColor(0.0f, 0.0f, 1.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glDisable(GL_SCISSOR_TEST);
}

/* 写しと解き方。 */
static void moves(void) {
    static DWORD depths[1];
    static DWORD texture[1];
    target(0, 4);
    target(1, 0);
    target(2, 4);
    bind_frame(0x8D40, frame_of[0]);
    glClear(GL_COLOR_BUFFER_BIT | 0x100);
    glEnable(0x0B71);
    triangle();
    glDisable(0x0B71);

    line("same", 0);
    bind_frame(0x8CA8, frame_of[0]);
    bind_frame(0x8CA9, frame_of[2]);
    blit(0, 0, SIDE, SIDE, 0, 0, SIDE, SIDE, 0x4100, 0x2600);
    line("error", glGetError());
    bind_frame(0x8CA8, frame_of[2]);
    bind_frame(0x8CA9, frame_of[1]);
    blit(0, 0, SIDE, SIDE, 0, 0, SIDE, SIDE, 0x4000, 0x2600);
    bind_frame(0x8D40, frame_of[1]);
    seen_pixels();

    line("flipped", 0);
    glClear(GL_COLOR_BUFFER_BIT | 0x100);
    bind_frame(0x8CA8, frame_of[0]);
    bind_frame(0x8CA9, frame_of[1]);
    blit(0, 0, SIDE, SIDE, SIDE, 0, 0, SIDE, 0x4000, 0x2600);
    line("error", glGetError());
    bind_frame(0x8D40, frame_of[1]);
    seen_pixels();

    line("depth", 0);
    glClear(GL_COLOR_BUFFER_BIT | 0x100);
    bind_frame(0x8CA8, frame_of[0]);
    bind_frame(0x8CA9, frame_of[1]);
    blit(0, 0, SIDE, SIDE, 0, 0, SIDE, SIDE, 0x100, 0x2600);
    line("error", glGetError());
    bind_frame(0x8D40, frame_of[1]);
    depths[0] = 0x11223344u;
    glReadPixels(3, 3, 1, 1, GL_DEPTH_COMPONENT, GL_FLOAT, depths);
    line("inside", depths[0]);
    glReadPixels(0, 15, 1, 1, GL_DEPTH_COMPONENT, GL_FLOAT, depths);
    line("outside", depths[0]);

    line("spread", 0);
    glClear(GL_COLOR_BUFFER_BIT | 0x100);
    triangle();
    bind_frame(0x8CA8, frame_of[1]);
    bind_frame(0x8CA9, frame_of[0]);
    blit(0, 0, SIDE, SIDE, 0, 0, SIDE, SIDE, 0x4000, 0x2600);
    line("error", glGetError());
    bind_frame(0x8CA8, frame_of[0]);
    bind_frame(0x8CA9, frame_of[2]);
    blit(0, 0, SIDE, SIDE, 0, 0, SIDE, SIDE, 0x4000, 0x2600);
    bind_frame(0x8CA8, frame_of[2]);
    bind_frame(0x8CA9, frame_of[1]);
    blit(0, 0, SIDE, SIDE, 0, 0, SIDE, SIDE, 0x4000, 0x2600);
    bind_frame(0x8D40, frame_of[1]);
    seen_pixels();

    line("copy", 0);
    bind_frame(0x8D40, frame_of[0]);
    glGenTextures(1, texture);
    glBindTexture(0x0DE1, texture[0]);
    glCopyTexImage2D(0x0DE1, 0, GL_RGBA, 0, 0, SIDE, SIDE, 0);
    line("texture error", glGetError());
    glRasterPos2f(-1.0f, -1.0f);
    glCopyPixels(0, 0, 4, 4, 0x1800);
    line("pixels error", glGetError());
    depths[0] = 0x11223344u;
    glReadPixels(3, 3, 1, 1, GL_DEPTH_COMPONENT, GL_FLOAT, depths);
    line("depth read error", glGetError());
}

void entry(void) {
    msaa_start();
    coverage = (void(WINAPI *)(float, unsigned char))wglGetProcAddress("glSampleCoverage");
    line("glSampleCoverage", coverage != NULL);
    counts();
    target(0, 4);
    target(1, 0);
    shown("wide", wide);
    shown("thin", thin);
    shown("rounded", rounded);
    shown("single", single);
    shown("covered", covered);
    shown("alphaed", alphaed);
    shown("outlined", outlined);
    shown("stippled", stippled);
    shown("cleared", cleared);
    moves();
    msaa_end("gl2msaa2: exit\r\n");
    ExitProcess(42);
}
