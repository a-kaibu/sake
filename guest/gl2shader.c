/*
 * OpenGL のシェーダーとプログラムの呼び出し (作成、ソース、コンパイル、リンク、問い合わせ、削除)。gl2buffer と同じく、Windows の
 * 互換パックで測る。仕様で決まる値 (状態の問い合わせと誤り) だけを書き出す。名前の番号、ログの文面とその長さは実装が決める
 * ので書き出さない。
 */
#include "glbits.h"
#include "glcalls.h"
#include "gl2shader.h"

static const char *const VERTEX = "#version 110\nvoid main() { gl_Position = gl_ModelViewProjectionMatrix * gl_Vertex; }\n";
static const char *const FRAGMENT = "#version 110\nuniform vec4 tint;\nvoid main() { gl_FragColor = tint; }\n";

static void compile(const char *name, DWORD shader, const char *source) {
    source_of(shader, 1, &source, 0);
    value("source", 0);
    compile_shader(shader);
    value("compile", 0);
    shader_is(name, shader, COMPILE_STATUS);
}

static void shaders(DWORD *vertex, DWORD *fragment) {
    put("shaders\r\n");
    *vertex = create_shader(VERTEX_SHADER);
    *fragment = create_shader(FRAGMENT_SHADER);
    value("made", *vertex != 0 && *fragment != 0 && *vertex != *fragment);
    value("is shader", is_shader(*vertex));
    value("is program", is_program(*vertex));
    shader_is("type", *vertex, SHADER_TYPE);
    shader_is("fresh compile status", *vertex, COMPILE_STATUS);
    shader_is("delete status", *vertex, DELETE_STATUS);
    shader_is("source length", *vertex, SOURCE_LENGTH);
    compile_shader(*vertex);
    value("compile without source", 0);
    shader_is("empty compile status", *vertex, COMPILE_STATUS);
    compile("vertex", *vertex, VERTEX);
    compile("fragment", *fragment, FRAGMENT);
    shader_is("source length", *vertex, SOURCE_LENGTH);
    char held[200];
    int length = -1;
    shader_source(*vertex, (int)sizeof held, &length, held);
    value("source read", (DWORD)length);
    value("source starts", held[0] == '#' && held[length] == 0);
    shader_source(*vertex, 5, &length, held);
    value("short source read", (DWORD)length);
    value("short source ends", held[4] == 0);
}

static void texts(void) {
    static const char *const BAD[] = {
        "void main( {}\n",
        "#version 110\nvoid main() { gl_FragColor = vec4(1.0) }\n",
        "#version 110\nvoid main() { missing = 1.0; }\n",
        "#version 110\nvoid main() { float a = 1; gl_FragColor = vec4(a); }\n",
        "#version 120\nvoid main() { float a = 1; gl_FragColor = vec4(a); }\n",
        "#version 110\nint main() { return 0; }\n",
        "#version 110\n",
        "#version 130\nout vec4 color;\nvoid main() { color = vec4(1.0); }\n",
        "#version 140\nout vec4 color;\nvoid main() { color = vec4(1.0); }\n",
    };
    static const char *const NAMES[] = {"missing paren", "missing semicolon", "undeclared", "int to float 110", "int to float 120",
                                        "int main", "no main", "version 130", "version 140"};
    int i;
    put("texts\r\n");
    for (i = 0; i < 9; i++) {
        DWORD shader = create_shader(FRAGMENT_SHADER);
        compile(NAMES[i], shader, BAD[i]);
        delete_shader(shader);
    }
    {
        static const char *const PARTS[] = {"#version 110\nvoid ", "main() { gl_Frag", "Color = vec4(1.0); }junk"};
        static const int LENGTHS[] = {-1, -1, 20};
        DWORD shader = create_shader(FRAGMENT_SHADER);
        source_of(shader, 3, PARTS, LENGTHS);
        value("source in parts", 0);
        shader_is("parts length", shader, SOURCE_LENGTH);
        compile_shader(shader);
        shader_is("parts", shader, COMPILE_STATUS);
        delete_shader(shader);
    }
}

static void programs(DWORD vertex, DWORD fragment) {
    DWORD program = create_program();
    DWORD attached[4] = {0, 0, 0, 0};
    int count = -1;
    put("programs\r\n");
    value("made", program != 0 && program != vertex && program != fragment);
    value("is program", is_program(program));
    value("is shader", is_shader(program));
    program_is("fresh link status", program, LINK_STATUS);
    program_is("fresh attached", program, ATTACHED_SHADERS);
    link_program(program);
    value("link nothing", 0);
    program_is("empty link status", program, LINK_STATUS);
    use_program(program);
    value("use unlinked", 0);
    integer_is("current is unlinked", CURRENT_PROGRAM, program);
    attach_shader(program, vertex);
    value("attach vertex", 0);
    attach_shader(program, vertex);
    value("attach twice", 0);
    attach_shader(program, fragment);
    value("attach fragment", 0);
    program_is("attached", program, ATTACHED_SHADERS);
    attached_shaders(program, 4, &count, attached);
    value("listed", (DWORD)count);
    value("listed both", (attached[0] == vertex && attached[1] == fragment) || (attached[0] == fragment && attached[1] == vertex));
    attached_shaders(program, 1, &count, attached);
    value("listed short", (DWORD)count);
    link_program(program);
    value("link", 0);
    program_is("link status", program, LINK_STATUS);
    validate_program(program);
    value("validate", 0);
    program_is("validate status", program, VALIDATE_STATUS);
    use_program(program);
    value("use", 0);
    integer_is("current is program", CURRENT_PROGRAM, program);
    delete_shader(vertex);
    value("delete attached vertex", 0);
    value("is shader after delete", is_shader(vertex));
    shader_is("delete status", vertex, DELETE_STATUS);
    program_is("attached after delete", program, ATTACHED_SHADERS);
    detach_shader(program, vertex);
    value("detach vertex", 0);
    value("is shader after detach", is_shader(vertex));
    detach_shader(program, vertex);
    value("detach again", 0);
    program_is("link status after detach", program, LINK_STATUS);
    delete_program(program);
    value("delete current program", 0);
    value("is program", is_program(program));
    program_is("program delete status", program, DELETE_STATUS);
    integer_is("current is program", CURRENT_PROGRAM, program);
    use_program(0);
    value("use zero", 0);
    value("is program", is_program(program));
    value("is shader", is_shader(fragment));
    program_is("after gone", program, LINK_STATUS);
}

static void errors(void) {
    DWORD shader = create_shader(VERTEX_SHADER);
    DWORD program = create_program();
    int held = -7;
    put("errors\r\n");
    value("bad type", create_shader(0x1234));
    compile_shader(0);
    value("compile zero", 0);
    compile_shader(0x7777);
    value("compile unknown", 0);
    compile_shader(program);
    value("compile program", 0);
    link_program(shader);
    value("link shader", 0);
    link_program(0x7777);
    value("link unknown", 0);
    use_program(shader);
    value("use shader", 0);
    use_program(0x7777);
    value("use unknown", 0);
    attach_shader(program, program);
    value("attach program", 0);
    attach_shader(shader, shader);
    value("attach to shader", 0);
    get_shader(shader, 0x1234, &held);
    value("bad shader query", (DWORD)held);
    get_program(program, 0x1234, &held);
    value("bad program query", (DWORD)held);
    get_shader(0x7777, COMPILE_STATUS, &held);
    value("query unknown", (DWORD)held);
    source_of(shader, -1, &VERTEX, 0);
    value("negative count", 0);
    delete_shader(0);
    value("delete zero", 0);
    delete_shader(0x7777);
    value("delete unknown", 0);
    delete_shader(program);
    value("delete program as shader", 0);
    delete_program(0);
    value("delete zero program", 0);
    delete_program(0x7777);
    value("delete unknown program", 0);
    glBegin(7);
    create_shader(VERTEX_SHADER);
    glEnd();
    value("create inside begin", 0);
    delete_shader(shader);
    delete_program(program);
    value("delete spare", 0);
}

void entry(void) {
    PIXELFORMATDESCRIPTOR want;
    HWND window;
    HDC dc;
    DWORD vertex = 0;
    DWORD fragment = 0;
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
        shaders(&vertex, &fragment);
        texts();
        programs(vertex, fragment);
        errors();
    }
    wglMakeCurrent(NULL, NULL);
    put("gl2shader: exit\r\n");
    ExitProcess(42);
}
