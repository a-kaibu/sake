/*
 * D3DXLoadSurfaceFromFile{InMemory,A,W} と D3DXLoadSurfaceFromResource{A,W} (d3dx9_35.dll) が、画像を読んで面に何をするか。
 *
 * 自作の面 (d3dxsurface.h) に、画像の形式・矩形・フィルタ・引数の誤りを変えて読み込み、呼ばれた方法と、書かれた情報とバイトを書く。
 */
#include "d3dxsurface.h"
#include "d3dximages.h"
#include "d3dxpalettes.h"
#include "d3dxddss.h"
/* 塊の DDS の並びは、同じ名前の表を持つ別の見出しにある。 */
#define DDS_TWO DXT_TWO
#include "d3dxdxts.h"
#undef DDS_TWO

IMPORT HRESULT WINAPI D3DXLoadSurfaceFromFileInMemory(void *surface, const void *palette, const RECT *to, const void *data, DWORD size,
    const RECT *from, DWORD filter, DWORD key, DWORD *info);
IMPORT HRESULT WINAPI D3DXLoadSurfaceFromMemory(void *surface, const void *palette, const RECT *to, const void *pixels,
    DWORD format, DWORD pitch, const void *source_palette, const RECT *from, DWORD filter, DWORD key);
IMPORT HRESULT WINAPI D3DXLoadSurfaceFromFileA(void *surface, const void *palette, const RECT *to, const char *path, const RECT *from,
    DWORD filter, DWORD key, DWORD *info);
IMPORT HRESULT WINAPI D3DXLoadSurfaceFromFileW(void *surface, const void *palette, const RECT *to, const unsigned short *path,
    const RECT *from, DWORD filter, DWORD key, DWORD *info);
IMPORT HRESULT WINAPI D3DXLoadSurfaceFromResourceA(void *surface, const void *palette, const RECT *to, void *module, const char *name,
    const RECT *from, DWORD filter, DWORD key, DWORD *info);
IMPORT HRESULT WINAPI D3DXLoadSurfaceFromResourceW(void *surface, const void *palette, const RECT *to, void *module,
    const unsigned short *name, const RECT *from, DWORD filter, DWORD key, DWORD *info);
IMPORT void *WINAPI CreateFileA(const char *name, DWORD access, DWORD share, void *security, DWORD disposition, DWORD flags, void *model);
IMPORT int WINAPI WriteFile(void *file, const void *data, DWORD size, DWORD *written, void *overlapped);
IMPORT int WINAPI CloseHandle(void *handle);
IMPORT int WINAPI DeleteFileA(const char *name);
IMPORT DWORD WINAPI GetLastError(void);
IMPORT void WINAPI SetLastError(DWORD error);

#define DEFAULT_FILTER DEFAULT

static DWORD info[7];

static void start(const char *name) {
    DWORD i;
    for (i = 0; i < 7; i++) {
        info[i] = 0xBBBBBBBBu;
    }
    surface_of(A8R8G8B8, 8, 8);
    put(name);
    SetLastError(0);
}

static void finish(HRESULT hr) {
    DWORD error = GetLastError(), i;
    put(" info");
    for (i = 0; i < 7; i++) {
        put(" ");
        put_hex(info[i]);
    }
    put(" error ");
    put_hex(error);
    result(hr);
}

static void memory(const char *name, void *to_surface, const RECT *to, const void *data, DWORD size, const RECT *from, DWORD filter,
    DWORD key, DWORD *out_info) {
    start(name);
    finish(D3DXLoadSurfaceFromFileInMemory(to_surface, NULL, to, data, size, from, filter, key, out_info));
}

#define IMAGE(label, image) \
    memory(label ".default", surface, NULL, image, sizeof image, NULL, DEFAULT_FILTER, 0, info); \
    memory(label ".none", surface, NULL, image, sizeof image, NULL, NONE, 0, info)

static void formats(void) {
    IMAGE("bmp24", IMAGE_BMP24);
    IMAGE("bmp32", IMAGE_BMP32);
    IMAGE("bmp8", IMAGE_BMP8);
    IMAGE("png", IMAGE_PNG_RGBA);
    IMAGE("pngpal", PNG_PALT);
    IMAGE("png16", IMAGE_PNG_RGBA16);
    IMAGE("jpg", IMAGE_JPG_RGB);
    IMAGE("tga32", IMAGE_TGA2_32);
    IMAGE("tga16", IMAGE_TGA2_16);
    IMAGE("gif", IMAGE_GIF);
}

/* メモリの画素から読む版が、最後のエラーに何を残すか。 */
static void plain_memory(const char *name, void *to_surface, const RECT *to, DWORD filter) {
    static const BYTE pixels[4 * 4] = {1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16};
    RECT from = {0, 0, 2, 2};
    start(name);
    finish(D3DXLoadSurfaceFromMemory(to_surface, NULL, to, pixels, A8R8G8B8, 8, NULL, &from, filter, 0));
}

static void from_memory(void) {
    RECT wide = {0, 0, 9, 8};
    plain_memory("memory.plain", surface, NULL, NONE);
    plain_memory("memory.nosurface", NULL, NULL, NONE);
    plain_memory("memory.wide", surface, &wide, NONE);
    plain_memory("memory.filter0", surface, NULL, 0);
}

/* 透明度の桁が全て 0 の 16 bit と 32 bit の TGA と、一つだけ立つ 16 bit の TGA (2x2)。 */
static const BYTE TGA16_CLEAR[] = {0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 16, 0, 1, 36, 2, 72, 3, 108, 229, 0};
static const BYTE TGA16_CLEAR1[] = {0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 16, 1, 1, 36, 2, 72, 3, 108, 229, 0};
static const BYTE TGA16_ONE[] = {0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 16, 0, 1, 36, 2, 200, 3, 108, 229, 0};
static const BYTE TGA32_CLEAR[] = {0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 2, 0, 32, 8, 1, 2, 3, 0, 4, 5, 6, 0, 7, 8, 9, 0, 10, 11, 12, 0};

static void alphas(void) {
    IMAGE("tga16clear", TGA16_CLEAR);
    IMAGE("tga16clear1", TGA16_CLEAR1);
    IMAGE("tga16one", TGA16_ONE);
    IMAGE("tga32clear", TGA32_CLEAR);
}

static void compressed(void) {
    RECT inner = {1, 1, 3, 3};
    IMAGE("dds", DDS_ONE);
    IMAGE("ddsfull", DDS_FULL);
    IMAGE("dxt1", DDS_CHAIN1);
    memory("dxt1.inner", surface, NULL, DDS_CHAIN1, sizeof DDS_CHAIN1, &inner, NONE, 0, info);
    IMAGE("dxt3", DDS_CHAIN3);
    IMAGE("dxt5", DDS_CHAIN5);
}

static void rectangles(void) {
    static const unsigned char junk[16] = "junk junk junk";
    RECT inner = {1, 1, 3, 2}, outside = {0, 0, 100, 1}, empty = {1, 1, 1, 2}, flipped = {3, 0, 1, 1}, negative = {-1, 0, 2, 1};
    RECT place = {2, 3, 6, 7}, wide = {0, 0, 9, 8};
    memory("from.inner.none", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, &inner, NONE, 0, info);
    memory("from.inner.default", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, &inner, DEFAULT_FILTER, 0, info);
    memory("from.outside", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, &outside, NONE, 0, info);
    memory("from.empty", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, &empty, NONE, 0, info);
    memory("from.flipped", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, &flipped, NONE, 0, info);
    memory("from.negative", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, &negative, NONE, 0, info);
    memory("to.place.none", surface, &place, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, NONE, 0, info);
    memory("to.place.linear", surface, &place, IMAGE_BMP24, sizeof IMAGE_BMP24, &inner, LINEAR, 0, info);
    memory("to.wide", surface, &wide, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, NONE, 0, info);
    memory("key", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, NONE, 0xFF000000u, info);
    memory("key.png", surface, NULL, IMAGE_PNG_RGBA, sizeof IMAGE_PNG_RGBA, NULL, POINT, 0xFF000000u, info);
    memory("noinfo", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, NONE, 0, NULL);
    memory("nosurface", NULL, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, NONE, 0, info);
    memory("nodata", surface, NULL, NULL, sizeof IMAGE_BMP24, NULL, NONE, 0, info);
    memory("nosize", surface, NULL, IMAGE_BMP24, 0, NULL, NONE, 0, info);
    memory("junk", surface, NULL, junk, sizeof junk, NULL, NONE, 0, info);
    memory("short", surface, NULL, IMAGE_BMP24, 40, NULL, NONE, 0, info);
    memory("filter0", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, 0, 0, info);
    memory("filter6", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, 6, 0, info);
    memory("junk.filter6", surface, NULL, junk, sizeof junk, NULL, 6, 0, info);
    memory("junk.nosurface", NULL, NULL, junk, sizeof junk, NULL, NONE, 0, info);
    start("unknown");
    surface_of(99, 8, 8);
    finish(D3DXLoadSurfaceFromFileInMemory(surface, NULL, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, NONE, 0, info));
    desc_refusal = (HRESULT)0x8876086A;
    memory("desc", surface, NULL, IMAGE_BMP24, sizeof IMAGE_BMP24, NULL, NONE, 0, info);
    memory("desc.junk", surface, NULL, junk, sizeof junk, NULL, NONE, 0, info);
    desc_refusal = 0;
}

static const unsigned short PATH_W[] = {'s', 'a', 'k', 'e', '_', 'l', 'o', 'a', 'd', '.', 'b', 'm', 'p', 0};
static const unsigned short MISSING_W[] = {'n', 'o', 'n', 'e', 0};
#define PATH "sake_load.bmp"
#define EMPTY "sake_load.empty"

static void write(const char *path, const void *data, DWORD size) {
    void *handle = CreateFileA(path, 0x40000000, 0, NULL, 2, 0x80, NULL);
    DWORD written;
    WriteFile(handle, data, size, &written, NULL);
    CloseHandle(handle);
}

static void file_a(const char *name, void *to_surface, const char *path) {
    start(name);
    finish(D3DXLoadSurfaceFromFileA(to_surface, NULL, NULL, path, NULL, NONE, 0, info));
}

static void files(void) {
    void *held;
    write(PATH, IMAGE_BMP24, sizeof IMAGE_BMP24);
    write(EMPTY, "", 0);
    file_a("file.a", surface, PATH);
    start("file.w");
    finish(D3DXLoadSurfaceFromFileW(surface, NULL, NULL, PATH_W, NULL, NONE, 0, info));
    file_a("file.missing", surface, "none");
    start("file.missing.w");
    finish(D3DXLoadSurfaceFromFileW(surface, NULL, NULL, MISSING_W, NULL, NONE, 0, info));
    file_a("file.null", surface, NULL);
    file_a("file.empty", surface, EMPTY);
    file_a("file.nosurface", NULL, PATH);
    file_a("file.nosurface.missing", NULL, "none");
    held = CreateFileA(PATH, 0x40000000, 0, NULL, 3, 0x80, NULL);
    file_a("file.shared", surface, PATH);
    CloseHandle(held);
    DeleteFileA(PATH);
    DeleteFileA(EMPTY);
}

static void resource_a(const char *name, void *to_surface, const char *resource) {
    start(name);
    finish(D3DXLoadSurfaceFromResourceA(to_surface, NULL, NULL, NULL, resource, NULL, NONE, 0, info));
}

static void resources(void) {
    static const unsigned short pict[] = {'P', 'I', 'C', 'T', 0};
    resource_a("resource.data", surface, "DATA");
    resource_a("resource.bitmap", surface, "PICT");
    resource_a("resource.both", surface, "BOTH");
    resource_a("resource.junk", surface, "JUNK");
    resource_a("resource.missing", surface, "NONE");
    resource_a("resource.nosurface", NULL, "DATA");
    resource_a("resource.nosurface.missing", NULL, "NONE");
    start("resource.w");
    finish(D3DXLoadSurfaceFromResourceW(surface, NULL, NULL, NULL, pict, NULL, NONE, 0, info));
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    surface_setup();
    logging = 1;
    formats();
    rectangles();
    compressed();
    alphas();
    from_memory();
    files();
    resources();
    put("d3dxloadfile: end\r\n");
    ExitProcess(42);
}
