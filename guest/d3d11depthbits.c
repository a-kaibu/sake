/*
 * Direct3D 11 の画素の段の SV_Position の z と w の全てのビット: 傾いた面、遠近のある面、画面の外へはみ出す面、
 * 小さい面で、三角形の平面をどの順で計算するかを見る。
 */
#include "d3d11paint.h"

IMPORT HANDLE WINAPI LoadLibraryA(LPCSTR name);
IMPORT void *WINAPI GetProcAddress(HANDLE module, LPCSTR name);

typedef DWORD(WINAPI *COMPILE)(const void *source, DWORD size, const char *name, const void *defines, void *include, const char *entry, const char *target, DWORD flags, DWORD more, void **code, void **errors);
typedef void *(WINAPI *BLOB_DATA)(void *blob);
typedef DWORD(WINAPI *BLOB_SIZE)(void *blob);

static const char SOURCE[] =
    "float4 ps(float4 p : SV_Position) : SV_Target { return float4(p.z, p.w, p.z * 3.0f, 1); }\n";

static TARGET into;

static void put_at(DWORD at, float x, float y, float z, float w) {
    corner(at, x * w, y * w, z * w, w, 0, 0, 0, 0);
}

static void paint(const char *name, DWORD many) {
    clear(&into, 0, 0, 0, 0);
    draw(many);
    show(name, &into, 1);
}

void entry(void) {
    static const DWORD RASTER[10] = {3, 1, 0, 0, 0, 0, 1, 0, 0, 0};
    void *ps = NULL, *code = NULL, *errors = NULL;
    COMPILE compile;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    open_paint();
    compile = (COMPILE)GetProcAddress(LoadLibraryA("d3dcompiler_47.dll"), "D3DCompile");
    must("compile", compile(SOURCE, sizeof SOURCE - 1, NULL, NULL, NULL, "ps", "ps_4_0", 0, 0, &code, &errors));
    must("ps", DEV(MAKE_SHADER, DEVICE3_CREATE_PIXEL_SHADER)(device, SLOT(BLOB_DATA, code, 3)(code), SLOT(BLOB_SIZE, code, 4)(code), NULL, &ps));
    CTX(ONE_CALL, CONTEXT2_RS_SET_STATE)(context, state(DEVICE3_CREATE_RASTERIZER_STATE, RASTER));
    use(ps);
    into = target(8, 8, FLOATS);
    /* 傾いた面。 */
    put_at(0, -1, 1, 0.1f, 1);
    put_at(1, 1, 1, 0.4f, 1);
    put_at(2, -1, -1, 0.7f, 1);
    put_at(3, -1, -1, 0.7f, 1);
    put_at(4, 1, 1, 0.4f, 1);
    put_at(5, 1, -1, 0.9f, 1);
    paint("slope", 6);
    /* 遠近のある面。 */
    put_at(0, -0.9f, 0.8f, 0.15f, 1.5f);
    put_at(1, 0.95f, 0.9f, 0.85f, 3.25f);
    put_at(2, -0.7f, -0.95f, 0.45f, 7);
    paint("perspective", 3);
    /* 画面の外へはみ出す面。 */
    put_at(0, -3.1f, 2.3f, 0.05f, 1.1f);
    put_at(1, 2.7f, 1.9f, 0.95f, 2.6f);
    put_at(2, -0.3f, -2.9f, 0.35f, 0.7f);
    paint("beyond", 3);
    /* 小さい面。 */
    put_at(0, -0.31f, 0.47f, 0.2f, 1);
    put_at(1, 0.53f, 0.11f, 0.8f, 1);
    put_at(2, -0.17f, -0.59f, 0.6f, 1);
    paint("small", 3);
    ExitProcess(42);
}
