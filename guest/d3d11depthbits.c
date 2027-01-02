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

/* 画面の中の、頂点ごとに w の違う三角形。 */
static const float TRIANGLES[][3][4] = {
    {{-0.68f, 0.73f, 0.92f, 2.0f}, {0.47f, -0.77f, 0.85f, 1.5f}, {0.93f, 0.63f, 0.2f, 7.0f}},
    {{0.94f, -0.18f, 0.43f, 5.0f}, {-0.34f, 0.42f, 0.07f, 0.75f}, {-0.11f, -0.92f, 0.35f, 3.0f}},
    {{0.66f, 0.33f, 0.9f, 7.0f}, {-0.67f, 0.8f, 0.56f, 5.0f}, {-0.78f, -0.84f, 0.67f, 7.0f}},
    {{0.81f, -0.44f, 0.17f, 2.0f}, {0.83f, 0.89f, 0.29f, 1.5f}, {-0.57f, -0.36f, 0.32f, 2.0f}},
    {{0.45f, 0.9f, 0.28f, 2.0f}, {-0.38f, 0.11f, 0.4f, 1.5f}, {0.27f, -0.81f, 0.5f, 0.75f}},
    {{0.47f, 0.36f, 0.88f, 3.0f}, {-0.94f, 0.49f, 0.87f, 1.0f}, {-0.9f, -0.51f, 0.48f, 0.75f}},
    {{-0.3f, -0.2f, 0.15f, 5.0f}, {-0.75f, -0.3f, 0.9f, 2.0f}, {0.83f, 0.93f, 0.47f, 1.5f}},
    {{0.83f, 0.93f, 0.47f, 1.5f}, {-0.75f, -0.3f, 0.9f, 2.0f}, {-0.3f, -0.2f, 0.15f, 5.0f}},
    {{-0.3f, 0.4f, 0.15f, 5.0f}, {-0.75f, 0.5f, 0.9f, 2.0f}, {0.53f, -0.91f, 0.47f, 1.5f}},
    {{-0.75f, 0.5f, 0.9f, 2.0f}, {-0.3f, 0.4f, 0.15f, 5.0f}, {0.53f, -0.91f, 0.47f, 1.5f}},
    {{-0.3000001f, 0.62f, 0.15f, 5.0f}, {-0.75f, -0.58f, 0.9f, 2.0f}, {0.83f, 0.93f, 0.47f, 1.5f}},
    {{-0.75f, -0.58f, 0.9f, 2.0f}, {-0.3000001f, 0.62f, 0.15f, 5.0f}, {0.83f, 0.93f, 0.47f, 1.5f}},
    {{-0.2999999f, 0.62f, 0.15f, 5.0f}, {-0.75f, -0.58f, 0.9f, 2.0f}, {0.83f, 0.93f, 0.47f, 1.5f}},
    {{-0.75f, -0.58f, 0.9f, 2.0f}, {-0.2999999f, 0.62f, 0.15f, 5.0f}, {0.83f, 0.93f, 0.47f, 1.5f}},
    {{-1.7f, 0.3f, 0.4f, 2.0f}, {0.9f, 0.85f, 0.9f, 5.0f}, {0.4f, -1.6f, 0.2f, 0.75f}},
    {{0.9f, 0.6f, 0.5f, 3.0f}, {-0.2f, -0.9f, -0.4f, 1.5f}, {-0.8f, 0.7f, 0.8f, 7.0f}},
    {{1.8f, -0.4f, 0.7f, 1.5f}, {-0.6f, 1.4f, 0.1f, 5.0f}, {-0.9f, -0.8f, 0.6f, 0.5f}},
    {{-0.5f, -0.7f, 1.3f, 2.0f}, {0.2f, 0.9f, 0.5f, 0.75f}, {0.95f, -0.3f, 0.2f, 5.0f}},
};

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
    DWORD at;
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
    for (at = 0; at < MANY(TRIANGLES); at++) {
        DWORD corner_at;
        for (corner_at = 0; corner_at < 3; corner_at++) {
            const float *v = TRIANGLES[at][corner_at];
            put_at(corner_at, v[0], v[1], v[2], v[3]);
        }
        paint("triangle", 3);
    }
    ExitProcess(42);
}
