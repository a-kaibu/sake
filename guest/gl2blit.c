/*
 * OpenGL の読むフレームバッファーと描くフレームバッファーの区別と、glBlitFramebuffer。gl2frame と同じく、Windows の互換パックで
 * 測る。仕様で決まる値 (結び先、誤り、0 と 255 だけの色) だけを書き出す。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2frame.h"
#include "gl2blit.h"

static void bindings(DWORD first, DWORD second) {
    scene("bindings");
    bind_frame(DRAW_FRAMEBUFFER, first);
    value("bind draw", 0);
    integer_is("draw is first", FRAMEBUFFER_BINDING, first);
    integer("read", READ_BINDING);
    bind_frame(READ_FRAMEBUFFER, second);
    value("bind read", 0);
    integer_is("draw is first", FRAMEBUFFER_BINDING, first);
    integer_is("read is second", READ_BINDING, second);
    bind_frame(FRAMEBUFFER, second);
    integer_is("draw is second", FRAMEBUFFER_BINDING, second);
    integer_is("read is second", READ_BINDING, second);
    bind_frame(FRAMEBUFFER, 0);
    integer("draw", FRAMEBUFFER_BINDING);
    integer("read", READ_BINDING);
}

static void separate(DWORD first, DWORD second, DWORD empty) {
    int held = -1;
    scene("separate");
    cleared(first, 1.0f, 0.0f, 0.0f);
    cleared(second, 0.0f, 0.0f, 1.0f);
    both(first, second);
    pixel("read second", 0, 0);
    glClearColor(0.0f, 1.0f, 0.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    pixel("second after clear", 0, 0);
    bind_frame(READ_FRAMEBUFFER, first);
    pixel("first after clear", 0, 0);

    both(first, empty);
    value("draw status", check(DRAW_FRAMEBUFFER));
    value("read status", check(READ_FRAMEBUFFER));
    value("status", check(FRAMEBUFFER));
    glClear(GL_COLOR_BUFFER_BIT);
    value("clear with read incomplete", 0);
    pixel("read incomplete", 0, 0);
    both(empty, first);
    value("draw status", check(DRAW_FRAMEBUFFER));
    value("read status", check(READ_FRAMEBUFFER));
    value("status", check(FRAMEBUFFER));
    glClear(GL_COLOR_BUFFER_BIT);
    value("clear with draw incomplete", 0);
    pixel("read with draw incomplete", 0, 0);

    both(first, second);
    attachment_of(DRAW_FRAMEBUFFER, DEPTH_ATTACHMENT, OBJECT_TYPE, &held);
    value("draw depth type", (DWORD)held);
    attachment_of(READ_FRAMEBUFFER, COLOR0, OBJECT_TYPE, &held);
    value("read color type", (DWORD)held);
    glDrawBuffer(0);
    value("draw none", 0);
    integer("draw buffer", 0x0C01);
    integer("read buffer", 0x0C02);
    bind_frame(FRAMEBUFFER, second);
    integer("second draw buffer", 0x0C01);
    bind_frame(FRAMEBUFFER, first);
    integer("first draw buffer", 0x0C01);
    glDrawBuffer(COLOR0);
    both(second, first);
    glReadBuffer(0);
    value("read none", 0);
    integer("read buffer", 0x0C02);
    pixel("read without buffer", 0, 0);
    bind_frame(FRAMEBUFFER, second);
    integer("second read buffer", 0x0C02);
    bind_frame(FRAMEBUFFER, first);
    integer("first read buffer", 0x0C02);
    glReadBuffer(COLOR0);
    bind_frame(FRAMEBUFFER, 0);
    bind_frame(DRAW_FRAMEBUFFER, 0);
    attach_renderbuffer(DRAW_FRAMEBUFFER, COLOR0, RENDERBUFFER, 0);
    value("detach from window", 0);
}

static void copy(int x0, int y0, int x1, int y1, int left, int bottom, int right, int top, DWORD mask, DWORD filter) {
    blit(x0, y0, x1, y1, left, bottom, right, top, mask, filter);
    value("blit", 0);
}

static void blits(DWORD first, DWORD second) {
    scene("blits");
    quadrant(first);
    cleared(second, 0.0f, 0.0f, 1.0f);
    both(second, first);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    corners(second, "whole");
    both(second, first);
    copy(0, 0, 8, 8, 8, 0, 0, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    corners(second, "mirrored across");
    both(second, first);
    copy(8, 8, 0, 0, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    corners(second, "turned around");
    both(second, first);
    copy(0, 0, 4, 4, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    corners(second, "enlarged");
    cleared(second, 0.0f, 0.0f, 1.0f);
    both(second, first);
    copy(0, 0, 8, 8, 4, 4, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    corners(second, "shrunk");
    cleared(second, 0.0f, 0.0f, 1.0f);
    both(second, first);
    copy(0, 0, 8, 8, 4, 4, 12, 12, GL_COLOR_BUFFER_BIT, NEAREST);
    corners(second, "past the edge");
    cleared(second, 0.0f, 0.0f, 1.0f);
    both(second, first);
    copy(0, 0, 4, 4, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, LINEAR);
    bind_frame(READ_FRAMEBUFFER, second);
    pixel("linear inside", 0, 0);
    cleared(second, 0.0f, 0.0f, 1.0f);
    both(second, first);
    glEnable(GL_SCISSOR_TEST);
    glScissor(0, 0, 2, 2);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    glDisable(GL_SCISSOR_TEST);
    bind_frame(READ_FRAMEBUFFER, second);
    pixel("inside scissor", 1, 1);
    pixel("outside scissor", 3, 3);
    cleared(second, 0.0f, 0.0f, 1.0f);
    both(second, first);
    glColorMask(0, 0, 0, 0);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    glColorMask(1, 1, 1, 1);
    bind_frame(READ_FRAMEBUFFER, second);
    pixel("with color mask", 0, 0);
}

static void depths(DWORD first, DWORD second, DWORD colors) {
    scene("depth");
    quadrant(first);
    cleared(second, 0.0f, 0.0f, 0.0f);
    both(second, first);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_DEPTH_BUFFER_BIT, NEAREST);
    bind_frame(FRAMEBUFFER, second);
    glEnable(0x0B71);
    glColor4f(0.0f, 1.0f, 0.0f, 1.0f);
    quad(-1.0f, 1.0f, 0.0f);
    glDisable(0x0B71);
    corners(second, "drawn behind the copied depth");
    cleared(colors, 1.0f, 1.0f, 1.0f);
    both(second, colors);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT | GL_STENCIL_BUFFER_BIT, NEAREST);
    corners(second, "from colors only");
}

static void errors(DWORD first, DWORD second, DWORD empty) {
    scene("errors");
    both(second, first);
    copy(0, 0, 8, 8, 0, 0, 8, 8, 1u, NEAREST);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_ACCUM_BUFFER_BIT, NEAREST);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, 0x1234u);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_DEPTH_BUFFER_BIT, LINEAR);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT | GL_STENCIL_BUFFER_BIT, LINEAR);
    copy(0, 0, 8, 8, 0, 0, 8, 8, 0u, NEAREST);
    copy(0, 0, 0, 0, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    copy(0, 0, 8, 8, 0, 0, 0, 0, GL_COLOR_BUFFER_BIT, NEAREST);
    both(empty, first);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    both(second, empty);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    both(second, first);
    glBegin(7);
    blit(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    glEnd();
    value("blit inside begin", 0);
}

static void windows(DWORD first, DWORD second, DWORD texture) {
    static DWORD texels[64];
    scene("window");
    quadrant(first);
    cleared(0, 0.0f, 0.0f, 0.0f);
    both(0, first);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    corners(0, "frame to window");
    cleared(second, 0.0f, 0.0f, 1.0f);
    both(second, 0);
    copy(0, 0, 8, 8, 0, 0, 8, 8, GL_COLOR_BUFFER_BIT, NEAREST);
    corners(second, "window to frame");

    cleared(second, 0.0f, 0.0f, 1.0f);
    both(second, first);
    glRasterPos2f(-1.0f, -1.0f);
    glCopyPixels(0, 0, 8, 8, 0x1800u);
    value("copy pixels", 0);
    corners(second, "copied pixels");

    bind_frame(READ_FRAMEBUFFER, first);
    glBindTexture(0x0DE1, texture);
    glTexImage2D(0x0DE1, 0, GL_RGBA, 8, 8, 0, GL_RGBA, GL_UNSIGNED_BYTE, 0);
    glCopyTexSubImage2D(0x0DE1, 0, 0, 0, 0, 0, 8, 8);
    value("copy into texture", 0);
    glGetTexImage(0x0DE1, 0, GL_RGBA, GL_UNSIGNED_BYTE, texels);
    value("texel 0 0", texels[0] & 0x00FFFFFFu);
    value("texel 7 7", texels[63] & 0x00FFFFFFu);
}

static void deletions(DWORD first, DWORD second) {
    scene("deletions");
    both(first, second);
    delete_frames(1, &second);
    value("delete read", 0);
    integer_is("draw is first", FRAMEBUFFER_BINDING, first);
    integer("read", READ_BINDING);
    both(first, first);
    delete_frames(1, &first);
    value("delete both", 0);
    integer("draw", FRAMEBUFFER_BINDING);
    integer("read", READ_BINDING);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD first;
    DWORD second;
    DWORD colors;
    DWORD empty;
    DWORD texture = 0;
    int i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    gl_class("gl2", 0x20u);
    window = gl_window("gl2");
    dc = GetDC(window);
    for (i = 0; i < (int)sizeof want; i++) {
        ((volatile BYTE *)&want)[i] = 0;
    }
    want.size = sizeof want;
    want.version = 1;
    want.flags = PFD_SUPPORT_OPENGL | PFD_DRAW_TO_WINDOW | PFD_DOUBLEBUFFER;
    want.color_bits = 32;
    want.depth_bits = 24;
    line("format", SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    blit = (Blit)wglGetProcAddress("glBlitFramebuffer");
    line("glBlitFramebuffer", blit != NULL);
    line("glBlitFramebufferEXT", wglGetProcAddress("glBlitFramebufferEXT") != NULL);
    if (find() && blit != NULL) {
        glDisable(GL_DITHER);
        glViewport(0, 0, 8, 8);
        glGenTextures(1, &texture);
        first = made(1, 1);
        second = made(1, 1);
        colors = made(1, 0);
        empty = made(0, 0);
        bindings(first, second);
        separate(first, second, empty);
        blits(first, second);
        depths(first, second, colors);
        errors(first, second, empty);
        windows(first, second, texture);
        deletions(first, second);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2blit: exit\r\n");
    ExitProcess(42);
}
