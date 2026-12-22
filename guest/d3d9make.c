/*
 * 頂点とピクセルのシェーダーの作成の縦断シナリオ (d3d9 の CreateVertexShader・CreatePixelShader と、作ったシェーダーの GetFunction・
 * GetDevice)。体験版 4907 は起動で vs_1_1・vs_2_0・ps_1_1・ps_2_0 を作り、D3DX が GetFunction で読み戻す。
 *
 * d3d9shaders.h の全ての列を作り、答えと、作れたものは読み戻した語が渡した語と同じかを書く。続けて参照の数、足りない大きさの
 * GetFunction、NULL の列、もう一方の種類の列を測る。
 */
#include "d3d9target.h"
#include "d3d9shaders.h"

static DWORD words[2048];
static DWORD copied[2048];

/* 命令の列 `code` を続けた語にして `at` 番から置き、次の番号を返す。 */
static DWORD flat(const DWORD *code, DWORD at) {
    DWORD i;
    while (*code != 0) {
        for (i = 1; i <= *code; i++) {
            words[at++] = code[i];
        }
        code += 1 + *code;
    }
    return at;
}

/* `words` の版の種類のシェーダーを作る。 */
static void *make(const char *name) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD slot = words[0] >> 16 == 0xFFFEu ? DEVICE9_CREATE_VERTEX_SHADER : DEVICE9_CREATE_PIXEL_SHADER;
    line(name, SLOT(CALL2, dev, slot)(dev, (DWORD)words, (DWORD)&made));
    if (made == NULL || made == (void *)0xCCCCCCCCu) {
        line(" made", (DWORD)made);
        return NULL;
    }
    return made;
}

/* 作ったシェーダーの語が `count` 個の `words` と同じか。 */
static void compare(void *made, DWORD count) {
    DWORD size = sizeof copied;
    DWORD i, same = 1;
    line(" function", SLOT(CALL2, made, VERTEXSHADER9_GET_FUNCTION)(made, (DWORD)copied, (DWORD)&size));
    line(" size", size == 4 * count ? 1u : size);
    for (i = 0; i < count; i++) {
        same &= copied[i] == words[i];
    }
    line(" same", same);
}

static void each(const char *name, DWORD count) {
    void *made = make(name);
    if (made != NULL) {
        compare(made, count);
        d3d_release(" release", made);
    }
}

/* 一つのシェーダーの参照の数と、GetDevice・GetFunction の細かい答え。 */
static void details(const char *name, const DWORD *code) {
    void *found = NULL;
    void *second;
    DWORD size;
    DWORD count = flat(code, 0);
    void *made;
    put(name);
    put("\r\n");
    line(" dev.refs", count_of(dev));
    SetLastError(1234);
    made = make(" made");
    line(" error", GetLastError());
    line(" refs", count_of(made));
    line(" dev.refs", count_of(dev));
    second = make(" again");
    line(" apart", (DWORD)(made != second));
    d3d_release(" again.release", second);
    line(" device", SLOT(CALL1, made, VERTEXSHADER9_GET_DEVICE)(made, (DWORD)&found));
    line(" device.same", (DWORD)(found == dev));
    line(" dev.refs", count_of(dev));
    d3d_release(" device.release", found);
    line(" device.null", SLOT(CALL1, made, VERTEXSHADER9_GET_DEVICE)(made, 0));
    size = 0xCCCCCCCCu;
    line(" function.size", SLOT(CALL2, made, VERTEXSHADER9_GET_FUNCTION)(made, 0, (DWORD)&size));
    line(" size", size);
    line(" count", 4 * count);
    size = 4 * count - 4;
    copied[0] = 0xCCCCCCCCu;
    line(" function.short", SLOT(CALL2, made, VERTEXSHADER9_GET_FUNCTION)(made, (DWORD)copied, (DWORD)&size));
    line(" size", size);
    line(" copied", copied[0]);
    line(" function.null", SLOT(CALL2, made, VERTEXSHADER9_GET_FUNCTION)(made, (DWORD)copied, 0));
    line(" error", GetLastError());
    line(" addref", SLOT(CALL0, made, D3D9_ADD_REF)(made));
    d3d_release(" release", made);
    d3d_release(" release", made);
    line(" dev.refs", count_of(dev));
}

/* コメントのある ps_2_0。 */
static const DWORD COMMENTED[] = {
    1, 0xFFFF0200u, 3, 0x0002FFFEu, 0x42415443u, 0x0000FFFFu, 3, 0x02000001u, 0x800F0800u, 0xA0E40000u, 1, 0x0000FFFFu, 0,
};

void entry(void) {
    DWORD i, k, count;
    void *made;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9make: start\r\n");
    open_device(64, 64);
    for (i = 0; i < SHADER_COUNT; i++) {
        each(SHADERS[i].name, flat(SHADERS[i].code, 0));
    }
    for (i = 0; i < LONG_COUNT; i++) {
        count = flat(LONG_SHADERS[i].head, 0);
        for (k = 0; k < LONG_SHADERS[i].times; k++) {
            count = flat(LONG_SHADERS[i].body, count);
        }
        each(LONG_SHADERS[i].name, flat(LONG_SHADERS[i].tail, count));
    }
    details("vertex", loop_vs20);
    details("pixel", wide_ps20);
    details("pixel11", modulate_ps11);
    details("commented", COMMENTED);
    flat(loop_vs20, 0);
    made = (void *)0xCCCCCCCCu;
    line("pixel.of.vertex", SLOT(CALL2, dev, DEVICE9_CREATE_PIXEL_SHADER)(dev, (DWORD)words, (DWORD)&made));
    line("made", (DWORD)made);
    flat(wide_ps20, 0);
    line("vertex.of.pixel", SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_SHADER)(dev, (DWORD)words, (DWORD)&made));
    line("made", (DWORD)made);
    line("vertex.null", SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_SHADER)(dev, 0, (DWORD)&made));
    line("pixel.null", SLOT(CALL2, dev, DEVICE9_CREATE_PIXEL_SHADER)(dev, 0, (DWORD)&made));
    line("made", (DWORD)made);
    close_device();
    put("d3d9make: end\r\n");
    ExitProcess(42);
}
