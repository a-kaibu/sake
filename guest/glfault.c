/*
 * 画像と画素の表とテクスチャの番地に触れられないとき。例外の種類と、落ちる前に書いた所・描いた所。
 *
 * 触れられる 1 ページと触れられないページの境をまたぐ画像・頂点・模様と、NULL を渡し、例外と、面とページの終わりのバイトを書き出す。
 * Windows では、opengl32 の中で落ちた後のプロセスは次の GL の関数で終わるので、一つの場合ごとに子プロセス (同じ実行ファイル、
 * 引数 "child <場合の一字>") で行い、子がファイルに書いたものを親が標準出力に写す。GL の状態は、落ちなかったときだけ書く。
 */
#include "glbits.h"
#include "sehseen.h"

#define PAGE 0x1000
#define MEM_COMMIT 0x1000u
#define MEM_RESERVE 0x2000u
#define PAGE_NOACCESS 0x01u
#define PAGE_READWRITE 0x04u
#define GL_BITMAP 0x1A00u
#define SEEN "sake_glfault.txt"

typedef struct {
    DWORD cb;
    LPCSTR reserved;
    LPCSTR desktop;
    LPCSTR title;
    DWORD x, y, width, height, columns, rows, fill, flags;
    WORD show, reserved_size;
    BYTE *reserved_bytes;
    HANDLE input, output, error;
} STARTUPINFOA;

typedef struct {
    HANDLE process;
    HANDLE thread;
    DWORD process_id;
    DWORD thread_id;
} PROCESS_INFORMATION;

IMPORT BOOL WINAPI CreateProcessA(LPCSTR application, char *command, LPVOID process_security, LPVOID thread_security,
                                  BOOL inherit, DWORD flags, LPVOID environment, LPCSTR directory, STARTUPINFOA *startup,
                                  PROCESS_INFORMATION *information);
IMPORT LPVOID WINAPI VirtualAlloc(LPVOID address, SIZE_T size, DWORD type, DWORD protect);

static BYTE *base;
static BYTE *at;
static BYTE *pixels;

static int __cdecl on_fault(ExceptionRecord *record, Registration *frame, Context *ctx, void *dispatcher) {
    (void)ctx;
    (void)dispatcher;
    seen.code = record->code;
    seen.info[0] = record->info[0];
    seen.info[1] = record->info[1];
    unwind_to(frame, record, 0);
    resume_at(frame);
}

static void read_color(void) {
    glReadPixels(0, 0, 4, 3, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void read_bits(void) {
    glReadPixels(0, 0, 4, 3, GL_STENCIL_INDEX, GL_BITMAP, at);
}

static void read_nothing(void) {
    glReadPixels(100, 100, 4, 3, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void draw_color(void) {
    glDrawPixels(4, 3, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void draw_bits(void) {
    glBitmap(4, 3, 0.0f, 0.0f, 1.0f, 0.0f, at);
}

static void set_map(void) {
    glPixelMapfv(0xC76, 4, (const float *)at);
}

static void set_empty_map(void) {
    glPixelMapfv(0xC76, 0, (const float *)at);
}

static void get_map(void) {
    glGetPixelMapfv(0xC76, (float *)at);
}

static void set_vertex(void) {
    glBegin(0);
    glVertex4fv((const float *)at);
    glEnd();
}

static void set_raster(void) {
    glRasterPos4fv((const float *)at);
}

/* 描ける角。 */
static const float CORNER[] = {4.0f, 3.0f};

static void draw_from(void) {
    glRectfv((const float *)at, CORNER);
}

static void draw_to(void) {
    glRectfv(CORNER, (const float *)at);
}

static void set_pattern(void) {
    glPolygonStipple(at);
}

static void get_pattern(void) {
    glGetPolygonStipple(at);
}

static void texture_image(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

/* 形式と型の違う画像。読む順は、番地の割れた画素で分かる。 */
static void texture_rgb(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, 0x1907, GL_UNSIGNED_BYTE, at);
}

static void texture_bgr(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, 0x80E0, GL_UNSIGNED_BYTE, at);
}

static void texture_bgra(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, 0x80E1, GL_UNSIGNED_BYTE, at);
}

static void texture_red(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, 0x1903, GL_UNSIGNED_BYTE, at);
}

static void texture_gray(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, 0x190A, GL_UNSIGNED_BYTE, at);
}

static void texture_short(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_RGBA, 0x1403u, at);
}

static void texture_float(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_RGBA, GL_FLOAT, at);
}

static void texture_packed(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_RGBA, 0x8033u, at);
}

static void texture_index(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_COLOR_INDEX, GL_UNSIGNED_BYTE, at);
}

static void texture_bits(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_COLOR_INDEX, 0x1A00u, at);
}

static void texture_swap(void) {
    glPixelStorei(0xCF0, 1);
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_RGBA, 0x1403u, at);
}

/* 覚える形式の違う画像。 */
static void texture_kept(void) {
    glTexImage2D(0xDE1, 0, 0x805B, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void texture_plain(void) {
    glTexImage2D(0xDE1, 0, 3, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void texture_scaled(void) {
    glPixelTransferf(0xD14, 0.5f);
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void texture_line(void) {
    glTexImage1D(0xDE0, 0, 4, 4, 0, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void texture_part(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, base);
    glTexSubImage2D(0xDE1, 0, 0, 0, 4, 2, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void texture_read(void) {
    glTexImage2D(0xDE1, 0, 4, 4, 2, 0, GL_RGBA, GL_UNSIGNED_BYTE, base);
    glGetTexImage(0xDE1, 0, GL_RGBA, GL_UNSIGNED_BYTE, at);
}

static void texture_names(void) {
    glGenTextures(3, (DWORD *)at);
}

static void texture_drop(void) {
    glBindTexture(0xDE1, 0x35);
    glDeleteTextures(3, (const DWORD *)at);
}

static const DWORD NAMES[] = {1, 2, 3};

static void texture_bind_all(void) {
    DWORD i;
    for (i = 0; i < 3; i++) {
        glBindTexture(0xDE1, NAMES[i]);
    }
}

static void texture_weight_names(void) {
    static const float weights[] = {0.5f, 0.5f, 0.5f};
    texture_bind_all();
    glPrioritizeTextures(3, (const DWORD *)at, weights);
}

static void texture_weights(void) {
    texture_bind_all();
    glPrioritizeTextures(3, NAMES, (const float *)at);
}

static void texture_resident_names(void) {
    static BYTE flags[4];
    glAreTexturesResident(3, (const DWORD *)at, flags);
}

static void texture_resident(void) {
    texture_bind_all();
    glAreTexturesResident(3, NAMES, at);
}

static void texture_border(void) {
    glTexParameterfv(0xDE1, 0x1004, (const float *)at);
}

static void texture_filter(void) {
    glTexParameteriv(0xDE1, 0x2800, (const int *)at);
}

static void texture_unknown(void) {
    glTexParameterfv(0xDE1, 0x2804, (const float *)at);
}

static void texture_get_border(void) {
    glGetTexParameterfv(0xDE1, 0x1004, (float *)at);
}

static void texture_get_level(void) {
    glGetTexLevelParameteriv(0xDE1, 0, 0x1003, (int *)at);
}

static void texture_color(void) {
    glTexEnvfv(0x2300, 0x2201, (const float *)at);
}

static void texture_get_color(void) {
    glGetTexEnvfv(0x2300, 0x2201, (float *)at);
}

static void texture_plane(void) {
    glTexGendv(0x2000, 0x2501, (const double *)at);
}

static void texture_get_plane(void) {
    glGetTexGendv(0x2000, 0x2501, (double *)at);
}

static void texture_place(void) {
    glTexCoord4fv((const float *)at);
}

static void coord_1d(void) {
    glTexCoord1dv((const double *)at);
}

static void coord_1f(void) {
    glTexCoord1fv((const float *)at);
}

static void coord_1i(void) {
    glTexCoord1iv((const int *)at);
}

static void coord_1s(void) {
    glTexCoord1sv((const short *)at);
}

static void coord_2d(void) {
    glTexCoord2dv((const double *)at);
}

static void coord_2f(void) {
    glTexCoord2fv((const float *)at);
}

static void coord_2i(void) {
    glTexCoord2iv((const int *)at);
}

static void coord_2s(void) {
    glTexCoord2sv((const short *)at);
}

static void coord_3d(void) {
    glTexCoord3dv((const double *)at);
}

static void coord_3f(void) {
    glTexCoord3fv((const float *)at);
}

static void coord_3i(void) {
    glTexCoord3iv((const int *)at);
}

static void coord_3s(void) {
    glTexCoord3sv((const short *)at);
}

static void coord_4d(void) {
    glTexCoord4dv((const double *)at);
}

static void coord_4f(void) {
    glTexCoord4fv((const float *)at);
}

static void coord_4i(void) {
    glTexCoord4iv((const int *)at);
}

static void coord_4s(void) {
    glTexCoord4sv((const short *)at);
}

/* テクスチャの画像の幅と、結んだ名前と、優先度と、境の色と、今の座標。 */
static void textures(void) {
    float values[4];
    int number;
    glGetTexLevelParameteriv(0xDE1, 0, 0x1000, &number);
    line("  width", (DWORD)number);
    glGetIntegerv(0x8069, &number);
    line("  bound", (DWORD)number);
    glGetTexParameterfv(0xDE1, 0x8066, values);
    dump("  weight", (const BYTE *)values, 4, 1);
    glGetTexParameterfv(0xDE1, 0x1004, values);
    dump("  border", (const BYTE *)values, 16, 1);
    glGetFloatv(0xB03, values);
    dump("  coord", (const BYTE *)values, 16, 1);
}

/* エラーと、画素の表と、ラスタの位置。 */
static void state(void) {
    float values[4] = {-1.0f, -1.0f, -1.0f, -1.0f};
    float moved[4];
    int size;
    line("  error", glGetError());
    glGetIntegerv(0xCB6, &size);
    line("  size", (DWORD)size);
    if (size <= 4) {
        glGetPixelMapfv(0xC76, values);
        dump("  map", (const BYTE *)values, 16, 1);
    }
    glGetFloatv(0xB07, moved);
    dump("  raster", (const BYTE *)moved, 16, 1);
}

static void run(const char *name, void (*body)(void), BYTE *where) {
    Registration frame;
    DWORD escaped;
    at = where;
    seen.code = 0;
    seen.info[0] = 0;
    seen.info[1] = 0;
    wash(base + PAGE - 48, 48);
    glClearColor(0.25f, 0.5f, 0.75f, 1.0f);
    glClear(GL_COLOR_BUFFER_BIT);
    glFinish();
    escaped = attempt(&frame, on_fault, body);
    put(name);
    line(".escaped", escaped);
    line("  code", seen.code);
    line("  kind", seen.info[0]);
    line("  address", seen.info[1] < 0x10000u ? seen.info[1] : seen.info[1] - (DWORD)base);
    dump("  page", base + PAGE - 48, 16, 3);
    dump("  surface", pixels, 20, 4);
    if (!escaped) {
        state();
        if (name[0] == 't') {
            textures();
        }
    }
}

static const struct {
    const char *name;
    void (*body)(void);
    /* ページの終わりから戻る大きさ。0 なら番地は `low`。 */
    DWORD back;
    DWORD low;
} CASES[] = {
    {"read.null", read_color, 0, 0},
    {"read.edge", read_color, 24, 0},
    {"read.split", read_color, 22, 0},
    {"read.bits", read_bits, 6, 0},
    {"read.nothing", read_nothing, 0, 0},
    {"draw.null", draw_color, 0, 0},
    {"draw.edge", draw_color, 24, 0},
    {"draw.split", draw_color, 22, 0},
    {"bitmap.null", draw_bits, 0, 0},
    {"bitmap.edge", draw_bits, 6, 0},
    {"bitmap.low", draw_bits, 0, 0x10},
    {"get.null", get_map, 0, 0},
    {"get.edge", get_map, 8, 0},
    {"set.null", set_map, 0, 0},
    {"set.edge", set_map, 8, 0},
    {"set.empty", set_empty_map, 0, 0},
    {"vertex.null", set_vertex, 0, 0},
    {"vertex.split", set_vertex, 12, 0},
    {"raster.null", set_raster, 0, 0},
    {"raster.split", set_raster, 12, 0},
    {"rect.from", draw_from, 4, 0},
    {"rect.to", draw_to, 4, 0},
    {"pattern.null", set_pattern, 0, 0},
    {"pattern.split", set_pattern, 126, 0},
    {"stipple.null", get_pattern, 0, 0},
    {"stipple.split", get_pattern, 126, 0},
    {"stipple.row", get_pattern, 124, 0},
    {"tex.image.null", texture_image, 0, 0},
    {"tex.image.low", texture_image, 0, 0x10},
    {"tex.image.split", texture_image, 22, 0},
    {"tex.rgb.low", texture_rgb, 0, 0x100},
    {"tex.bgr.low", texture_bgr, 0, 0x100},
    {"tex.bgra.low", texture_bgra, 0, 0x100},
    {"tex.red.low", texture_red, 0, 0x100},
    {"tex.gray.low", texture_gray, 0, 0x100},
    {"tex.short.low", texture_short, 0, 0x100},
    {"tex.float.low", texture_float, 0, 0x100},
    {"tex.packed.low", texture_packed, 0, 0x100},
    {"tex.index.low", texture_index, 0, 0x100},
    {"tex.bits.low", texture_bits, 0, 0x100},
    {"tex.swap.low", texture_swap, 0, 0x100},
    {"tex.kept.low", texture_kept, 0, 0x100},
    {"tex.plain.low", texture_plain, 0, 0x100},
    {"tex.scaled.low", texture_scaled, 0, 0x100},
    {"tex.line.low", texture_line, 0, 0x100},
    {"tex.coord.1d", coord_1d, 0, 0x100},
    {"tex.coord.1f", coord_1f, 0, 0x100},
    {"tex.coord.1i", coord_1i, 0, 0x100},
    {"tex.coord.1s", coord_1s, 0, 0x100},
    {"tex.coord.2d", coord_2d, 0, 0x100},
    {"tex.coord.2f", coord_2f, 0, 0x100},
    {"tex.coord.2i", coord_2i, 0, 0x100},
    {"tex.coord.2s", coord_2s, 0, 0x100},
    {"tex.coord.3d", coord_3d, 0, 0x100},
    {"tex.coord.3f", coord_3f, 0, 0x100},
    {"tex.coord.3i", coord_3i, 0, 0x100},
    {"tex.coord.3s", coord_3s, 0, 0x100},
    {"tex.coord.4d", coord_4d, 0, 0x100},
    {"tex.coord.4f", coord_4f, 0, 0x100},
    {"tex.coord.4i", coord_4i, 0, 0x100},
    {"tex.coord.4s", coord_4s, 0, 0x100},
    {"tex.part.null", texture_part, 0, 0},
    {"tex.part.split", texture_part, 22, 0},
    {"tex.read.null", texture_read, 0, 0},
    {"tex.read.split", texture_read, 22, 0},
    {"tex.names.null", texture_names, 0, 0},
    {"tex.names.split", texture_names, 8, 0},
    {"tex.drop.null", texture_drop, 0, 0},
    {"tex.drop.split", texture_drop, 8, 0},
    {"tex.weight.names", texture_weight_names, 8, 0},
    {"tex.weight.null", texture_weights, 0, 0},
    {"tex.weight.split", texture_weights, 8, 0},
    {"tex.resident.names", texture_resident_names, 8, 0},
    {"tex.resident.null", texture_resident, 0, 0},
    {"tex.resident.split", texture_resident, 2, 0},
    {"tex.border.null", texture_border, 0, 0},
    {"tex.border.split", texture_border, 12, 0},
    {"tex.filter.null", texture_filter, 0, 0},
    {"tex.unknown.null", texture_unknown, 0, 0},
    {"tex.border.get", texture_get_border, 12, 0},
    {"tex.level.null", texture_get_level, 0, 0},
    {"tex.color.split", texture_color, 12, 0},
    {"tex.color.get", texture_get_color, 12, 0},
    {"tex.plane.split", texture_plane, 24, 0},
    {"tex.plane.get", texture_get_plane, 24, 0},
    {"tex.coord.null", texture_place, 0, 0},
    {"tex.coord.split", texture_place, 12, 0},
};
#define COUNT (sizeof CASES / sizeof CASES[0])

static __declspec(noreturn) void child(DWORD number) {
    static const float first[] = {0.125f, 0.25f, 0.5f, 1.0f};
    DWORD back = CASES[number].back;
    HBITMAP bitmap;
    HDC dc;
    out = CreateFileA(SEEN, GENERIC_WRITE, 0, NULL, CREATE_ALWAYS, 0, NULL);
    base = VirtualAlloc(NULL, 2 * PAGE, MEM_RESERVE, PAGE_NOACCESS);
    VirtualAlloc(base, PAGE, MEM_COMMIT, PAGE_READWRITE);
    dc = gl_surface(32, FALSE, 5, 4, &bitmap, &pixels);
    pick(dc, PFD_DRAW_TO_BITMAP, 32, PFD_TYPE_RGBA, 8);
    line("made", (DWORD)wglMakeCurrent(dc, wglCreateContext(dc)));
    glDisable(GL_DITHER);
    glPixelMapfv(0xC76, 4, first);
    run(CASES[number].name, CASES[number].body, back == 0 ? (BYTE *)CASES[number].low : base + PAGE - back);
    CloseHandle(out);
    ExitProcess(7);
}

/* 子の書いたファイルを標準出力に写す。 */
static void copy(void) {
    static BYTE bytes[4096];
    DWORD count = 0;
    DWORD written;
    HANDLE file = CreateFileA(SEEN, GENERIC_READ, 0, NULL, OPEN_EXISTING, 0, NULL);
    ReadFile(file, bytes, sizeof bytes, &count, NULL);
    WriteFile(out, bytes, count, &written, NULL);
    CloseHandle(file);
    DeleteFileA(SEEN);
}

void entry(void) {
    static const char tail[] = "\" child ";
    static STARTUPINFOA startup;
    PROCESS_INFORMATION info;
    char command[600];
    const char *own = GetCommandLineA();
    DWORD end = length(own);
    DWORD i;
    if (end > 9 && own[end - 9] == ' ' && own[end - 8] == 'c' && own[end - 4] == 'd' && own[end - 3] == ' ') {
        child((DWORD)(own[end - 2] - 'A') * 16 + (DWORD)(own[end - 1] - 'A'));
    }
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    startup.cb = sizeof startup;
    command[0] = '"';
    for (i = 0; i < COUNT; i++) {
        DWORD last = 1 + GetModuleFileNameA(NULL, command + 1, 500);
        DWORD k;
        for (k = 0; tail[k] != 0; k++) {
            ((volatile char *)command)[last++] = tail[k];
        }
        command[last++] = (char)('A' + i / 16);
        command[last++] = (char)('A' + i % 16);
        command[last] = 0;
        if (!CreateProcessA(NULL, command, NULL, NULL, FALSE, 0, NULL, NULL, &startup, &info)) {
            line("create", GetLastError());
            continue;
        }
        WaitForSingleObject(info.process, INFINITE);
        CloseHandle(info.process);
        CloseHandle(info.thread);
        copy();
    }
    ExitProcess(42);
}
