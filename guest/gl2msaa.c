/*
 * 複数の標本のレンダーバッファーの状態、誤り、描いて解いた画素を確かめる。Windows の互換パックで測る。
 */
#include "glmsaa.h"

static void asked(const char *name, DWORD which) {
    static int held[4];
    held[0] = -1;
    glGetIntegerv(which, held);
    value(name, (DWORD)held[0]);
    line("error", glGetError());
}

static void scene(void) {
    glClear(GL_COLOR_BUFFER_BIT | 0x100);
    glBegin(4);
    glColor3f(1.0f, 1.0f, 1.0f);
    corner(0.5f, 0.75f, 0.0f);
    corner(9.25f, 2.5f, 0.0f);
    corner(3.0f, 7.5f, 0.0f);
    glColor3f(1.0f, 0.0f, 0.0f);
    corner(8.0f, 8.0f, 0.0f);
    glColor3f(0.0f, 1.0f, 0.0f);
    corner(16.0f, 9.5f, 0.0f);
    glColor3f(0.0f, 0.0f, 1.0f);
    corner(10.5f, 16.0f, 0.0f);
    glEnd();
    glEnable(0x0B71);
    glBegin(4);
    glColor3f(0.0f, 1.0f, 1.0f);
    corner(0.0f, 9.0f, -0.5f);
    corner(7.0f, 12.0f, 0.5f);
    corner(0.0f, 15.0f, -0.5f);
    glColor3f(1.0f, 1.0f, 0.0f);
    corner(0.0f, 9.0f, 0.5f);
    corner(7.0f, 12.0f, -0.5f);
    corner(0.0f, 15.0f, 0.5f);
    glEnd();
    glDisable(0x0B71);
    glBegin(1);
    glColor3f(1.0f, 0.0f, 1.0f);
    corner(9.5f, 0.5f, 0.0f);
    corner(15.5f, 6.25f, 0.0f);
    glEnd();
    glBegin(0);
    corner(12.25f, 2.75f, 0.0f);
    glEnd();
}

static const int COUNTS[] = {-1, 0, 1, 2, 3, 4, 5, 6, 8, 9, 16, 17, 1000};

static void queries(void) {
    int i;
    asked("max", 0x8D57);
    asked("default samples", 0x80A9);
    asked("default buffers", 0x80A8);
    for (i = 0; i < (int)(sizeof COUNTS / sizeof COUNTS[0]); i++) {
        line("count", (DWORD)COUNTS[i]);
        target(0, COUNTS[i]);
        asked("bound samples", 0x80A9);
        asked("bound buffers", 0x80A8);
    }
    /* 色と奥行きの標本が違う。 */
    target(0, 4);
    bind_buffer(0x8D41, depth_of[0]);
    store_many(0x8D41, 2, 0x81A6, SIDE, SIDE);
    line("mixed status", checked(0x8D40));
    store(0x8D41, 0x81A6, SIDE, SIDE);
    line("plain depth status", checked(0x8D40));
}

static void drawn(int samples) {
    line("drawn", (DWORD)samples);
    target(0, samples);
    target(1, 0);
    bind_frame(0x8D40, frame_of[0]);
    scene();
    line("error", glGetError());
    glReadPixels(0, 0, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, color_of + 2);
    line("read error", glGetError());
    bind_frame(0x8CA8, frame_of[0]);
    bind_frame(0x8CA9, frame_of[1]);
    blit(0, 0, SIDE, SIDE, 0, 0, SIDE, SIDE, 0x4000, 0x2600);
    line("resolve error", glGetError());
    bind_frame(0x8D40, frame_of[1]);
    seen_pixels();
}

static void blits(void) {
    static const int BOX[][8] = {
        {0, 0, 16, 16, 0, 0, 8, 8},   {0, 0, 8, 8, 0, 0, 8, 8},     {2, 3, 10, 11, 0, 0, 8, 8},
        {0, 0, 8, 8, 8, 8, 16, 16},   {0, 0, 8, 8, 8, 0, 0, 8},     {0, 0, 16, 16, 0, 0, 16, 16},
    };
    int i;
    target(0, 4);
    target(1, 0);
    for (i = 0; i < (int)(sizeof BOX / sizeof BOX[0]); i++) {
        line("box", (DWORD)i);
        bind_frame(0x8CA8, frame_of[0]);
        bind_frame(0x8CA9, frame_of[1]);
        blit(BOX[i][0], BOX[i][1], BOX[i][2], BOX[i][3], BOX[i][4], BOX[i][5], BOX[i][6], BOX[i][7], 0x4000, 0x2600);
        line("error", glGetError());
    }
    line("linear", 0);
    blit(0, 0, 16, 16, 0, 0, 16, 16, 0x4000, 0x2601);
    line("error", glGetError());
    blit(0, 0, 16, 16, 0, 0, 16, 16, 0x100, 0x2600);
    line("depth resolve error", glGetError());
    /* 一つの標本から複数の標本へ。 */
    bind_frame(0x8CA8, frame_of[1]);
    bind_frame(0x8CA9, frame_of[0]);
    blit(0, 0, 16, 16, 0, 0, 16, 16, 0x4000, 0x2600);
    line("spread error", glGetError());
}

void entry(void) {
    msaa_start();
    queries();
    drawn(0);
    drawn(2);
    drawn(4);
    drawn(8);
    drawn(16);
    blits();
    msaa_end("gl2msaa: exit\r\n");
    ExitProcess(42);
}
