/*
 * Direct2D の装置 (ID2D1Device) の縦断シナリオ。作るときの値の組み合わせの答え、照会、参照の数を書く。
 */
#include "d2ddevice.h"

typedef unsigned long long(WINAPI *CALL_LONG)(void *self);

/* テクスチャのメモリの上限 (64 ビット)。 */
static void memory(const char *name, void *device) {
    unsigned long long bytes = SLOT(CALL_LONG, device, D2D_DEVICE_GET_MAXIMUM_TEXTURE_MEMORY)(device);
    DWORD got[2];
    got[0] = (DWORD)bytes;
    got[1] = (DWORD)(bytes >> 32);
    words(name, got, 2);
}

/* 装置の作り方: 作る関数と方法、記述の値。 */
static void devices(void) {
    static const DWORD properties[][3] = {{0, 0, 0}, {1, 0, 0}, {2, 0, 0}, {0, 1, 0}, {0, 3, 0}, {0, 4, 0}, {0, 0, 1}, {0, 0, 2}, {0, 0, 4}};
    static const DWORD limits[][2] = {{0, 0}, {0x1000000, 0}, {0xFFFFFFFFu, 0xFFFFFFFFu}, {0, 1}};
    void *made = UNTOUCHED;
    DWORD i, hr, alone = references(dxgi);
    line("dxgi.refs", alone);
    hr = D2D1CreateDevice(dxgi, NULL, &made);
    made_line("device", hr, &made);
    if (hr == 0) {
        line("device.refs", references(made));
        line("device.dxgi.held", references(dxgi) > alone);
        all_faces("device", made);
        part("device.factory", made, D2D_DEVICE_GET_FACTORY, factory);
        release_line("device.release", made);
        line("released.dxgi.refs", references(dxgi));
    }
    for (i = 0; i < sizeof properties / sizeof properties[0]; i++) {
        made = UNTOUCHED;
        words("properties", properties[i], 3);
        hr = D2D1CreateDevice(dxgi, properties[i], &made);
        made_line("device", hr, &made);
        if (hr == 0) {
            release_line("device.release", made);
        }
    }
    /* テクスチャのメモリの上限と、使っていない資源を捨てること。 */
    D2D1CreateDevice(dxgi, NULL, &made);
    memory("memory", made);
    for (i = 0; i < 4; i++) {
        SLOT(CALL2, made, D2D_DEVICE_SET_MAXIMUM_TEXTURE_MEMORY)(made, limits[i][0], limits[i][1]);
        memory("memory.set", made);
    }
    SLOT(CALL1, made, D2D_DEVICE_CLEAR_RESOURCES)(made, 0);
    SLOT(CALL1, made, D2D_DEVICE_CLEAR_RESOURCES)(made, 1000);
    memory("memory.cleared", made);
    release_line("memory.release", made);
    made = UNTOUCHED;
    hr = SLOT(CALL2, factory, FACTORY1_CREATE_DEVICE)(factory, (DWORD)dxgi, (DWORD)&made);
    made_line("factory.device", hr, &made);
    if (hr == 0) {
        line("factory.device.refs", references(made));
        line("factory.refs", references(factory));
        part("factory.device.factory", made, D2D_DEVICE_GET_FACTORY, factory);
        release_line("factory.device.release", made);
        line("factory.refs", references(factory));
    }
}

void entry(void) {
    void *made = UNTOUCHED;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d2ddevice: start\r\n");
    line("factory", D2D1CreateFactory(0, d2d_faces[2].iid, NULL, &factory));
    device_start(0);
    made_line("plain device", D2D1CreateDevice(dxgi, NULL, &made), &made);
    device_end();
    device_start(BGRA_SUPPORT);
    devices();
    device_end();
    target_end("d2ddevice");
    ExitProcess(42);
}
