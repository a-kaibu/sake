/*
 * Direct3D 9 のスワップチェーンと深度の面の規則 (d3d9): GetSwapChain・CreateAdditionalSwapChain と IDirect3DSwapChain9 の全ての方法、
 * 裏の面の持ち主、CreateDepthStencilSurface・SetDepthStencilSurface、参照の数。
 */
#include "d3d9guard.h"

typedef struct {
    DWORD a, b, c, d;
} UUID;

static const UUID IID_UNKNOWN = {0x00000000u, 0x00000000u, 0x000000C0u, 0x46000000u};
static const UUID IID_DEVICE = {0xD0223B96u, 0x43FDBF7Au, 0x3BA4BD92u, 0xEBB9820Du};
static const UUID IID_RESOURCE = {0x05EEC05Du, 0x43628F7Du, 0xBAD199B9u, 0x04C757F3u};
static const UUID IID_SURFACE = {0x0CFBAF3Au, 0x429A9FF6u, 0x79A2B399u, 0x9BB8F86Au};
static const UUID IID_SWAPCHAIN = {0x794950F2u, 0x458AADFCu, 0xA1105E90u, 0x3B500B0Bu};

static DWORD what(void *made) {
    return made == NULL ? 0u : (made == (void *)0xCCCCCCCCu ? 2u : 1u);
}

static void query(const char *name, void *object, const UUID *iid) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD words[2];
    DWORD hr = SLOT(CALL2, object, 0)(object, (DWORD)iid, (DWORD)&made);
    words[0] = what(made);
    words[1] = made == object;
    d3d_words(name, hr, words, 2);
    if (hr == 0) {
        d3d_release(" release", made);
    }
}

static void container(const char *name, void *surface, const UUID *iid, void *chain) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD words[3];
    DWORD hr = SLOT(CALL2, surface, SURFACE9_GET_CONTAINER)(surface, (DWORD)iid, (DWORD)&made);
    words[0] = what(made);
    words[1] = made == chain;
    words[2] = made == dev;
    d3d_words(name, hr, words, 3);
    if (hr == 0) {
        d3d_release(" release", made);
    }
}

/* PresentParameters の語のうち、窓の番地は窓と同じかだけを書く。 */
static void parameters(const char *name, DWORD hr, DWORD *words) {
    words[7] = words[7] == (DWORD)window;
    d3d_words(name, hr, words, 14);
}

static void chain_facts(void *chain) {
    DWORD words[14];
    void *made;
    void *back[3];
    DWORD i, kind;
    query(" unknown", chain, &IID_UNKNOWN);
    query(" chain", chain, &IID_SWAPCHAIN);
    query(" device", chain, &IID_DEVICE);
    query(" resource", chain, &IID_RESOURCE);
    query(" surface", chain, &IID_SURFACE);
    line(" chain.refs", count_of(chain));
    line(" dev.refs", count_of(dev));
    made = (void *)0xCCCCCCCCu;
    line(" get.device", SLOT(CALL1, chain, SWAPCHAIN9_GET_DEVICE)(chain, (DWORD)&made));
    line(" device.same", made == dev);
    d3d_release(" device.release", made);
    try_line(" get.device.null", chain, SWAPCHAIN9_GET_DEVICE, 1, 0, 0, 0, 0);
    d3d_fill(words, 14, 0xCCCCCCCCu);
    parameters(" parameters", SLOT(CALL1, chain, SWAPCHAIN9_GET_PRESENT_PARAMETERS)(chain, (DWORD)words), words);
    try_line(" parameters.null", chain, SWAPCHAIN9_GET_PRESENT_PARAMETERS, 1, 0, 0, 0, 0);
    d3d_fill(words, 14, 0xCCCCCCCCu);
    i = SLOT(CALL1, chain, SWAPCHAIN9_GET_DISPLAY_MODE)(chain, (DWORD)words);
    d3d_words(" mode", i, words, 5);
    for (kind = 0; kind < 4; kind++) {
        for (i = 0; i < 3; i++) {
            back[i] = (void *)0xCCCCCCCCu;
            words[0] = SLOT(CALL3, chain, SWAPCHAIN9_GET_BACK_BUFFER)(chain, i, kind, (DWORD)&back[i]);
            words[1] = what(back[i]);
            words[2] = back[i] == target;
            d3d_words(" back", kind << 16 | i, words, 3);
            if (words[0] == 0) {
                line("  chain.refs", count_of(chain));
                line("  dev.refs", count_of(dev));
                line("  refs", count_of(back[i]));
                if (kind == 0) {
                    d3d_fill(words, 14, 0xCCCCCCCCu);
                    words[8] = SLOT(CALL1, back[i], SURFACE9_GET_DESC)(back[i], (DWORD)words);
                    d3d_words("  desc", words[8], words, 8);
                    container("  container.chain", back[i], &IID_SWAPCHAIN, chain);
                    container("  container.device", back[i], &IID_DEVICE, chain);
                    container("  container.unknown", back[i], &IID_UNKNOWN, chain);
                    container("  container.resource", back[i], &IID_RESOURCE, chain);
                }
                d3d_release("  release", back[i]);
            }
        }
    }
    try_line(" back.null", chain, SWAPCHAIN9_GET_BACK_BUFFER, 3, 0, 0, 0, 0);
    line(" chain.refs", count_of(chain));
    line(" dev.refs", count_of(dev));
}

/* 面 `surface` を色で塗り、写した SYSTEMMEM の面の左上の語。 */
static void paint_and_read(const char *name, void *surface, DWORD color, void *into) {
    DWORD words[2];
    DWORD locked[2] = {0, 0};
    words[0] = SLOT(CALL3, dev, DEVICE9_COLOR_FILL)(dev, (DWORD)surface, 0, color);
    words[1] = SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET_DATA)(dev, (DWORD)surface, (DWORD)into);
    d3d_words(name, 0, words, 2);
    if (words[1] == 0 && SLOT(CALL3, into, SURFACE9_LOCK_RECT)(into, (DWORD)locked, 0, 0x10) == 0) {
        line(" pixel", *(DWORD *)locked[1]);
        SLOT(CALL0, into, SURFACE9_UNLOCK_RECT)(into);
    }
}

static void additional(const char *name, DWORD cx, DWORD cy, DWORD format, DWORD count, DWORD swap, DWORD hwnd, DWORD windowed, DWORD depth) {
    DWORD words[14];
    void *chain = (void *)0xCCCCCCCCu;
    DWORD hr;
    d3d_fill(words, 14, 0);
    words[0] = cx;
    words[1] = cy;
    words[2] = format;
    words[3] = count;
    words[6] = swap;
    words[7] = hwnd;
    words[8] = windowed;
    words[9] = depth != 0;
    words[10] = depth;
    hr = SLOT(CALL2, dev, DEVICE9_CREATE_ADDITIONAL_SWAP_CHAIN)(dev, (DWORD)words, (DWORD)&chain);
    put("additional.");
    line(name, hr);
    line(" out", what(chain));
    words[7] = words[7] == 0 ? 0u : (words[7] == (DWORD)window ? 1u : 2u);
    d3d_words(" given", 0, words, 14);
    line(" dev.chains", SLOT(CALL0, dev, DEVICE9_GET_NUMBER_OF_SWAP_CHAINS)(dev));
    if (hr == 0) {
        line(" dev.refs", count_of(dev));
        d3d_fill(words, 14, 0xCCCCCCCCu);
        parameters(" parameters", SLOT(CALL1, chain, SWAPCHAIN9_GET_PRESENT_PARAMETERS)(chain, (DWORD)words), words);
        d3d_release(" release", chain);
        line(" dev.refs", count_of(dev));
    }
}

static void *depth_surface(DWORD cx, DWORD cy, DWORD format, DWORD sample, DWORD quality, DWORD discard) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD words[8];
    DWORD hr = SLOT(CALL8, dev, DEVICE9_CREATE_DEPTH_STENCIL_SURFACE)(dev, cx, cy, format, sample, quality, discard, (DWORD)&made, 0);
    put("depth.");
    put_hex(cx);
    put(".");
    put_hex(cy);
    put(".");
    put_hex(format);
    put(".");
    put_hex(sample);
    put(".");
    put_hex(discard);
    line("", hr);
    line(" out", what(made));
    if (hr != 0) {
        return NULL;
    }
    d3d_fill(words, 8, 0xCCCCCCCCu);
    hr = SLOT(CALL1, made, SURFACE9_GET_DESC)(made, (DWORD)words);
    d3d_words(" desc", hr, words, 8);
    line(" dev.refs", count_of(dev));
    container(" container", made, &IID_DEVICE, dev);
    return made;
}

static void current_depth(const char *name, void *expected) {
    void *made = (void *)0xCCCCCCCCu;
    DWORD words[2];
    DWORD hr = SLOT(CALL1, dev, DEVICE9_GET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)&made);
    words[0] = what(made);
    words[1] = made == expected;
    d3d_words(name, hr, words, 2);
    if (hr == 0) {
        d3d_release(" release", made);
    }
}

static void depths(void) {
    static const DWORD formats[] = {80, 77, 75, 70, 71, 73, 79, 82, 83, 22, 21, 0};
    static const DWORD shapes[][5] = {{0, 48, 0, 0, 0}, {64, 0, 0, 0, 0}, {16384, 1, 0, 0, 0}, {16385, 1, 0, 0, 0}, {64, 48, 1, 0, 0}, {64, 48, 2, 0, 0}, {64, 48, 0, 1, 0}, {64, 48, 0, 0, 1}};
    void *made;
    void *kept;
    DWORD i;
    current_depth("depth.none", NULL);
    for (i = 0; i < sizeof(formats) / sizeof(formats[0]); i++) {
        made = depth_surface(64, 48, formats[i], 0, 0, 0);
        if (made != NULL) {
            d3d_release(" release", made);
        }
    }
    for (i = 0; i < sizeof(shapes) / sizeof(shapes[0]); i++) {
        made = depth_surface(shapes[i][0], shapes[i][1], 80, shapes[i][2], shapes[i][3], shapes[i][4]);
        if (made != NULL) {
            d3d_release(" release", made);
        }
    }
    made = depth_surface(64, 48, 75, 0, 0, 0);
    kept = depth_surface(128, 96, 80, 0, 0, 0);
    if (made == NULL || kept == NULL) {
        return;
    }
    line("clear.none", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 2, 0, 0x3F800000u, 0));
    line("set", SLOT(CALL1, dev, DEVICE9_SET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)made));
    line("set.refs", count_of(made));
    line("set.dev.refs", count_of(dev));
    current_depth("set.get", made);
    line("clear.depth", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 2, 0, 0x3F800000u, 0));
    line("clear.stencil", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 6, 0, 0x3F800000u, 7));
    line("set.other", SLOT(CALL1, dev, DEVICE9_SET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)kept));
    line("clear.stencil.none", SLOT(CALL6, dev, DEVICE9_CLEAR)(dev, 0, 0, 6, 0, 0x3F800000u, 7));
    line("made.refs", count_of(made));
    line("set.target", SLOT(CALL1, dev, DEVICE9_SET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)target));
    current_depth("set.target.get", kept);
    line("set.memory", SLOT(CALL1, dev, DEVICE9_SET_DEPTH_STENCIL_SURFACE)(dev, (DWORD)memory));
    current_depth("set.memory.get", kept);
    d3d_release("kept.release", kept);
    current_depth("kept.get", kept);
    line("set.null", SLOT(CALL1, dev, DEVICE9_SET_DEPTH_STENCIL_SURFACE)(dev, 0));
    current_depth("set.null.get", NULL);
    line("dev.refs", count_of(dev));
    d3d_release("made.release", made);
    line("dev.refs", count_of(dev));
}

/* 装置の GetBackBuffer と GetDisplayMode の、番号と種類ごとの答え。 */
static void device_backs(void) {
    DWORD words[5];
    void *back;
    DWORD chain, i, kind;
    for (chain = 0; chain < 2; chain++) {
        for (i = 0; i < 2; i++) {
            for (kind = 0; kind < 4; kind++) {
                back = (void *)0xCCCCCCCCu;
                words[0] = SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, chain, i, kind, (DWORD)&back);
                words[1] = what(back);
                d3d_words("dev.back", chain << 16 | i << 8 | kind, words, 2);
                if (words[0] == 0) {
                    SLOT(CALL0, back, SURFACE9_RELEASE)(back);
                }
            }
        }
    }
    try_line("dev.back.null", dev, DEVICE9_GET_BACK_BUFFER, 4, 0, 0, 0, 0);
}

/* 足したスワップチェーンを放した後の、裏の面の持ち主。場面の中の Present。 */
static void orphan(void) {
    DWORD words[14];
    void *chain = NULL;
    void *back = NULL;
    d3d_fill(words, 14, 0);
    words[0] = 32;
    words[1] = 24;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 1;
    words[6] = 1;
    words[7] = (DWORD)window;
    words[8] = 1;
    line("orphan", SLOT(CALL2, dev, DEVICE9_CREATE_ADDITIONAL_SWAP_CHAIN)(dev, (DWORD)words, (DWORD)&chain));
    SLOT(CALL0, dev, DEVICE9_BEGIN_SCENE)(dev);
    line("orphan.scene", SLOT(CALL5, chain, SWAPCHAIN9_PRESENT)(chain, 0, 0, 0, 0, 0));
    SLOT(CALL0, dev, DEVICE9_END_SCENE)(dev);
    SLOT(CALL3, chain, SWAPCHAIN9_GET_BACK_BUFFER)(chain, 0, 0, (DWORD)&back);
    d3d_release("orphan.release", chain);
    line("orphan.refs", count_of(back));
    line("orphan.dev.refs", count_of(dev));
    d3d_release("orphan.back", back);
    line("orphan.dev.refs", count_of(dev));
}

void entry(void) {
    void *chain = (void *)0xCCCCCCCCu;
    void *again = NULL;
    void *second;
    void *back = NULL;
    void *before = NULL;
    void *big = NULL;
    DWORD words[14];
    DWORD i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d9chain: start\r\n");
    open_device(64, 48);
    line("dev.refs", count_of(dev));
    line("chains", SLOT(CALL0, dev, DEVICE9_GET_NUMBER_OF_SWAP_CHAINS)(dev));
    for (i = 1; i < 3; i++) {
        chain = (void *)0xCCCCCCCCu;
        line("chain.out", SLOT(CALL2, dev, DEVICE9_GET_SWAP_CHAIN)(dev, i, (DWORD)&chain));
        line(" out", what(chain));
    }
    try_line("chain.null", dev, DEVICE9_GET_SWAP_CHAIN, 2, 0, 0, 0, 0);
    chain = (void *)0xCCCCCCCCu;
    line("chain", SLOT(CALL2, dev, DEVICE9_GET_SWAP_CHAIN)(dev, 0, (DWORD)&chain));
    line(" out", what(chain));
    if (what(chain) != 1) {
        ExitProcess(5);
    }
    SLOT(CALL2, dev, DEVICE9_GET_SWAP_CHAIN)(dev, 0, (DWORD)&again);
    line("chain.same", again == chain);
    d3d_release("chain.release", again);
    chain_facts(chain);
    container("target.container", target, &IID_SWAPCHAIN, chain);
    container("target.container.device", target, &IID_DEVICE, chain);
    container("target.container.unknown", target, &IID_UNKNOWN, chain);
    container("target.container.surface", target, &IID_SURFACE, chain);
    line("target.release", SLOT(CALL0, target, SURFACE9_RELEASE)(target));
    line("chain.refs", count_of(chain));
    line("present", SLOT(CALL5, chain, SWAPCHAIN9_PRESENT)(chain, 0, 0, 0, 0, 0));
    line("present.flag", SLOT(CALL5, chain, SWAPCHAIN9_PRESENT)(chain, 0, 0, 0, 0, 1));
    d3d_fill(words, 14, 0xCCCCCCCCu);
    line("raster", SLOT(CALL1, chain, SWAPCHAIN9_GET_RASTER_STATUS)(chain, (DWORD)words));
    line("raster.bounded", words[0] <= 1 && words[1] < 4096);
    d3d_release("chain.last", chain);
    line("dev.refs", count_of(dev));
    SLOT(CALL2, dev, DEVICE9_GET_RENDER_TARGET)(dev, 0, (DWORD)&target);

    additional("plain", 32, 24, D3DFMT_X8R8G8B8, 1, 1, (DWORD)window, 1, 0);
    additional("two", 32, 24, D3DFMT_X8R8G8B8, 2, 1, (DWORD)window, 1, 0);
    additional("zero.count", 32, 24, D3DFMT_X8R8G8B8, 0, 1, (DWORD)window, 1, 0);
    additional("many", 32, 24, D3DFMT_X8R8G8B8, 4, 1, (DWORD)window, 1, 0);
    additional("copy", 32, 24, D3DFMT_X8R8G8B8, 1, 3, (DWORD)window, 1, 0);
    additional("copy.two", 32, 24, D3DFMT_X8R8G8B8, 2, 3, (DWORD)window, 1, 0);
    additional("flip", 32, 24, D3DFMT_X8R8G8B8, 1, 2, (DWORD)window, 1, 0);
    additional("swap.none", 32, 24, D3DFMT_X8R8G8B8, 1, 0, (DWORD)window, 1, 0);
    additional("alpha", 32, 24, D3DFMT_A8R8G8B8, 1, 1, (DWORD)window, 1, 0);
    additional("format.none", 32, 24, 0, 1, 1, (DWORD)window, 1, 0);
    additional("size.none", 0, 0, D3DFMT_X8R8G8B8, 1, 1, (DWORD)window, 1, 0);
    additional("window.none", 32, 24, D3DFMT_X8R8G8B8, 1, 1, 0, 1, 0);
    additional("full", 1024, 768, D3DFMT_X8R8G8B8, 1, 1, (DWORD)window, 0, 0);
    additional("depth", 32, 24, D3DFMT_X8R8G8B8, 1, 1, (DWORD)window, 1, 80);
    try_line("additional.null", dev, DEVICE9_CREATE_ADDITIONAL_SWAP_CHAIN, 2, 0, (DWORD)&chain, 0, 0);

    d3d_fill(words, 14, 0);
    words[0] = 32;
    words[1] = 24;
    words[2] = D3DFMT_X8R8G8B8;
    words[3] = 2;
    words[6] = 1;
    words[7] = (DWORD)window;
    words[8] = 1;
    line("second", SLOT(CALL2, dev, DEVICE9_CREATE_ADDITIONAL_SWAP_CHAIN)(dev, (DWORD)words, (DWORD)&second));
    chain_facts(second);
    line("dev.back", SLOT(CALL4, dev, DEVICE9_GET_BACK_BUFFER)(dev, 1, 0, 0, (DWORD)&back));
    device_backs();
    SLOT(CALL3, second, SWAPCHAIN9_GET_BACK_BUFFER)(second, 0, 0, (DWORD)&back);
    SLOT(CALL6, dev, DEVICE9_CREATE_OFFSCREEN_PLAIN_SURFACE)(dev, 32, 24, D3DFMT_X8R8G8B8, SYSTEMMEM, (DWORD)&big, 0);
    paint_and_read("second.back", back, 0xFF102030u, big);
    SLOT(CALL3, second, SWAPCHAIN9_GET_BACK_BUFFER)(second, 1, 0, (DWORD)&before);
    line("second.differ", back != before);
    paint_and_read("second.next", before, 0xFF405060u, big);
    line("second.target", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)back));
    line("second.refs", count_of(second));
    line("back.refs", count_of(back));
    line("dev.refs", count_of(dev));
    line("second.present", SLOT(CALL5, second, SWAPCHAIN9_PRESENT)(second, 0, 0, 0, 0, 0));
    d3d_release("before.release", before);
    d3d_release("back.release", back);
    d3d_release("second.release", second);
    line("dev.refs", count_of(dev));
    line("dev.target", SLOT(CALL2, dev, DEVICE9_SET_RENDER_TARGET)(dev, 0, (DWORD)target));
    line("dev.refs", count_of(dev));
    d3d_release("big.release", big);
    orphan();
    depths();
    close_device();
    put("d3d9chain: end\r\n");
    ExitProcess(42);
}
