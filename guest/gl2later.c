/*
 * 2.x より後の版の関数と ARB_shader_objects の関数。gl2buffer と同じく Windows の互換パックで測り、仕様で値が決まるもの
 * (番地があるか、状態の問い合わせ、誤り、一色の画素) だけを書き出す。
 */
#include "glbits.h"
#include "gl2frame.h"

typedef DWORD(WINAPI *CreateShader)(DWORD kind);
typedef DWORD(WINAPI *CreateProgram)(void);
typedef void(WINAPI *Source)(DWORD shader, int count, const char *const *texts, const int *lengths);
typedef void(WINAPI *One)(DWORD name);
typedef void(WINAPI *Two)(DWORD first, DWORD second);
typedef void(WINAPI *Parameter)(DWORD name, DWORD which, int *out);
typedef void(WINAPI *Log)(DWORD name, int size, int *length, char *out);
typedef void(WINAPI *Range)(DWORD mode, DWORD start, DWORD end, int count, DWORD kind, const void *indices);
typedef void(WINAPI *Depth)(float depth);
typedef const BYTE *(WINAPI *Indexed)(DWORD which, DWORD index);
typedef DWORD(WINAPI *Handle)(DWORD which);
typedef void(WINAPI *Layer)(DWORD target, DWORD point, DWORD name, int level);

static CreateShader create_shader_object;
static CreateProgram create_program_object;
static Source source_of;
static One compile_shader;
static Two attach_object;
static One link_program;
static One use_program_object;
static One delete_object;
static Parameter object_parameter;
static Log info_log;
static Range draw_range;
static Depth clear_depth;
static One generate_mipmap;
static Indexed string_at;
static Handle handle_of;
static Layer framebuffer_texture;

static const char *const NAMES[] = {
    "glAttachObjectARB", "glAttachObject", "glCreateProgramObjectARB", "glCreateProgramObject", "glCreateShaderObjectARB",
    "glCreateShaderObject", "glDeleteObjectARB", "glDeleteObject", "glGetInfoLogARB", "glGetInfoLog",
    "glGetObjectParameterivARB", "glGetObjectParameteriv", "glUseProgramObjectARB", "glUseProgramObject", "glGetHandleARB",
    "glClearDepthf", "glClearDepthfARB", "glDrawRangeElements", "glDrawRangeElementsEXT", "glFramebufferTexture",
    "glFramebufferTextureARB", "glFramebufferTextureEXT", "glGenerateMipmap", "glGenerateMipmapEXT", "glGetStringi"};

static void pixel(const char *name, int x, int y) {
    DWORD seen = 0x12345678u;
    glReadPixels(x, y, 1, 1, GL_RGBA, GL_UNSIGNED_BYTE, &seen);
    value(name, seen & 0x00FFFFFFu);
}

static void asked(const char *name, DWORD object, DWORD which) {
    int held = -1;
    object_parameter(object, which, &held);
    value(name, (DWORD)held);
}

static void logged(const char *name, DWORD object) {
    static char text[1024];
    int length = -1;
    text[0] = 'x';
    info_log(object, 1024, &length, text);
    value(name, length > 0);
}

static void objects(void) {
    static const char *const VERTEX = "void main() { gl_Position = gl_Vertex; }";
    static const char *const FRAGMENT = "void main() { gl_FragColor = vec4(0.0, 1.0, 0.0, 1.0); }";
    DWORD vertex = create_shader_object(0x8B31);
    DWORD fragment = create_shader_object(0x8B30);
    DWORD program = create_program_object();
    value("made objects", vertex != 0 && fragment != 0 && program != 0);
    value("bad kind", create_shader_object(0x1234));
    asked("shader type", vertex, 0x8B4E);
    asked("shader subtype", vertex, 0x8B4F);
    asked("program type", program, 0x8B4E);
    asked("program subtype", program, 0x8B4F);
    source_of(vertex, 1, &VERTEX, 0);
    source_of(fragment, 1, &FRAGMENT, 0);
    compile_shader(vertex);
    compile_shader(fragment);
    asked("compiled", vertex, 0x8B81);
    asked("log length", vertex, 0x8B84);
    asked("source length", vertex, 0x8B88);
    attach_object(program, vertex);
    value("attach", 0);
    attach_object(program, fragment);
    attach_object(program, fragment);
    value("attach twice", 0);
    asked("attached", program, 0x8B85);
    asked("shader asked a program thing", vertex, 0x8B85);
    asked("program asked a shader thing", program, 0x8B81);
    link_program(program);
    asked("linked", program, 0x8B82);
    logged("program log", program);
    use_program_object(program);
    value("use", 0);
    value("handle is the program", handle_of(0x8B40) == program);
    value("handle of nothing", handle_of(0x1234));
    glViewport(0, 0, 8, 8);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glRectf(-1.0f, -1.0f, 1.0f, 1.0f);
    pixel("drawn", 4, 4);
    delete_object(program);
    value("delete in use", 0);
    asked("program delete status", program, 0x8B80);
    delete_object(vertex);
    value("delete attached", 0);
    asked("shader delete status", vertex, 0x8B80);
    use_program_object(0);
    value("use none", 0);
    value("handle of none", handle_of(0x8B40));
    asked("program gone", program, 0x8B80);
    asked("shader gone", vertex, 0x8B80);
    delete_object(0);
    value("delete zero", 0);
    delete_object(0x7777);
    value("delete unknown", 0);
    asked("unknown object", 0x7777, 0x8B80);
    logged("unknown log", 0x7777);
    use_program_object(fragment);
    value("use a shader", 0);
    delete_object(fragment);
}

static void ranges(void) {
    static const float corners_of[] = {-1.0f, -1.0f, 1.0f, -1.0f, 1.0f, 1.0f, -1.0f, 1.0f};
    static const BYTE order[] = {0, 1, 2, 3};
    glViewport(0, 0, 8, 8);
    glClearColor(0.0f, 0.0f, 0.0f, 0.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glColor4f(1.0f, 0.0f, 0.0f, 1.0f);
    glEnableClientState(0x8074);
    glVertexPointer(2, GL_FLOAT, 0, corners_of);
    draw_range(7, 0, 3, 4, GL_UNSIGNED_BYTE, order);
    value("range draw", 0);
    pixel("range drawn", 4, 4);
    draw_range(7, 3, 0, 4, GL_UNSIGNED_BYTE, order);
    value("range end before start", 0);
    draw_range(7, 3, 0, 0, GL_UNSIGNED_BYTE, order);
    value("range end before start, none", 0);
    draw_range(7, 0, 3, -1, GL_UNSIGNED_BYTE, order);
    value("range bad count", 0);
    draw_range(0x1234, 0, 3, 4, GL_UNSIGNED_BYTE, order);
    value("range bad mode", 0);
    draw_range(7, 0, 3, 4, GL_FLOAT, order);
    value("range bad type", 0);
    glDisableClientState(0x8074);
}

static void depth_value(const char *name) {
    float held = -1.0f;
    glGetFloatv(0x0B73, &held);
    value(name, *(DWORD *)&held);
}

static void depths(void) {
    clear_depth(0.25f);
    depth_value("clear depth");
    clear_depth(2.0f);
    depth_value("clear depth above");
    clear_depth(-1.0f);
    depth_value("clear depth below");
    clear_depth(1.0f);
}

static void level_width(const char *name, int level) {
    int held = -1;
    glGetTexLevelParameteriv(0x0DE1, level, 0x1000, &held);
    value(name, (DWORD)held);
}

static void mipmaps(void) {
    static DWORD texels[64];
    static DWORD got[16];
    DWORD texture = 0;
    int i;
    for (i = 0; i < 64; i++) {
        texels[i] = 0xFF00FF00u;
    }
    glGenTextures(1, &texture);
    glBindTexture(0x0DE1, texture);
    generate_mipmap(0x0DE1);
    value("generate without an image", 0);
    generate_mipmap(0x1234);
    value("generate bad target", 0);
    glTexImage2D(0x0DE1, 0, GL_RGBA, 8, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, texels);
    generate_mipmap(0x0DE1);
    value("generate", 0);
    level_width("level 1", 1);
    level_width("level 2", 2);
    level_width("level 3", 3);
    level_width("level 4", 4);
    for (i = 0; i < 16; i++) {
        got[i] = 0;
    }
    glGetTexImage(0x0DE1, 1, GL_RGBA, GL_UNSIGNED_BYTE, got);
    value("level 1 texel", got[0]);
    value("level 1 last texel", got[7]);
    glBindTexture(0x0DE1, 0);
    glDeleteTextures(1, &texture);
}

static void chain(const char *name, int width, int height, DWORD internal) {
    static BYTE texels[256];
    static BYTE got[256];
    DWORD texture = 0;
    int level;
    int i;
    for (i = 0; i < width * height * 4; i++) {
        ((volatile BYTE *)texels)[i] = (BYTE)((i * i * 7 + i * 29 + 3) & 0xFF);
    }
    glGenTextures(1, &texture);
    glBindTexture(0x0DE1, texture);
    glTexImage2D(0x0DE1, 0, internal, width, height, 0, GL_RGBA, GL_UNSIGNED_BYTE, texels);
    generate_mipmap(0x0DE1);
    value(name, 0);
    for (level = 1; level < 6 && ((width >> level) || (height >> level)); level++) {
        int wide = (width >> level) ? width >> level : 1;
        int high = (height >> level) ? height >> level : 1;
        glGetTexImage(0x0DE1, level, GL_RGBA, GL_UNSIGNED_BYTE, got);
        dump(name, got, wide * 4, high);
    }
    glBindTexture(0x0DE1, 0);
    glDeleteTextures(1, &texture);
}

static void filtered(void) {
    chain("square", 4, 4, GL_RGBA);
    chain("wide", 8, 2, GL_RGBA);
    chain("odd", 5, 3, GL_RGBA);
    chain("tall", 1, 4, GL_RGBA);
    chain("colors only", 4, 4, 0x1907);
    chain("gray", 4, 4, 0x190A);
    chain("seven", 7, 5, GL_RGBA);
    chain("eleven", 11, 3, GL_RGBA);
    chain("thirteen", 1, 13, GL_RGBA);
    chain("small", 4, 4, 0x8056);
    chain("packed", 4, 4, 0x8050);
    chain("fifteen", 4, 4, 0x8057);
    chain("ten", 4, 4, 0x8059);
    chain("bytes", 4, 4, 0x2A10);
    chain("alpha", 4, 4, 0x1906);
    chain("intensity", 4, 4, 0x8049);
    chain("luminance", 4, 4, 0x1909);
    chain("luminance8", 4, 4, 0x8040);
    chain("one component", 4, 4, 1);
    chain("alpha8", 4, 4, 0x803C);
    chain("both8", 4, 4, 0x8045);
    chain("intensity8", 4, 4, 0x804B);
}

static void whole_line(void) {
    DWORD texture = 0;
    DWORD frame = 0;
    int held = -1;
    glGenTextures(1, &texture);
    glBindTexture(0x0DE0, texture);
    glTexImage1D(0x0DE0, 0, GL_RGBA, 8, 0, GL_RGBA, GL_UNSIGNED_BYTE, 0);
    gen_frames(1, &frame);
    bind_frame(FRAMEBUFFER, frame);
    framebuffer_texture(FRAMEBUFFER, COLOR0, texture, 0);
    value("line attach", 0);
    status("line texture");
    attachment_of(FRAMEBUFFER, COLOR0, OBJECT_TYPE, &held);
    value("line type", (DWORD)held);
    bind_frame(FRAMEBUFFER, 0);
    delete_frames(1, &frame);
    glBindTexture(0x0DE0, 0);
    glDeleteTextures(1, &texture);
}

static void whole_textures(void) {
    DWORD texture = 0;
    DWORD frame = 0;
    int held = -1;
    glGenTextures(1, &texture);
    glBindTexture(0x0DE1, texture);
    glTexImage2D(0x0DE1, 0, GL_RGBA, 8, 8, 0, GL_RGBA, GL_UNSIGNED_BYTE, 0);
    gen_frames(1, &frame);
    bind_frame(FRAMEBUFFER, frame);
    framebuffer_texture(FRAMEBUFFER, COLOR0, texture, 0);
    value("framebuffer texture", 0);
    status("whole texture");
    attachment_of(FRAMEBUFFER, COLOR0, OBJECT_TYPE, &held);
    value("whole type", (DWORD)held);
    attachment_of(FRAMEBUFFER, COLOR0, TEXTURE_LEVEL, &held);
    value("whole level", (DWORD)held);
    framebuffer_texture(FRAMEBUFFER, COLOR0, 0x7777, 0);
    value("whole no texture", 0);
    framebuffer_texture(FRAMEBUFFER, COLOR0, 0, 7);
    value("whole detach", 0);
    status("detached");
    framebuffer_texture(FRAMEBUFFER, COLOR0, texture, -1);
    value("whole bad level", 0);
    framebuffer_texture(FRAMEBUFFER, 0x1234, texture, 0);
    value("whole bad point", 0);
    framebuffer_texture(0x1234, COLOR0, texture, 0);
    value("whole bad target", 0);
    bind_frame(FRAMEBUFFER, 0);
    framebuffer_texture(FRAMEBUFFER, COLOR0, texture, 0);
    value("whole on the window", 0);
    delete_frames(1, &frame);
    glBindTexture(0x0DE1, 0);
    glDeleteTextures(1, &texture);
}

static void strings(void) {
    value("string bad name", string_at(0x1234, 0) == 0);
    value("string of the version", string_at(0x1F02, 0) == 0);
    value("extension far", string_at(0x1F03, 100000) == 0);
    value("extension first", string_at(0x1F03, 0) != 0);
    int count = -1;
    glGetIntegerv(0x821D, &count);
    value("extension count", count > 0);
    value("extension past", string_at(0x1F03, (DWORD)count) == 0);
    glBegin(7);
    int none = string_at(0x1F03, 0) == 0;
    glEnd();
    value("extension inside begin", none);
}

static void *proc(const char *name) {
    void *at = wglGetProcAddress(name);
    line(name, at != 0);
    return at;
}

static void all(void) {
    void *found[sizeof NAMES / sizeof NAMES[0]];
    int i;
    for (i = 0; i < (int)(sizeof NAMES / sizeof NAMES[0]); i++) {
        found[i] = proc(NAMES[i]);
    }
    create_shader_object = (CreateShader)found[4];
    create_program_object = (CreateProgram)found[2];
    attach_object = (Two)found[0];
    delete_object = (One)found[6];
    info_log = (Log)found[8];
    object_parameter = (Parameter)found[10];
    use_program_object = (One)found[12];
    clear_depth = (Depth)found[15];
    draw_range = (Range)found[17];
    framebuffer_texture = (Layer)found[19];
    generate_mipmap = (One)found[22];
    string_at = (Indexed)found[24];
    handle_of = (Handle)found[14];
    source_of = (Source)wglGetProcAddress("glShaderSourceARB");
    compile_shader = (One)wglGetProcAddress("glCompileShaderARB");
    link_program = (One)wglGetProcAddress("glLinkProgramARB");
    if (create_shader_object && create_program_object && attach_object && delete_object && info_log && object_parameter
        && use_program_object && source_of && compile_shader && link_program) {
        objects();
    }
    if (draw_range) {
        ranges();
    }
    if (clear_depth) {
        depths();
    }
    if (generate_mipmap) {
        mipmaps();
        filtered();
    }
    if (framebuffer_texture) {
        whole_textures();
        whole_line();
    }
    if (string_at) {
        strings();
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
    if (find()) {
        glDisable(GL_DITHER);
        all();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2later: exit\r\n");
    ExitProcess(42);
}
