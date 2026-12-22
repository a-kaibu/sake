/*
 * Direct3D 5・6 の装置を作った直後の描画の状態・光の状態・テクスチャの段の状態と、書いた後に読んだ値。
 */
#include "d3d6.h"

int _fltused = 0;

typedef HRESULT(WINAPI *READ)(void *self, DWORD state, DWORD *value);
typedef HRESULT(WINAPI *WRITE)(void *self, DWORD state, DWORD value);
typedef HRESULT(WINAPI *READ_STAGE)(void *self, DWORD stage, DWORD state, DWORD *value);

static void state_of(const char *name, DWORD slot, DWORD state) {
    DWORD value = 0x5a5a5a5au;
    HRESULT hr = ((READ)SLOT(device, slot))(device, state, &value);
    put(name);
    word("state", state);
    word("hr", (DWORD)hr);
    word("value", value);
    put("\r\n");
}

static void written(const char *name, DWORD set, DWORD get, DWORD state, DWORD value) {
    DWORD read = 0x5a5a5a5au;
    put(name);
    word("state", state);
    word("set", value);
    word("hr", (DWORD)((WRITE)SLOT(device, set))(device, state, value));
    word("hr", (DWORD)((READ)SLOT(device, get))(device, state, &read));
    word("value", read);
    put("\r\n");
}

static void caps(void) {
    static const DWORD SIZES[4] = {172, 204, 252, 100};
    DWORD hal[64];
    DWORD hel[64];
    DWORD i;
    DWORD k;
    for (k = 0; k < 4; k++) {
        for (i = 0; i < 64; i++) {
            hal[i] = hel[i] = 0x5a5a5a5au;
        }
        hal[0] = hel[0] = SIZES[k];
        put("caps");
        word("size", SIZES[k]);
        word("hr", (DWORD)((HRESULT(WINAPI *)(void *, void *, void *))SLOT(device, 3))(device, hal, hel));
        words(hal, 64);
        put("\r\n   ");
        words(hel, 64);
        put("\r\n");
    }
}

static void version_of(DWORD version) {
    static const DWORD LIGHTS[][2] = {{2, 0x00102030}, {3, 1}, {3, 2}, {4, 1}, {4, 3}, {4, 0}, {5, 0x3f000000}, {6, 0x40000000}, {7, 0x3e800000}, {8, 0}, {8, 1}, {1, 0}};
    static const DWORD RENDERS[][2] = {{1, 0}, {8, 2}, {9, 1}, {14, 0}, {17, 3}, {18, 2}, {19, 5}, {20, 6}, {21, 1}, {21, 3}, {22, 1}, {23, 1}, {24, 0x80}, {25, 5}, {27, 1}, {28, 1}, {34, 0x00123456}, {35, 3}, {36, 0x3f000000}, {41, 1}};
    DWORD i;
    DWORD k;
    open_version(version, 16);
    put(at->name);
    put("\r\n");
    caps();
    for (i = 1; i <= 50; i++) {
        state_of("render", at->get_state, i);
    }
    for (i = 128; i <= 151; i++) {
        state_of("render", at->get_state, i);
    }
    for (i = 1; i <= 8; i++) {
        state_of("light", at->get_light, i);
    }
    if (version == 1) {
        for (k = 0; k < 8; k++) {
            put("stage");
            word("of", k);
            for (i = 1; i <= 24; i++) {
                DWORD value = 0x5a5a5a5au;
                HRESULT hr = ((READ_STAGE)SLOT(device, 39))(device, k, i, &value);
                put(" ");
                put_hex((DWORD)hr);
                put(":");
                put_hex(value);
            }
            put("\r\n");
        }
    }
    for (i = 0; i < sizeof LIGHTS / sizeof LIGHTS[0]; i++) {
        written("light", at->set_light, at->get_light, LIGHTS[i][0], LIGHTS[i][1]);
    }
    for (i = 0; i < sizeof RENDERS / sizeof RENDERS[0]; i++) {
        written("render", at->set_state, at->get_state, RENDERS[i][0], RENDERS[i][1]);
    }
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6state: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6state: exit\r\n");
    ExitProcess(42);
}
