/*
 * 頂点と画素のシェーダーを据えることと読み戻し (d3d9 の SetVertexShader・GetVertexShader・SetPixelShader・GetPixelShader)。答えと、
 * シェーダーと装置の参照の数を書く。
 */
#include "d3d9guard.h"

static const DWORD PASS_VS[] = {
    0xFFFE0200u, 0x0200001Fu, 0x80000000u, 0x900F0000u, 0x02000001u, 0xC00F0000u, 0x90E40000u, 0x0000FFFFu,
};
static const DWORD PASS_PS[] = {
    0xFFFF0200u, 0x0200001Fu, 0x80000000u, 0xB00F0000u, 0x02000001u, 0x800F0000u, 0xB0E40000u, 0x02000001u, 0x800F0800u, 0x80E40000u, 0x0000FFFFu,
};

static void *vertex_shader(const DWORD *words) {
    void *made = NULL;
    DWORD hr = SLOT(CALL2, dev, DEVICE9_CREATE_VERTEX_SHADER)(dev, (DWORD)words, (DWORD)&made);
    if (hr != 0) {
        line(" vertex.failed", hr);
        return NULL;
    }
    return made;
}

static void *pixel_shader(const DWORD *words) {
    void *made = NULL;
    DWORD hr = SLOT(CALL2, dev, DEVICE9_CREATE_PIXEL_SHADER)(dev, (DWORD)words, (DWORD)&made);
    if (hr != 0) {
        line(" pixel.failed", hr);
        return NULL;
    }
    return made;
}

/* 据えることの答え、参照の数、読み戻し。`create` の種類のシェーダー。 */
static void binding(const char *name, void *made, DWORD set, DWORD get) {
    void *found = (void *)0xCCCCCCCCu;
    put(name);
    put("\r\n");
    line(" get.none", SLOT(CALL1, dev, get)(dev, (DWORD)&found));
    line(" found", (DWORD)found);
    line(" dev.refs", count_of(dev));
    SetLastError(1234);
    line(" set", SLOT(CALL1, dev, set)(dev, (DWORD)made));
    line(" error", GetLastError());
    line(" refs", count_of(made));
    line(" set.again", SLOT(CALL1, dev, set)(dev, (DWORD)made));
    line(" refs", count_of(made));
    line(" dev.refs", count_of(dev));
    line(" get", SLOT(CALL1, dev, get)(dev, (DWORD)&found));
    line(" same", found == made);
    line(" refs", count_of(made));
    d3d_release(" found.release", found);
    d3d_release(" made.release", made);
    line(" dev.refs", count_of(dev));
    found = (void *)0xCCCCCCCCu;
    line(" get.kept", SLOT(CALL1, dev, get)(dev, (DWORD)&found));
    line(" same", found == made);
    d3d_release(" found.release", found);
    line(" set.none", SLOT(CALL1, dev, set)(dev, 0));
    line(" dev.refs", count_of(dev));
    try_line(" get.null", dev, get, 1, 0, 0, 0, 0);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9bind: start\r\n");
    open_device(8, 8);
    binding("vertex", vertex_shader(PASS_VS), DEVICE9_SET_VERTEX_SHADER, DEVICE9_GET_VERTEX_SHADER);
    binding("pixel", pixel_shader(PASS_PS), DEVICE9_SET_PIXEL_SHADER, DEVICE9_GET_PIXEL_SHADER);
    close_device();
    put("d3d9bind: end\r\n");
    ExitProcess(42);
}
