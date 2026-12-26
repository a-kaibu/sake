/*
 * D3D11_MAP_WRITE_NO_OVERWRITE の DYNAMIC の資源: バッファだけが写せて、テクスチャは写せない。
 */
#include "d3d11.h"

typedef DWORD(WINAPI *CREATE11)(void *device, const DWORD *desc, const INITIAL *data, void **out);
typedef DWORD(WINAPI *MAP11)(void *context, void *resource, DWORD sub, DWORD type, DWORD flags, void *out);

void entry(void) {
    static const DWORD LINE[8] = {8, 1, 1, 0x1C, 2, 8, 0x10000, 0};
    static const DWORD PLANE[11] = {8, 8, 1, 1, 0x1C, 1, 0, 2, 8, 0x10000, 0};
    static const DWORD VOLUME[9] = {4, 4, 4, 1, 0x1C, 2, 8, 0x10000, 0};
    static const DWORD BUFFER[6] = {64, 2, 8, 0x10000, 0, 0};
    static const struct { const DWORD *desc; DWORD slot; } CASES[] = {{BUFFER, 3}, {LINE, 4}, {PLANE, 5}, {VOLUME, 6}};
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_device();
    for (i = 0; i < 4; i++) {
        void *made = NULL;
        DWORD got[4];
        DWORD answer = SLOT(CREATE11, device, CASES[i].slot)(device, CASES[i].desc, NULL, &made);
        fill(got, sizeof got, 0xCC);
        put_value("make", answer);
        answer = SLOT(MAP11, context, 14)(context, made, 0, 5, 0, got);
        put_value("five", answer);
        put_value("data", got[0] != 0);
        put_words(got + 1, 3);
        done();
    }
    ExitProcess(42);
}
