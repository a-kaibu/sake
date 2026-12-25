/*
 * DXGI の差し替えの鎖の裏の面に描く Direct2D の縦断シナリオ。裏の面への作り方の答え、参照の数、描いた画素、鎖の大きさの変更を書く。
 */
#include "d2ddevice.h"

/* IDXGIDevice::GetAdapter・IDXGIObject::GetParent・IDXGIFactory2::CreateSwapChainForHwnd・IDXGISwapChain の番号。 */
#define DXGI_GET_ADAPTER 7
#define DXGI_GET_PARENT 6
#define DXGI_CREATE_CHAIN_FOR_HWND 15
#define CHAIN_PRESENT 8
#define CHAIN_GET_BUFFER 9
#define CHAIN_RESIZE 13

static const DWORD iid_dxgi_factory2[4] = {0x50C83A1Cu, 0x4C48E072u, 0x3036B087u, 0xD0A636FAu};
static const DWORD iid_texture_2d[4] = {0x6F15AAF2u, 0x4E89D208u, 0x9548B49Au, 0x9C4FD335u};
static void *maker;

/* 裏の面を、描く先の鎖の番号 0 から取り出す。 */
static void *buffer(void *chain, const DWORD *iid) {
    void *got = NULL;
    SLOT(CALL3, chain, CHAIN_GET_BUFFER)(chain, 0, (DWORD)iid, (DWORD)&got);
    return got;
}

static void *chain_new(DWORD effect, DWORD buffers, DWORD usage) {
    DWORD desc[12] = {16, 8, BGRA, 0, 1, 0, 0, 0, 0, 0, 0, 0};
    void *made = NULL;
    desc[6] = usage;
    desc[7] = buffers;
    desc[9] = effect;
    line("chain", SLOT(CALL6, maker, DXGI_CREATE_CHAIN_FOR_HWND)(maker, (DWORD)d3d, (DWORD)window, (DWORD)desc, 0, 0, (DWORD)&made));
    return made;
}

/* 裏の面の画素。 */
static void pixels(const char *name, void *chain) {
    void *texture = buffer(chain, iid_texture_2d);
    texture_rows(name, texture, 16, 8, BGRA);
    SLOT(CALL0, texture, D3D9_RELEASE)(texture);
}

static void painted(const char *name, void *target) {
    static const DWORD back[4] = {0x3E800000u, HALF, 0x3F400000u, ONE};
    static const DWORD ink[4] = {ONE, HALF, ZERO, HALF};
    static const DWORD rect[4] = {ONE, ONE, FOUR, 0x40200000u};
    void *brush = UNTOUCHED;
    SLOT(CALL3, target, TARGET_CREATE_SOLID_COLOR_BRUSH)(target, (DWORD)ink, 0, (DWORD)&brush);
    begin(target);
    SLOT(CALL1, target, TARGET_CLEAR)(target, (DWORD)back);
    SLOT(CALL2, target, TARGET_FILL_RECTANGLE)(target, (DWORD)rect, (DWORD)brush);
    line(name, end(target));
    release_line("  brush.release", brush);
}

static void resize(const char *name, void *chain) {
    line(name, SLOT(CALL5, chain, CHAIN_RESIZE)(chain, 0, 0, 0, 0, 0));
}

/* 工場の描画先と、直接の文脈。 */
static void straight(void *chain) {
    static const DWORD properties[][7] = {
        {0, 0, PREMULTIPLIED, 0, 0, 0, 0}, {0, 0, 3, 0, 0, 0, 0}, {0, 0, 0, 0, 0, 0, 0},
    };
    void *surface = buffer(chain, iid_dxgi_surface), *made;
    DWORD i, hr;
    line("surface.refs", references(surface));
    line("chain.refs", references(chain));
    for (i = 0; i < sizeof properties / sizeof properties[0]; i++) {
        made = UNTOUCHED;
        words("straight", properties[i], 7);
        hr = SLOT(CALL3, factory, FACTORY_CREATE_DXGI_SURFACE_RENDER_TARGET)(factory, (DWORD)surface, (DWORD)properties[i], (DWORD)&made);
        made_line("target", hr, &made);
        if (hr == 0) {
            structure("  format", made, TARGET_GET_PIXEL_FORMAT, 2);
            structure("  size", made, TARGET_GET_SIZE, 2);
            line("  surface.refs", references(surface));
            line("  chain.refs", references(chain));
            painted("  draw", made);
            pixels("  draw", chain);
            line("  present", SLOT(CALL2, chain, CHAIN_PRESENT)(chain, 0, 0));
            resize("  resize.held", chain);
            release_line("  release", made);
        }
    }
    made = UNTOUCHED;
    hr = D2D1CreateDeviceContext(surface, NULL, &made);
    made_line("context", hr, &made);
    if (hr == 0) {
        context_state("  state", made);
        line("  surface.refs", references(surface));
        line("  chain.refs", references(chain));
        painted("  draw", made);
        pixels("  draw", chain);
        release_line("  release", made);
    }
    line("surface.left", references(surface));
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
}

/* 文脈の面のビットマップ。 */
static void bitmaps(void *chain, void *context) {
    static const DWORD properties[][6] = {
        {BGRA, PREMULTIPLIED, 0, 0, 3, 0}, {BGRA, 3, 0, 0, 3, 0}, {BGRA, PREMULTIPLIED, 0, 0, 1, 0},
    };
    void *surface = buffer(chain, iid_dxgi_surface), *made;
    DWORD i;
    made = shared("default", context, surface, NULL);
    if (made != NULL) {
        bitmap_state("  state", made);
        line("  surface.refs", references(surface));
        line("  chain.refs", references(chain));
        release_line("  release", made);
    }
    for (i = 0; i < sizeof properties / sizeof properties[0]; i++) {
        words("bitmap", properties[i], 6);
        made = shared("bitmap.made", context, surface, properties[i]);
        if (made != NULL) {
            bitmap_state("  state", made);
            SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, (DWORD)made);
            painted("  draw", context);
            pixels("  draw", chain);
            line("  present", SLOT(CALL2, chain, CHAIN_PRESENT)(chain, 0, 0));
            resize("  resize.target", chain);
            SLOT(CALL1, context, CONTEXT_SET_TARGET)(context, 0);
            resize("  resize.bitmap", chain);
            release_line("  release", made);
        }
    }
    line("surface.left", references(surface));
    SLOT(CALL0, surface, D3D9_RELEASE)(surface);
    resize("resize.free", chain);
}

void entry(void) {
    static const DWORD kinds[][3] = {{0, 1, 0x30}, {0, 2, 0x30}};
    void *adapter = NULL, *device, *context;
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    target_start_at("d2dchain", 20, 30, 16, 8);
    device_start(BGRA_SUPPORT);
    SLOT(CALL1, dxgi, DXGI_GET_ADAPTER)(dxgi, (DWORD)&adapter);
    SLOT(CALL2, adapter, DXGI_GET_PARENT)(adapter, (DWORD)iid_dxgi_factory2, (DWORD)&maker);
    device = NULL;
    SLOT(CALL2, factory, FACTORY1_CREATE_DEVICE)(factory, (DWORD)dxgi, (DWORD)&device);
    context = context_new(device, 0);
    for (i = 0; i < sizeof kinds / sizeof kinds[0]; i++) {
        void *chain;
        words("kind", kinds[i], 3);
        chain = chain_new(kinds[i][0], kinds[i][1], kinds[i][2]);
        if (chain == NULL) {
            continue;
        }
        straight(chain);
        bitmaps(chain, context);
        release_line("chain.release", chain);
    }
    release_line("context.release", context);
    release_line("device.release", device);
    SLOT(CALL0, maker, D3D9_RELEASE)(maker);
    SLOT(CALL0, adapter, D3D9_RELEASE)(adapter);
    device_end();
    target_end("d2dchain");
    ExitProcess(42);
}
