/*
 * バッファ・フレームバッファ・混ぜ方・色の表の関数 (コアと ARB と EXT の名前)。x64 では GLintptr と GLsizeiptr と番地が 8 バイトで渡る。
 */
#include "glcallsetup.h"

typedef void(WINAPI *Names)(int count, DWORD *names);
typedef void(WINAPI *Freed)(int count, const DWORD *names);
typedef void(WINAPI *Bind)(DWORD target, DWORD name);
typedef BYTE(WINAPI *Is)(DWORD name);
typedef void(WINAPI *Data)(DWORD target, SIZE_T size, const void *data, DWORD usage);
typedef void(WINAPI *Part)(DWORD target, SIZE_T at, SIZE_T size, void *data);
typedef void(WINAPI *Held)(DWORD target, DWORD which, int *out);
typedef void(WINAPI *Where)(DWORD target, DWORD which, void **out);
typedef void *(WINAPI *Map)(DWORD target, DWORD access);
typedef BYTE(WINAPI *Unmap)(DWORD target);
typedef void(WINAPI *Texture2d)(DWORD target, DWORD attach, DWORD kind, DWORD texture, int level);
typedef void(WINAPI *Texture)(DWORD target, DWORD attach, DWORD texture, int level);
typedef void(WINAPI *Attach)(DWORD target, DWORD attach, DWORD kind, DWORD buffer);
typedef void(WINAPI *Attachment)(DWORD target, DWORD attach, DWORD which, int *out);
typedef DWORD(WINAPI *Status)(DWORD target);
typedef void(WINAPI *Blit)(int x0, int y0, int x1, int y1, int u0, int v0, int u1, int v1, DWORD mask, DWORD filter);
typedef void(WINAPI *Storage)(DWORD target, DWORD format, int width, int height);
typedef void(WINAPI *Samples)(DWORD target, int samples, DWORD format, int width, int height);
typedef void(WINAPI *One)(DWORD name);
typedef void(WINAPI *Two)(DWORD a, DWORD b);
typedef void(WINAPI *Four)(DWORD a, DWORD b, DWORD c, DWORD d);
typedef void(WINAPI *Color)(float r, float g, float b, float a);
typedef void(WINAPI *Range)(DWORD mode, DWORD start, DWORD end, int count, DWORD type, const void *indices);
typedef void(WINAPI *Rect)(int x, int y, int width, int height);
typedef void(WINAPI *Table)(DWORD target, DWORD internal, int width, DWORD format, DWORD type, const void *data);
typedef void(WINAPI *Entries)(DWORD target, int start, int count, DWORD format, DWORD type, const void *data);
typedef void(WINAPI *Back)(DWORD target, DWORD format, DWORD type, void *data);
typedef void(WINAPI *Singles)(DWORD target, DWORD which, float *out);

static int written[8];

static void shown(const char *name) {
    int i;
    ints(name, written, 8);
    for (i = 0; i < 8; i++) {
        written[i] = 0;
    }
}

static void buffers(void) {
    static const DWORD data[4] = {0x11223344u, 0x55667788u, 0x99AABBCCu, 0xDDEEFF00u};
    static const DWORD part = 0x0BADF00Du;
    DWORD names[2] = {0, 0};
    WITH(Names, glGenBuffers) glGenBuffers(2, names);
    WITH(Bind, glBindBuffer) glBindBuffer(0x8892, names[0]);
    WITH(Is, glIsBuffer) written[0] = glIsBuffer(names[0]);
    WITH(Data, glBufferData) glBufferData(0x8892, sizeof data, data, 0x88E4);
    WITH(Part, glBufferSubData) glBufferSubData(0x8892, 4, 4, (void *)&part);
    WITH(Part, glGetBufferSubData) glGetBufferSubData(0x8892, 4, 8, written);
    WITH(Held, glGetBufferParameteriv) glGetBufferParameteriv(0x8892, 0x8764, written);
    WITH(Map, glMapBuffer) {
        const DWORD *at = glMapBuffer(0x8892, 0x88B8);
        written[0] = at == NULL ? 0 : (int)at[1];
    }
    WITH(Where, glGetBufferPointerv) {
        void *at = NULL;
        glGetBufferPointerv(0x8892, 0x88BD, &at);
        written[0] = at != NULL;
    }
    WITH(Unmap, glUnmapBuffer) written[0] = glUnmapBuffer(0x8892);
    WITH(Names, glGenBuffersARB) glGenBuffersARB(1, names + 1);
    WITH(Bind, glBindBufferARB) glBindBufferARB(0x8893, names[1]);
    WITH(Is, glIsBufferARB) written[0] = glIsBufferARB(names[1]);
    WITH(Data, glBufferDataARB) glBufferDataARB(0x8893, sizeof data, data, 0x88E8);
    WITH(Part, glBufferSubDataARB) glBufferSubDataARB(0x8893, 8, 4, (void *)&part);
    WITH(Part, glGetBufferSubDataARB) glGetBufferSubDataARB(0x8893, 8, 8, written);
    WITH(Held, glGetBufferParameterivARB) glGetBufferParameterivARB(0x8893, 0x8764, written);
    WITH(Map, glMapBufferARB) {
        const DWORD *at = glMapBufferARB(0x8893, 0x88B8);
        written[0] = at == NULL ? 0 : (int)at[2];
    }
    WITH(Where, glGetBufferPointervARB) {
        void *at = NULL;
        glGetBufferPointervARB(0x8893, 0x88BD, &at);
        written[0] = at != NULL;
    }
    WITH(Unmap, glUnmapBufferARB) written[0] = glUnmapBufferARB(0x8893);
    WITH(Freed, glDeleteBuffers) glDeleteBuffers(1, names);
    WITH(Freed, glDeleteBuffersARB) glDeleteBuffersARB(1, names + 1);
}

static void frames(void) {
    DWORD frame[2] = {0, 0};
    DWORD render[2] = {0, 0};
    DWORD texture = 0;
    glGenTextures(1, &texture);
    glBindTexture(0x0DE1, texture);
    glTexImage2D(0x0DE1, 0, 0x8058, 4, 4, 0, 0x1908, 0x1401, NULL);
    WITH(Names, glGenFramebuffers) glGenFramebuffers(1, frame);
    WITH(Bind, glBindFramebuffer) glBindFramebuffer(0x8D40, frame[0]);
    WITH(Is, glIsFramebuffer) written[0] = glIsFramebuffer(frame[0]);
    WITH(Names, glGenRenderbuffers) glGenRenderbuffers(1, render);
    WITH(Bind, glBindRenderbuffer) glBindRenderbuffer(0x8D41, render[0]);
    WITH(Is, glIsRenderbuffer) written[0] = glIsRenderbuffer(render[0]);
    WITH(Storage, glRenderbufferStorage) glRenderbufferStorage(0x8D41, 0x88F0, 4, 4);
    WITH(Samples, glRenderbufferStorageMultisample) glRenderbufferStorageMultisample(0x8D41, 2, 0x8058, 4, 4);
    WITH(Held, glGetRenderbufferParameteriv) glGetRenderbufferParameteriv(0x8D41, 0x8D43, written);
    WITH(Texture2d, glFramebufferTexture2D) glFramebufferTexture2D(0x8D40, 0x8CE0, 0x0DE1, texture, 0);
    WITH(Texture, glFramebufferTexture) glFramebufferTexture(0x8D40, 0x8CE0, texture, 0);
    WITH(Attach, glFramebufferRenderbuffer) glFramebufferRenderbuffer(0x8D40, 0x821A, 0x8D41, render[0]);
    WITH(Attachment, glGetFramebufferAttachmentParameteriv) glGetFramebufferAttachmentParameteriv(0x8D40, 0x8CE0, 0x8CD0, written);
    WITH(Status, glCheckFramebufferStatus) written[0] = (int)glCheckFramebufferStatus(0x8D40);
    WITH(Blit, glBlitFramebuffer) glBlitFramebuffer(0, 0, 4, 4, 0, 0, 4, 4, 0x4000, 0x2600);
    WITH(One, glGenerateMipmap) glGenerateMipmap(0x0DE1);
    WITH(Freed, glDeleteRenderbuffers) glDeleteRenderbuffers(1, render);
    WITH(Freed, glDeleteFramebuffers) glDeleteFramebuffers(1, frame);
    WITH(Names, glGenFramebuffersEXT) glGenFramebuffersEXT(1, frame + 1);
    WITH(Bind, glBindFramebufferEXT) glBindFramebufferEXT(0x8D40, frame[1]);
    WITH(Is, glIsFramebufferEXT) written[0] = glIsFramebufferEXT(frame[1]);
    WITH(Names, glGenRenderbuffersEXT) glGenRenderbuffersEXT(1, render + 1);
    WITH(Bind, glBindRenderbufferEXT) glBindRenderbufferEXT(0x8D41, render[1]);
    WITH(Is, glIsRenderbufferEXT) written[0] = glIsRenderbufferEXT(render[1]);
    WITH(Storage, glRenderbufferStorageEXT) glRenderbufferStorageEXT(0x8D41, 0x81A6, 4, 4);
    WITH(Held, glGetRenderbufferParameterivEXT) glGetRenderbufferParameterivEXT(0x8D41, 0x8D44, written);
    WITH(Texture2d, glFramebufferTexture2DEXT) glFramebufferTexture2DEXT(0x8D40, 0x8CE0, 0x0DE1, texture, 0);
    WITH(Texture, glFramebufferTextureEXT) glFramebufferTextureEXT(0x8D40, 0x8CE0, texture, 0);
    WITH(Attach, glFramebufferRenderbufferEXT) glFramebufferRenderbufferEXT(0x8D40, 0x8D00, 0x8D41, render[1]);
    WITH(Attachment, glGetFramebufferAttachmentParameterivEXT) glGetFramebufferAttachmentParameterivEXT(0x8D40, 0x8D00, 0x8CD0, written);
    WITH(Status, glCheckFramebufferStatusEXT) written[0] = (int)glCheckFramebufferStatusEXT(0x8D40);
    WITH(Blit, glBlitFramebufferEXT) glBlitFramebufferEXT(0, 0, 4, 4, 0, 0, 4, 4, 0x4000, 0x2600);
    WITH(One, glGenerateMipmapEXT) glGenerateMipmapEXT(0x0DE1);
    WITH(Freed, glDeleteRenderbuffersEXT) glDeleteRenderbuffersEXT(1, render + 1);
    WITH(Freed, glDeleteFramebuffersEXT) glDeleteFramebuffersEXT(1, frame + 1);
}

static void blending(void) {
    WITH(Color, glBlendColor) glBlendColor(0.25f, 0.5f, 0.75f, 1.0f);
    glGetFloatv(0x8005, (float *)written);
    shown("color");
    WITH(One, glBlendEquation) glBlendEquation(0x800A);
    WITH(Two, glBlendEquationSeparate) glBlendEquationSeparate(0x8007, 0x8008);
    WITH(Four, glBlendFuncSeparate) glBlendFuncSeparate(0x0302, 0x0303, 1, 0);
    glGetIntegerv(0x80CB, written);
    glGetIntegerv(0x883D, written + 1);
    shown("separate");
    WITH(Color, glBlendColorEXT) glBlendColorEXT(1.0f, 0.75f, 0.5f, 0.25f);
    WITH(One, glBlendEquationEXT) glBlendEquationEXT(0x8006);
    WITH(Two, glBlendEquationSeparateEXT) glBlendEquationSeparateEXT(0x800A, 0x800B);
    WITH(Four, glBlendFuncSeparateEXT) glBlendFuncSeparateEXT(1, 0x0304, 0x0305, 0);
    glGetIntegerv(0x80C9, written);
    glGetIntegerv(0x8009, written + 1);
    shown("separate again");
}

static void tables(void) {
    static const DWORD colors[4] = {0xFF0000FFu, 0xFF00FF00u, 0xFFFF0000u, 0x80808080u};
    static const BYTE order[3] = {0, 1, 2};
    WITH(Table, glColorTableEXT) glColorTableEXT(0x0DE1, 0x8058, 4, 0x1908, 0x1401, colors);
    WITH(Entries, glColorSubTableEXT) glColorSubTableEXT(0x0DE1, 1, 2, 0x1908, 0x1401, colors);
    WITH(Back, glGetColorTableEXT) glGetColorTableEXT(0x0DE1, 0x1908, 0x1401, written);
    WITH(Singles, glGetColorTableParameterfvEXT) glGetColorTableParameterfvEXT(0x0DE1, 0x80D9, (float *)written);
    WITH(Held, glGetColorTableParameterivEXT) glGetColorTableParameterivEXT(0x0DE1, 0x80D9, written);
    WITH(Range, glDrawRangeElements) glDrawRangeElements(4, 0, 2, 3, 0x1401, order);
    WITH(Range, glDrawRangeElementsEXT) glDrawRangeElementsEXT(4, 0, 2, 3, 0x1401, order);
    WITH(Range, glDrawRangeElementsWIN) glDrawRangeElementsWIN(4, 0, 2, 3, 0x1401, order);
    WITH(Rect, glAddSwapHintRectWIN) glAddSwapHintRectWIN(0, 0, 4, 4);
}

void entry(void) {
    open_gl("gl2callbuffer");
    buffers();
    frames();
    blending();
    tables();
    put("gl2callbuffer: exit\r\n");
    ExitProcess(42);
}
