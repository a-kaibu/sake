/*
 * 2.x の関数の名前の ARB と EXT の形のうち、wglGetProcAddress が番地を返すもの。Windows の互換パックで測り、返すものだけを書き出す。
 */
#include "glbits.h"

IMPORT void *WINAPI wglGetProcAddress(const char *name);

static const char *const BASES[] = {
    "glActiveTexture",
    "glClientActiveTexture",
    "glMultiTexCoord1d",
    "glMultiTexCoord1dv",
    "glMultiTexCoord1f",
    "glMultiTexCoord1fv",
    "glMultiTexCoord1i",
    "glMultiTexCoord1iv",
    "glMultiTexCoord1s",
    "glMultiTexCoord1sv",
    "glMultiTexCoord2d",
    "glMultiTexCoord2dv",
    "glMultiTexCoord2f",
    "glMultiTexCoord2fv",
    "glMultiTexCoord2i",
    "glMultiTexCoord2iv",
    "glMultiTexCoord2s",
    "glMultiTexCoord2sv",
    "glMultiTexCoord3d",
    "glMultiTexCoord3dv",
    "glMultiTexCoord3f",
    "glMultiTexCoord3fv",
    "glMultiTexCoord3i",
    "glMultiTexCoord3iv",
    "glMultiTexCoord3s",
    "glMultiTexCoord3sv",
    "glMultiTexCoord4d",
    "glMultiTexCoord4dv",
    "glMultiTexCoord4f",
    "glMultiTexCoord4fv",
    "glMultiTexCoord4i",
    "glMultiTexCoord4iv",
    "glMultiTexCoord4s",
    "glMultiTexCoord4sv",
    "glBlendColor",
    "glBlendEquation",
    "glBlendEquationSeparate",
    "glBlendFuncSeparate",
    "glBindBuffer",
    "glBufferData",
    "glBufferSubData",
    "glDeleteBuffers",
    "glGenBuffers",
    "glGetBufferParameteriv",
    "glGetBufferPointerv",
    "glGetBufferSubData",
    "glIsBuffer",
    "glMapBuffer",
    "glUnmapBuffer",
    "glBlitFramebuffer",
    "glGenFramebuffers",
    "glDeleteFramebuffers",
    "glBindFramebuffer",
    "glIsFramebuffer",
    "glCheckFramebufferStatus",
    "glFramebufferTexture2D",
    "glFramebufferRenderbuffer",
    "glGetFramebufferAttachmentParameteriv",
    "glGenRenderbuffers",
    "glDeleteRenderbuffers",
    "glBindRenderbuffer",
    "glIsRenderbuffer",
    "glRenderbufferStorage",
    "glGetRenderbufferParameteriv",
    "glCreateShader",
    "glCreateProgram",
    "glDeleteShader",
    "glDeleteProgram",
    "glIsShader",
    "glIsProgram",
    "glShaderSource",
    "glGetShaderSource",
    "glGetShaderInfoLog",
    "glGetProgramInfoLog",
    "glGetShaderiv",
    "glGetProgramiv",
    "glAttachShader",
    "glDetachShader",
    "glGetAttachedShaders",
    "glLinkProgram",
    "glValidateProgram",
    "glUseProgram",
    "glGetUniformLocation",
    "glGetUniformfv",
    "glGetUniformiv",
    "glUniform1f",
    "glUniform2f",
    "glUniform3f",
    "glUniform4f",
    "glUniform1fv",
    "glUniform2fv",
    "glUniform3fv",
    "glUniform4fv",
    "glUniform1i",
    "glUniform1iv",
    "glUniform2i",
    "glUniform3i",
    "glUniform4i",
    "glUniform2iv",
    "glUniform3iv",
    "glUniform4iv",
    "glUniformMatrix2fv",
    "glUniformMatrix3fv",
    "glUniformMatrix4fv",
    "glCompileShader",
    "glBindAttribLocation",
    "glGetAttribLocation",
    "glGetActiveUniform",
    "glGetActiveAttrib",
    "glVertexAttrib1f",
    "glVertexAttrib1fv",
    "glVertexAttrib1d",
    "glVertexAttrib1dv",
    "glVertexAttrib1s",
    "glVertexAttrib1sv",
    "glVertexAttrib2f",
    "glVertexAttrib2fv",
    "glVertexAttrib2d",
    "glVertexAttrib2dv",
    "glVertexAttrib2s",
    "glVertexAttrib2sv",
    "glVertexAttrib3f",
    "glVertexAttrib3fv",
    "glVertexAttrib3d",
    "glVertexAttrib3dv",
    "glVertexAttrib3s",
    "glVertexAttrib3sv",
    "glVertexAttrib4f",
    "glVertexAttrib4fv",
    "glVertexAttrib4d",
    "glVertexAttrib4dv",
    "glVertexAttrib4s",
    "glVertexAttrib4sv",
    "glVertexAttrib4bv",
    "glVertexAttrib4iv",
    "glVertexAttrib4ubv",
    "glVertexAttrib4uiv",
    "glVertexAttrib4usv",
    "glVertexAttrib4Nub",
    "glVertexAttrib4Nbv",
    "glVertexAttrib4Nsv",
    "glVertexAttrib4Niv",
    "glVertexAttrib4Nubv",
    "glVertexAttrib4Nusv",
    "glVertexAttrib4Nuiv",
    "glDisableVertexAttribArray",
    "glEnableVertexAttribArray",
    "glVertexAttribPointer",
    "glGetVertexAttribdv",
    "glGetVertexAttribfv",
    "glGetVertexAttribiv",
    "glGetVertexAttribPointerv",
};

static void suffixed(const char *base, const char *suffix) {
    char name[64];
    int i = 0;
    int j;
    for (j = 0; base[j] != 0; j++) {
        name[i++] = base[j];
    }
    for (j = 0; suffix[j] != 0; j++) {
        name[i++] = suffix[j];
    }
    name[i] = 0;
    if (wglGetProcAddress(name) != 0) {
        put(name);
        put("\r\n");
    }
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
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
    for (i = 0; i < (int)(sizeof BASES / sizeof BASES[0]); i++) {
        suffixed(BASES[i], "ARB");
        suffixed(BASES[i], "EXT");
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2alias: exit\r\n");
    ExitProcess(42);
}
