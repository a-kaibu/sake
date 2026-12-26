/*
 * D3DXGetImageInfoFromFileInMemory (d3dx9_35.dll)。
 *
 * d3dximages.h の画像を渡し、答えと D3DXIMAGE_INFO の 7 語 (幅・高さ・奥行き・段・形式・資源の種類・ファイルの形式) を書く。
 * 同じ画像を途中で切った長さでも測る。欄は先に 0xcccccccc で埋め、書かれない欄を分かるようにする。
 */
#include "out.h"
#include "guard.h"
#include "d3dximages.h"

typedef long HRESULT;

IMPORT HRESULT WINAPI D3DXGetImageInfoFromFileInMemory(const void *data, DWORD size, DWORD *info);

static void probe(const char *name, const void *data, DWORD size) {
    DWORD info[7], i;
    HRESULT result;
    for (i = 0; i < 7; i++) {
        info[i] = 0xcccccccc;
    }
    result = D3DXGetImageInfoFromFileInMemory(data, size, info);
    put(name);
    put(" ");
    put_hex(size);
    put(" ");
    put_hex((DWORD)result);
    for (i = 0; i < 7; i++) {
        put(" ");
        put_hex(info[i]);
    }
    put("\r\n");
}

void entry(void) {
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3dximage: start\r\n");
    for (i = 0; i < sizeof IMAGES / sizeof IMAGES[0]; i++) {
        const struct image *image = &IMAGES[i];
        probe(image->name, image->bytes, image->size);
        probe(image->name, image->bytes, image->size - 1);
        probe(image->name, image->bytes, image->size / 2);
        probe(image->name, image->bytes, image->size < 20 ? image->size : 20);
    }
    probe("null", NULL, 100);
    probe("empty", IMAGES[0].bytes, 0);
    line("no_info", (DWORD)D3DXGetImageInfoFromFileInMemory(IMAGES[0].bytes, IMAGES[0].size, NULL));
    line("no_info_junk", (DWORD)D3DXGetImageInfoFromFileInMemory("junk", 4, NULL));
    put("d3dximage: end\r\n");
    ExitProcess(42);
}
