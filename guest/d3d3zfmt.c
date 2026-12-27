/*
 * IDirect3D3::EnumZBufferFormats の、装置の GUID ごとの戻り値と形式の列。
 */
#include "ddpix.h"
#include "d3dim.h"

typedef HRESULT(WINAPI *ENUMZ)(void *, const void *, void *, void *);

static DWORD stop_after;
static DWORD visited;

static HRESULT WINAPI each(const DWORD *format, void *context) {
    DWORD i;
    put(" ");
    for (i = 0; i < 8; i++) {
        put(" ");
        put_hex(format[i]);
    }
    word("same", context == &visited);
    put("\r\n");
    visited++;
    return visited == stop_after ? 0 : 1;
}

void entry(void) {
    static const DWORD GUIDS[8][4] = {
        {0xa4665c60u, 0x11cf2673u, 0xaa001aa3u, 0x5633b900u}, {0x881949a1u, 0x11d0d6f3u, 0xa000ab89u, 0x299154c9u},
        {0x84e63de0u, 0x11cf46aau, 0x00006f81u, 0x6e1520c0u}, {0xf2086b20u, 0x11cf259fu, 0xaa001aa3u, 0x5633b900u},
        {0x50936643u, 0x11d113e9u, 0xa000aa89u, 0x294105c9u}, {0x8767df22u, 0x11d1baccu, 0xa0006989u, 0xa82906c9u},
        {0xf5049e78u, 0x11d24861u, 0xa00007a4u, 0xa82906c9u}, {0x12345678u, 0, 0, 0},
    };
    ENUMZ method;
    void *root;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d3zfmt: start\r\n");
    open_all(OLD);
    ((CALL3)SLOT(dd[1], 0))(dd[1], &D3DS[2].iid, &root);
    method = (ENUMZ)SLOT(root, 10);
    for (stop_after = 0; stop_after < 2; stop_after++) {
        for (i = 0; i < 8; i++) {
            visited = 0;
            word("guid", i);
            word("stop", stop_after);
            put("\r\n");
            word("hr", (DWORD)method(root, GUIDS[i], (void *)each, &visited));
            word("count", visited);
            put("\r\n");
        }
    }
    word("nocallback", (DWORD)method(root, GUIDS[0], NULL, &visited));
    put("\r\n");
    release(root);
    end_all();
    put("d3d3zfmt: exit\r\n");
    ExitProcess(42);
}
