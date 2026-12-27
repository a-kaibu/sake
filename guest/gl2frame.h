/* フレームバッファーオブジェクトの定数、拡張の関数の番地、状態を書き出す共通の部分。 */
#ifndef SAKE_GUEST_GL2FRAME_H
#define SAKE_GUEST_GL2FRAME_H

IMPORT void *WINAPI wglGetProcAddress(const char *name);

#define FRAMEBUFFER 0x8D40u
#define RENDERBUFFER 0x8D41u
#define FRAMEBUFFER_BINDING 0x8CA6u
#define RENDERBUFFER_BINDING 0x8CA7u
#define COLOR0 0x8CE0u
#define DEPTH_ATTACHMENT 0x8D00u
#define OBJECT_TYPE 0x8CD0u
#define OBJECT_NAME 0x8CD1u
#define TEXTURE_LEVEL 0x8CD2u
#define WIDTH 0x8D42u
#define HEIGHT 0x8D43u
#define INTERNAL_FORMAT 0x8D44u
#define DEPTH_SIZE 0x8D54u
#define DEPTH_COMPONENT24 0x81A6u
#define RGBA8 0x8058u

typedef void(WINAPI *Gen)(int count, DWORD *names);
typedef void(WINAPI *Delete)(int count, const DWORD *names);
typedef void(WINAPI *Bind)(DWORD target, DWORD name);
typedef BYTE(WINAPI *Is)(DWORD name);
typedef void(WINAPI *Storage)(DWORD target, DWORD format, int width, int height);
typedef void(WINAPI *Ask)(DWORD target, DWORD which, int *out);
typedef DWORD(WINAPI *Check)(DWORD target);
typedef void(WINAPI *Texture)(DWORD target, DWORD point, DWORD kind, DWORD name, int level);
typedef void(WINAPI *Attach)(DWORD target, DWORD point, DWORD kind, DWORD name);
typedef void(WINAPI *AskAt)(DWORD target, DWORD point, DWORD which, int *out);

static Gen gen_frames;
static Delete delete_frames;
static Bind bind_frame;
static Is is_frame;
static Gen gen_renderbuffers;
static Delete delete_renderbuffers;
static Bind bind_renderbuffer;
static Is is_renderbuffer;
static Storage storage;
static Ask renderbuffer_of;
static Check check;
static Texture attach_texture;
static Attach attach_renderbuffer;
static AskAt attachment_of;

/* 全ての関数 (中核と EXT) の番地があるかを書き出し、中核のものを取る。全てあれば 1。 */
static inline int find(void) {
    gen_frames = (Gen)wglGetProcAddress("glGenFramebuffers");
    line("glGenFramebuffers", gen_frames != NULL);
    line("glGenFramebuffersEXT", wglGetProcAddress("glGenFramebuffersEXT") != NULL);
    delete_frames = (Delete)wglGetProcAddress("glDeleteFramebuffers");
    line("glDeleteFramebuffers", delete_frames != NULL);
    line("glDeleteFramebuffersEXT", wglGetProcAddress("glDeleteFramebuffersEXT") != NULL);
    bind_frame = (Bind)wglGetProcAddress("glBindFramebuffer");
    line("glBindFramebuffer", bind_frame != NULL);
    line("glBindFramebufferEXT", wglGetProcAddress("glBindFramebufferEXT") != NULL);
    is_frame = (Is)wglGetProcAddress("glIsFramebuffer");
    line("glIsFramebuffer", is_frame != NULL);
    line("glIsFramebufferEXT", wglGetProcAddress("glIsFramebufferEXT") != NULL);
    gen_renderbuffers = (Gen)wglGetProcAddress("glGenRenderbuffers");
    line("glGenRenderbuffers", gen_renderbuffers != NULL);
    line("glGenRenderbuffersEXT", wglGetProcAddress("glGenRenderbuffersEXT") != NULL);
    delete_renderbuffers = (Delete)wglGetProcAddress("glDeleteRenderbuffers");
    line("glDeleteRenderbuffers", delete_renderbuffers != NULL);
    line("glDeleteRenderbuffersEXT", wglGetProcAddress("glDeleteRenderbuffersEXT") != NULL);
    bind_renderbuffer = (Bind)wglGetProcAddress("glBindRenderbuffer");
    line("glBindRenderbuffer", bind_renderbuffer != NULL);
    line("glBindRenderbufferEXT", wglGetProcAddress("glBindRenderbufferEXT") != NULL);
    is_renderbuffer = (Is)wglGetProcAddress("glIsRenderbuffer");
    line("glIsRenderbuffer", is_renderbuffer != NULL);
    line("glIsRenderbufferEXT", wglGetProcAddress("glIsRenderbufferEXT") != NULL);
    storage = (Storage)wglGetProcAddress("glRenderbufferStorage");
    line("glRenderbufferStorage", storage != NULL);
    line("glRenderbufferStorageEXT", wglGetProcAddress("glRenderbufferStorageEXT") != NULL);
    renderbuffer_of = (Ask)wglGetProcAddress("glGetRenderbufferParameteriv");
    line("glGetRenderbufferParameteriv", renderbuffer_of != NULL);
    line("glGetRenderbufferParameterivEXT", wglGetProcAddress("glGetRenderbufferParameterivEXT") != NULL);
    check = (Check)wglGetProcAddress("glCheckFramebufferStatus");
    line("glCheckFramebufferStatus", check != NULL);
    line("glCheckFramebufferStatusEXT", wglGetProcAddress("glCheckFramebufferStatusEXT") != NULL);
    attach_texture = (Texture)wglGetProcAddress("glFramebufferTexture2D");
    line("glFramebufferTexture2D", attach_texture != NULL);
    line("glFramebufferTexture2DEXT", wglGetProcAddress("glFramebufferTexture2DEXT") != NULL);
    attach_renderbuffer = (Attach)wglGetProcAddress("glFramebufferRenderbuffer");
    line("glFramebufferRenderbuffer", attach_renderbuffer != NULL);
    line("glFramebufferRenderbufferEXT", wglGetProcAddress("glFramebufferRenderbufferEXT") != NULL);
    attachment_of = (AskAt)wglGetProcAddress("glGetFramebufferAttachmentParameteriv");
    line("glGetFramebufferAttachmentParameteriv", attachment_of != NULL);
    line("glGetFramebufferAttachmentParameterivEXT", wglGetProcAddress("glGetFramebufferAttachmentParameterivEXT") != NULL);
    return gen_frames != NULL && delete_frames != NULL && bind_frame != NULL && is_frame != NULL && gen_renderbuffers != NULL && delete_renderbuffers != NULL && bind_renderbuffer != NULL && is_renderbuffer != NULL && storage != NULL && renderbuffer_of != NULL && check != NULL && attach_texture != NULL && attach_renderbuffer != NULL && attachment_of != NULL;
}

static inline void value(const char *name, DWORD got) {
    line(name, got);
    line("error", glGetError());
}

static inline void integer(const char *name, DWORD which) {
    int held = -1;
    glGetIntegerv(which, &held);
    value(name, (DWORD)held);
}

static inline void attached(const char *name, DWORD point, DWORD which) {
    int held = -1;
    attachment_of(FRAMEBUFFER, point, which, &held);
    value(name, (DWORD)held);
}

static inline void kept(const char *name, DWORD which) {
    int held = -1;
    renderbuffer_of(RENDERBUFFER, which, &held);
    value(name, (DWORD)held);
}

static inline void status(const char *name) {
    value(name, check(FRAMEBUFFER));
}

static inline void integer_is(const char *name, DWORD which, DWORD wanted) {
    int held = -1;
    glGetIntegerv(which, &held);
    value(name, (DWORD)held == wanted);
}

#endif
