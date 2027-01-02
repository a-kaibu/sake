/*
 * 性能の契約の Direct3D 11 のゲスト (d3d11loop): frames.txt に書いた数の画面を、鎖の裏の面を消し、三角形を二つ描いて、
 * 見せる。1 画面あたりの確保の回数を、画面の数だけ違う二つの実行の差で測る (contracts/allocs.rs)。
 */
#include "user.h"
#include "d3d11paint.h"

typedef DWORD(WINAPI *CREATE_LEGACY)(void *factory, void *device, const DWORD *desc, void **chain);
typedef DWORD(WINAPI *BUFFER_BY)(void *chain, DWORD index, const IID *iid, void **out);
typedef DWORD(WINAPI *TWO_WORDS)(void *object, DWORD first, DWORD second);

static const IID IID_BACK = {0x6f15aaf2, 0xd208, 0x4e89, {0x9a, 0xb4, 0x48, 0x95, 0x35, 0xd3, 0x4f, 0x9c}};

/* frames.txt の十進の数。 */
static DWORD frames(void) {
    char text[16];
    DWORD read = 0, count = 0, i;
    HANDLE file = CreateFileA("frames.txt", GENERIC_READ, FILE_SHARE_READ, NULL, OPEN_EXISTING, 0, NULL);
    if (file == INVALID_HANDLE_VALUE || !ReadFile(file, text, sizeof(text), &read, NULL)) {
        ExitProcess(1);
    }
    CloseHandle(file);
    for (i = 0; i < read && text[i] >= '0' && text[i] <= '9'; i++) {
        count = count * 10 + (DWORD)(text[i] - '0');
    }
    return count;
}

void entry(void) {
    /* DXGI_SWAP_CHAIN_DESC: 大きさ、60/1、R8G8B8A8、1 標本、描く先、面 1 枚、ウィンドウ、窓の表示。 */
    static DWORD desc[15] = {64, 64, 60, 1, 0x1C, 0, 0, 1, 0, 0x20, 1, 0, 1, 0, 0};
    static const float VIEW[6] = {0, 0, 64, 64, 0, 1}, BLACK[4] = {0, 0, 0, 1};
    DWORD i, count = frames();
    void *factory = NULL, *chain = NULL, *back = NULL, *view = NULL, *pixel;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    pixel = shader(PS_PASS, sizeof PS_PASS);
    desc[11] = (DWORD)CreateWindowExA(0, "static", "d3d11loop", 0, 0, 0, 200, 150, NULL, NULL, GetModuleHandleA(NULL), NULL);
    CreateDXGIFactory1(&IID_DXGI_FACTORY1, &factory);
    must("chain", SLOT(CREATE_LEGACY, factory, FACTORY2_CREATE_SWAP_CHAIN)(factory, device, desc, &chain));
    must("back", SLOT(BUFFER_BY, chain, SWAP_CHAIN3_GET_BUFFER)(chain, 0, &IID_BACK, &back));
    must("view", DEV(MAKE_VIEW, DEVICE3_CREATE_RENDER_TARGET_VIEW)(device, back, NULL, &view));
    for (i = 0; i < count; i++) {
        CTX(CLEAR_COLOR, CONTEXT2_CLEAR_RENDER_TARGET_VIEW)(context, view, BLACK);
        CTX(TARGETS_CALL, CONTEXT2_OM_SET_RENDER_TARGETS)(context, 1, &view, NULL);
        CTX(RECTS_CALL, CONTEXT2_RS_SET_VIEWPORTS)(context, 1, VIEW);
        use(pixel);
        whole(0.5f, 0, 0, 1, 1, 0, 0);
        must("present", SLOT(TWO_WORDS, chain, SWAP_CHAIN3_PRESENT)(chain, 0, 0));
    }
    ExitProcess(42);
}
