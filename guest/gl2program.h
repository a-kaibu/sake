/* シェーダーとプログラムの定数、拡張の関数の番地、状態を書き出す共通の部分。 */
#ifndef SAKE_GUEST_GL2PROGRAM_H
#define SAKE_GUEST_GL2PROGRAM_H

IMPORT void *WINAPI wglGetProcAddress(const char *name);

#define FRAGMENT_SHADER 0x8B30u
#define VERTEX_SHADER 0x8B31u
#define SHADER_TYPE 0x8B4Fu
#define DELETE_STATUS 0x8B80u
#define COMPILE_STATUS 0x8B81u
#define LINK_STATUS 0x8B82u
#define VALIDATE_STATUS 0x8B83u
#define ATTACHED_SHADERS 0x8B85u
#define SOURCE_LENGTH 0x8B88u
#define CURRENT_PROGRAM 0x8B8Du

/* 名前、戻り値、引数。 */
#define FUNCTIONS(f)                                                                                            \
    f(create_shader, "glCreateShader", DWORD, (DWORD type))                                                     \
    f(delete_shader, "glDeleteShader", void, (DWORD shader))                                                    \
    f(is_shader, "glIsShader", BYTE, (DWORD shader))                                                            \
    f(source_of, "glShaderSource", void, (DWORD shader, int count, const char *const *texts, const int *lengths)) \
    f(shader_source, "glGetShaderSource", void, (DWORD shader, int size, int *length, char *out))               \
    f(compile_shader, "glCompileShader", void, (DWORD shader))                                                  \
    f(get_shader, "glGetShaderiv", void, (DWORD shader, DWORD which, int *out))                                 \
    f(create_program, "glCreateProgram", DWORD, (void))                                                         \
    f(delete_program, "glDeleteProgram", void, (DWORD program))                                                 \
    f(is_program, "glIsProgram", BYTE, (DWORD program))                                                         \
    f(attach_shader, "glAttachShader", void, (DWORD program, DWORD shader))                                     \
    f(detach_shader, "glDetachShader", void, (DWORD program, DWORD shader))                                     \
    f(attached_shaders, "glGetAttachedShaders", void, (DWORD program, int size, int *count, DWORD *out))        \
    f(link_program, "glLinkProgram", void, (DWORD program))                                                     \
    f(use_program, "glUseProgram", void, (DWORD program))                                                       \
    f(validate_program, "glValidateProgram", void, (DWORD program))                                             \
    f(get_program, "glGetProgramiv", void, (DWORD program, DWORD which, int *out))

#define DECLARE(pointer, name, result, arguments) static result(WINAPI *pointer) arguments;
FUNCTIONS(DECLARE)

/* 全ての関数の番地があるかを書き出して取る。全てあれば 1。 */
static inline int find(void) {
    int all = 1;
#define FIND(pointer, name, result, arguments)                        \
    pointer = (result(WINAPI *) arguments)wglGetProcAddress(name);    \
    line(name, pointer != NULL);                                      \
    all = all && pointer != NULL;
    FUNCTIONS(FIND)
    return all;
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

static inline void integer_is(const char *name, DWORD which, DWORD wanted) {
    int held = -1;
    glGetIntegerv(which, &held);
    value(name, (DWORD)held == wanted);
}

static inline void shader_is(const char *name, DWORD shader, DWORD which) {
    int held = -1;
    get_shader(shader, which, &held);
    value(name, (DWORD)held);
}

static inline void program_is(const char *name, DWORD program, DWORD which) {
    int held = -1;
    get_program(program, which, &held);
    value(name, (DWORD)held);
}

#endif
