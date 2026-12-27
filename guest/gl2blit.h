/* gl2blit の定数と、場面を作って画素を書き出す部分。gl2frame.h の後に取り込む。 */
#ifndef SAKE_GUEST_GL2BLIT_H
#define SAKE_GUEST_GL2BLIT_H

#define READ_FRAMEBUFFER 0x8CA8u
#define DRAW_FRAMEBUFFER 0x8CA9u
#define READ_BINDING 0x8CAAu
#define NEAREST 0x2600u
#define LINEAR 0x2601u

typedef void(WINAPI *Blit)(int x0, int y0, int x1, int y1, int left, int bottom, int right, int top, DWORD mask, DWORD filter);
static Blit blit;

static void pixel(const char *name, int x, int y) {
    DWORD seen = 0x12345678u;
    glReadPixels(x, y, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static void quad(float low, float high, float depth) {
    glBegin(7);
    glVertex3f(low, low, depth);
    glVertex3f(high, low, depth);
    glVertex3f(high, high, depth);
    glVertex3f(low, high, depth);
    glEnd();
}

static void both(DWORD draw, DWORD read) {
    bind_frame(DRAW_FRAMEBUFFER, draw);
    bind_frame(READ_FRAMEBUFFER, read);
}

static void scene(const char *name) {
    put(name);
    put("\r\n");
}

static void corners(DWORD frame, const char *name) {
    bind_frame(READ_FRAMEBUFFER, frame);
    scene(name);
    pixel("at 0 0", 0, 0);
    pixel("at 3 3", 3, 3);
    pixel("at 4 4", 4, 4);
    pixel("at 7 0", 7, 0);
    pixel("at 7 7", 7, 7);
}

static void cleared(DWORD frame, float red, float green, float blue) {
    bind_frame(FRAMEBUFFER, frame);
    glClearColor(red, green, blue, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
}

/* 左下の四半分だけ赤く、手前の深さにする。 */
static void quadrant(DWORD frame) {
    cleared(frame, 0.0f, 0.0f, 0.0f);
    glEnable(0x0B71);
    glColor4f(1.0f, 0.0f, 0.0f, 1.0f);
    quad(-1.0f, 0.0f, -0.5f);
    glDisable(0x0B71);
}

static DWORD made(int color, int depth) {
    DWORD frame = 0;
    DWORD held[2] = {0, 0};
    gen_frames(1, &frame);
    bind_frame(FRAMEBUFFER, frame);
    gen_renderbuffers(2, held);
    if (color) {
        bind_renderbuffer(RENDERBUFFER, held[0]);
        storage(RENDERBUFFER, RGBA8, 8, 8);
        attach_renderbuffer(FRAMEBUFFER, COLOR0, RENDERBUFFER, held[0]);
    }
    if (depth) {
        bind_renderbuffer(RENDERBUFFER, held[1]);
        storage(RENDERBUFFER, DEPTH_COMPONENT24, 8, 8);
        attach_renderbuffer(FRAMEBUFFER, DEPTH_ATTACHMENT, RENDERBUFFER, held[1]);
    }
    bind_frame(FRAMEBUFFER, 0);
    return frame;
}

#endif
