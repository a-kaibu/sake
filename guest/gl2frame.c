/*
 * OpenGL のフレームバッファーオブジェクト (画面の外へ描く)。gl2buffer と同じく、Windows の互換パックで測る。仕様で
 * 決まる値 (状態の問い合わせ、誤り、0 と 255 だけの色) だけを書き出す。名前の番号は実装が決めるので書き出さない。
 */
#include "glbits.h"
#include "gl2frame.h"

static void pixel(const char *name, int x, int y) {
    DWORD seen = 0x12345678u;
    glReadPixels(x, y, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static void quad(float low, float high, float depth) {
    glBegin(7);
    glTexCoord2f(0.0f, 0.0f);
    glVertex3f(low, low, depth);
    glTexCoord2f(1.0f, 0.0f);
    glVertex3f(high, low, depth);
    glTexCoord2f(1.0f, 1.0f);
    glVertex3f(high, high, depth);
    glTexCoord2f(0.0f, 1.0f);
    glVertex3f(low, high, depth);
    glEnd();
}

static void corners(const char *name) {
    put(name);
    put("\r\n");
    pixel("at 0 0", 0, 0);
    pixel("at 3 3", 3, 3);
    pixel("at 4 4", 4, 4);
    pixel("at 7 7", 7, 7);
}

static void names(DWORD *frames) {
    integer("frame binding", FRAMEBUFFER_BINDING);
    integer("renderbuffer binding", RENDERBUFFER_BINDING);
    status("window");
    frames[0] = frames[1] = 0;
    gen_frames(2, frames);
    value("made", frames[0] != 0 && frames[1] != 0 && frames[0] != frames[1]);
    value("is before bind", is_frame(frames[0]));
    bind_frame(FRAMEBUFFER, frames[0]);
    value("bind", 0);
    value("is after bind", is_frame(frames[0]));
    integer_is("binding is first", FRAMEBUFFER_BINDING, frames[0]);
    status("empty");
    attached("empty type", COLOR0, OBJECT_TYPE);
    attached("empty name", COLOR0, OBJECT_NAME);
}

static void textured(DWORD texture) {
    static DWORD texels[64];
    int i;
    glBindTexture(0x0DE1, texture);
    glTexParameteri(0x0DE1, 0x2801, 0x2600);
    glTexParameteri(0x0DE1, 0x2800, 0x2600);
    attach_texture(FRAMEBUFFER, COLOR0, 0x0DE1, texture, 0);
    value("attach", 0);
    status("no image");
    glTexImage2D(0x0DE1, 0, GL_RGBA, 8, 8, 0, GL_RGBA, GL_UNSIGNED_BYTE, 0);
    status("image");
    attached("type", COLOR0, OBJECT_TYPE);
    int held = 0;
    attachment_of(FRAMEBUFFER, COLOR0, OBJECT_NAME, &held);
    value("name is the texture", (DWORD)held == texture);
    attached("level", COLOR0, TEXTURE_LEVEL);
    glViewport(0, 0, 8, 8);
    glClearColor(0.0f, 0.0f, 1.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glBindTexture(0x0DE1, 0);
    glColor4f(1.0f, 0.0f, 0.0f, 1.0f);
    quad(-1.0f, 0.0f, 0.0f);
    corners("drawn into the texture");
    glBindTexture(0x0DE1, texture);
    for (i = 0; i < 64; i++) {
        texels[i] = 0;
    }
    glGetTexImage(0x0DE1, 0, GL_RGBA, GL_UNSIGNED_BYTE, texels);
    value("texel 0 0", texels[0]);
    value("texel 7 7", texels[63]);
}

static void window_again(DWORD texture) {
    bind_frame(FRAMEBUFFER, 0);
    value("back to window", 0);
    glViewport(0, 0, 8, 8);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glEnable(0x0DE1);
    glBindTexture(0x0DE1, texture);
    glColor4f(1.0f, 1.0f, 1.0f, 1.0f);
    quad(-1.0f, 1.0f, 0.0f);
    corners("texture on the window");
    glDisable(0x0DE1);
}

static void depth(DWORD frame, DWORD renderbuffer) {
    bind_frame(FRAMEBUFFER, frame);
    value("is before bind", is_renderbuffer(renderbuffer));
    bind_renderbuffer(RENDERBUFFER, renderbuffer);
    value("is after bind", is_renderbuffer(renderbuffer));
    kept("width before", WIDTH);
    storage(RENDERBUFFER, DEPTH_COMPONENT24, 8, 8);
    value("storage", 0);
    kept("width", WIDTH);
    kept("height", HEIGHT);
    kept("format", INTERNAL_FORMAT);
    int bits = 0;
    renderbuffer_of(RENDERBUFFER, DEPTH_SIZE, &bits);
    value("depth bits at least 24", bits >= 24);
    attach_renderbuffer(FRAMEBUFFER, DEPTH_ATTACHMENT, RENDERBUFFER, renderbuffer);
    status("with depth");
    attached("depth type", DEPTH_ATTACHMENT, OBJECT_TYPE);
    glBindTexture(0x0DE1, 0);
    glEnable(0x0B71);
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);
    glColor4f(1.0f, 0.0f, 0.0f, 1.0f);
    quad(-1.0f, 0.0f, -0.5f);
    glColor4f(0.0f, 1.0f, 0.0f, 1.0f);
    quad(-1.0f, 1.0f, 0.5f);
    corners("depth tested");
    glDisable(0x0B71);
}

static void colored(DWORD frame, DWORD renderbuffer) {
    bind_frame(FRAMEBUFFER, frame);
    bind_renderbuffer(RENDERBUFFER, renderbuffer);
    storage(RENDERBUFFER, RGBA8, 8, 8);
    kept("color format", INTERNAL_FORMAT);
    status("empty second");
    attach_renderbuffer(FRAMEBUFFER, COLOR0, RENDERBUFFER, renderbuffer);
    status("color renderbuffer");
    attached("color type", COLOR0, OBJECT_TYPE);
    glClearColor(0.0f, 1.0f, 1.0f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    corners("cleared renderbuffer");
}

static void buffers(DWORD renderbuffer) {
    DWORD frame = 0;
    gen_frames(1, &frame);
    integer("window draw buffer", 0x0C01);
    bind_frame(FRAMEBUFFER, frame);
    integer("draw buffer", 0x0C01);
    integer("read buffer", 0x0C02);
    bind_renderbuffer(RENDERBUFFER, renderbuffer);
    storage(RENDERBUFFER, DEPTH_COMPONENT24, 8, 8);
    attach_renderbuffer(FRAMEBUFFER, DEPTH_ATTACHMENT, RENDERBUFFER, renderbuffer);
    status("depth only");
    glDrawBuffer(0x0405);
    value("draw back on a frame", 0);
    glDrawBuffer(0x0404);
    value("draw front on a frame", 0);
    glDrawBuffer(0);
    value("draw none", 0);
    glReadBuffer(0);
    value("read none", 0);
    status("depth only without colors");
    integer("draw buffer", 0x0C01);
    bind_frame(FRAMEBUFFER, 0);
    integer("window draw buffer", 0x0C01);
    glDrawBuffer(COLOR0);
    value("draw attachment on the window", 0);
    bind_frame(FRAMEBUFFER, frame);
    integer("kept draw buffer", 0x0C01);
    glDrawBuffer(COLOR0);
    value("draw attachment", 0);
    status("draws a missing attachment");
    bind_frame(FRAMEBUFFER, 0);
    delete_frames(1, &frame);
}

static void errors(DWORD texture) {
    DWORD frame = 0;
    DWORD renderbuffer = 0;
    bind_frame(0x1234, 0);
    value("bind bad target", 0);
    bind_renderbuffer(0x1234, 0);
    value("bind renderbuffer bad target", 0);
    bind_frame(FRAMEBUFFER, 0);
    attach_texture(FRAMEBUFFER, COLOR0, 0x0DE1, texture, 0);
    value("attach to window", 0);
    attach_renderbuffer(FRAMEBUFFER, COLOR0, RENDERBUFFER, 0);
    value("detach from window", 0);
    value("status bad target", check(0x1234));
    gen_frames(1, &frame);
    bind_frame(FRAMEBUFFER, frame);
    attach_texture(FRAMEBUFFER, 0x1234, 0x0DE1, texture, 0);
    value("attach bad point", 0);
    attach_texture(FRAMEBUFFER, COLOR0, 0x0DE1, 0x7777, 0);
    value("attach no texture", 0);
    attach_texture(FRAMEBUFFER, COLOR0, 0x0DE1, texture, -1);
    value("attach bad level", 0);
    attach_renderbuffer(FRAMEBUFFER, COLOR0, RENDERBUFFER, 0x7777);
    value("attach no renderbuffer", 0);
    glClear(GL_COLOR_BUFFER_BIT);
    value("clear incomplete", 0);
    pixel("read incomplete", 0, 0);
    glBegin(7);
    glEnd();
    value("begin incomplete", 0);
    gen_renderbuffers(1, &renderbuffer);
    bind_renderbuffer(RENDERBUFFER, renderbuffer);
    storage(RENDERBUFFER, RGBA8, -1, 8);
    value("storage negative", 0);
    storage(RENDERBUFFER, 0x1234, 8, 8);
    value("storage bad format", 0);
    bind_renderbuffer(RENDERBUFFER, 0);
    kept("query without renderbuffer", WIDTH);
    bind_frame(FRAMEBUFFER, 0x5555);
    value("bind unmade frame", 0);
    integer_is("binding is unmade", FRAMEBUFFER_BINDING, 0x5555);
    bind_renderbuffer(RENDERBUFFER, 0x5555);
    value("bind unmade renderbuffer", 0);
    bind_frame(FRAMEBUFFER, 0);
    bind_renderbuffer(RENDERBUFFER, 0);
    delete_frames(1, &frame);
    delete_renderbuffers(1, &renderbuffer);
    value("delete spare", 0);
}

static void deletions(const DWORD *frames, const DWORD *renderbuffers, DWORD texture) {
    bind_frame(FRAMEBUFFER, frames[0]);
    attach_texture(FRAMEBUFFER, COLOR0, 0x0DE1, texture, 0);
    attach_renderbuffer(FRAMEBUFFER, DEPTH_ATTACHMENT, RENDERBUFFER, 0);
    status("texture again");
    glDeleteTextures(1, &texture);
    value("delete texture", 0);
    attached("type after", COLOR0, OBJECT_TYPE);
    status("after texture");
    bind_frame(FRAMEBUFFER, frames[1]);
    bind_renderbuffer(RENDERBUFFER, renderbuffers[1]);
    delete_renderbuffers(1, &renderbuffers[1]);
    value("delete renderbuffer", 0);
    integer("renderbuffer binding", RENDERBUFFER_BINDING);
    value("is after delete", is_renderbuffer(renderbuffers[1]));
    attached("type after", COLOR0, OBJECT_TYPE);
    status("after renderbuffer");
    delete_frames(1, &frames[1]);
    value("delete frame", 0);
    integer("frame binding", FRAMEBUFFER_BINDING);
    value("is after delete", is_frame(frames[1]));
    delete_frames(-1, frames);
    value("delete negative", 0);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD frames[2];
    DWORD renderbuffers[2];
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
    line("format", SetPixelFormat(dc, ChoosePixelFormat(dc, &want), &want));
    line("current", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    if (find()) {
        glDisable(GL_DITHER);
        names(frames);
        glGenTextures(1, &texture);
        textured(texture);
        window_again(texture);
        gen_renderbuffers(2, renderbuffers);
        value("made", renderbuffers[0] != 0 && renderbuffers[1] != 0 && renderbuffers[0] != renderbuffers[1]);
        depth(frames[0], renderbuffers[0]);
        colored(frames[1], renderbuffers[1]);
        buffers(renderbuffers[0]);
        errors(texture);
        deletions(frames, renderbuffers, texture);
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2frame: exit\r\n");
    ExitProcess(42);
}
