/*
 * IDirect3D・2・3 の EnumDevices と FindDevice の、装置の名前・説明・能力の構造体の全部のバイト。
 */
#include "ddpix.h"
#include "d3dim.h"

/* IDirect3D の並びは Initialize の分だけ 2 と 3 からずれる。2 と 3 は FindDevice まで同じ並び。 */
#define LISTS(method) (version == 0 ? (*(const DIRECT3DVTBL *const *)root)->method : (*(const DIRECT3D3VTBL *const *)root)->method)

static DWORD stop_after;
static DWORD visited;

static void hex_of(const char *name, const DWORD *from) {
    DWORD i;
    put(" ");
    put(name);
    for (i = 0; i < from[0]; i++) {
        if (i % 4 == 0) {
            put(i % 32 == 0 ? "\r\n    " : " ");
        }
        digits(((const BYTE *)from)[i]);
    }
    put("\r\n");
}

static HRESULT WINAPI each(const GUID *guid, char *about, char *name, const DWORD *hal, const DWORD *hel, void *context) {
    word("guid", guid->data1);
    put(" ");
    put(name);
    put(" / ");
    put(about);
    word("same", context == &visited);
    put("\r\n");
    hex_of("hal", hal);
    hex_of("hel", hel);
    visited++;
    return visited == stop_after ? 0 : 1;
}

static void root_of(DWORD version) {
    void *root;
    DWORD search[23];
    DWORD found[2 + 4 + 126];
    static const DWORD SIZES[3] = {172, 204, 252};
    static const DWORD GUIDS[5][4] = {
        {0xa4665c60u, 0x11cf2673u, 0xaa001aa3u, 0x5633b900u}, {0x84e63de0u, 0x11cf46aau, 0x00006f81u, 0x6e1520c0u}, {0x881949a1u, 0x11d0d6f3u, 0xa000ab89u, 0x299154c9u}, {0xf2086b20u, 0x11cf259fu, 0xaa001aa3u, 0x5633b900u}, {0x12345678u, 0, 0, 0},
    };
    DWORD i;
    DWORD j;
    ((CALL3)SLOT(dd[version == 2 ? 1 : 3 - version], 0))(dd[version == 2 ? 1 : 3 - version], &D3DS[version].iid, &root);
    for (stop_after = 0; stop_after < 2; stop_after++) {
        visited = 0;
        put(D3DS[version].name);
        word("stop", stop_after);
        put("\r\n");
        word("hr", (DWORD)LISTS(enum_devices)(root, (void *)each, &visited));
        put("\r\n");
    }
    for (j = 0; j < 6; j++) {
        for (i = 0; i < 23; i++) {
            search[i] = 0;
        }
        for (i = 0; i < 132; i++) {
            found[i] = 0;
        }
        search[0] = 92;
        if (j < 5) {
            search[1] = 2;
            for (i = 0; i < 4; i++) {
                search[4 + i] = GUIDS[j][i];
            }
        }
        found[0] = 20 + 2 * SIZES[version];
        found[5] = found[5 + SIZES[version] / 4] = SIZES[version];
        put("find");
        word("which", j);
        word("hr", (DWORD)LISTS(find_device)(root, search, found));
        for (i = 1; i < 6; i++) {
            word("", found[i]);
        }
        put("\r\n");
    }
    release(root);
}

void entry(void) {
    DWORD version;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6lists: start\r\n");
    open_all(OLD);
    for (version = 0; version < 3; version++) {
        root_of(version);
    }
    end_all();
    put("d3d6lists: exit\r\n");
    ExitProcess(42);
}
