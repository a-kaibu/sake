/*
 * Direct3D 7 の頂点の霧 (D3DRENDERSTATE_FOGVERTEXMODE)。深さの違う三角形を、霧の様式と座標変換を替えて描いて、画素を書き出す。
 */
#include "d3d7soft.h"

int _fltused = 0;

#define SIDE 16

typedef HRESULT(WINAPI *GIVE)(void *self, const void *given);
typedef HRESULT(WINAPI *GIVE_AT)(void *self, DWORD index, const void *given);

static DWORD bits_of(float value) {
    union {
        float value;
        DWORD bits;
    } both;
    both.value = value;
    return both.bits;
}

static const float PLAIN_MATRIX[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
/* 視点を z の向きに 1 ずらす。 */
static const float AWAY[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 1, 1};
/* 視点の z が 1 から 10 の範囲を映し、w が視点の z になる射影。 */
static const float DEEP[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.1111111f, 1, 0, 0, -1.1111111f, 0};

static void transform(DWORD which, const float *matrix) {
    ((GIVE_AT)SLOT(soft_device, 11))(soft_device, which, matrix);
}

static void draw(const char *name, DWORD form, const void *vertices) {
    HRESULT hr;
    ((CLEAR)SLOT(soft_device, 10))(soft_device, 0, NULL, 1, EMPTY, 1.0f, 0);
    ((CALL1)SLOT(soft_device, 5))(soft_device);
    hr = ((DRAW)SLOT(soft_device, 25))(soft_device, TRIANGLES, form, vertices, 3, 0);
    ((CALL1)SLOT(soft_device, 6))(soft_device);
    put(" ");
    put(name);
    word("hr", (DWORD)hr);
    soft_dump(soft_target, SIDE, 4, EMPTY);
    put("\r\n");
}

static void triangles(const float *depth) {
    static const float AT[3][2] = {{-0.875f, -0.875f}, {-0.875f, 0.875f}, {0.875f, -0.25f}};
    static const DWORD SPECULARS[3] = {0x20000000u, 0x80000000u, 0xe0000000u};
    float lit[3][8];
    struct {
        float at[3];
        DWORD zero;
        DWORD color;
        DWORD specular;
        float uv[2];
    } unlit[3];
    struct {
        float at[3];
        DWORD color;
    } bare[3];
    DWORD i;
    for (i = 0; i < 3; i++) {
        float scale = depth[i] > 1.0f ? depth[i] : 1.0f;
        lit[i][0] = AT[i][0] * scale;
        lit[i][1] = AT[i][1] * scale;
        lit[i][2] = depth[i];
        lit[i][3] = 0.0f;
        lit[i][4] = 0.0f;
        lit[i][5] = -1.0f;
        lit[i][6] = lit[i][7] = 0.0f;
        unlit[i].at[0] = bare[i].at[0] = lit[i][0];
        unlit[i].at[1] = bare[i].at[1] = lit[i][1];
        unlit[i].at[2] = bare[i].at[2] = depth[i];
        unlit[i].zero = 0;
        unlit[i].color = bare[i].color = 0xffc04080u;
        unlit[i].specular = SPECULARS[i];
        unlit[i].uv[0] = unlit[i].uv[1] = 0.0f;
    }
    set(137, 1);
    draw("lit", 0x112, lit);
    set(137, 0);
    draw("unlit", 0x1e2, unlit);
    draw("bare", 0x042, bare);
}

static void placed(void) {
    static const struct corner PLACED[3] = {{1.0f, 1.0f, 0.125f, 1.0f, 0xffc04080u, 0x20000000u, 0, 0}, {1.0f, 15.0f, 0.5f, 1.0f, 0xffc04080u, 0x80000000u, 0, 0}, {15.0f, 6.0f, 0.875f, 0.25f, 0xffc04080u, 0xe0000000u, 0, 0}};
    draw("placed", 0x1c4, PLACED);
}

static void modes(const float *depth, float start, float end) {
    DWORD mode;
    set(36, bits_of(start));
    set(37, bits_of(end));
    for (mode = 0; mode < 4; mode++) {
        set(140, mode);
        word("mode", mode);
        put("\r\n");
        triangles(depth);
        placed();
    }
}

void entry(void) {
    static const float NEAR_DEPTHS[3] = {0.125f, 0.5f, 0.875f};
    static const float FAR_DEPTHS[3] = {2.0f, 5.0f, 9.0f};
    static const float MATERIAL[17] = {0.75f, 0.5f, 1.0f, 1.0f, 0.75f, 0.5f, 1.0f, 1.0f, 0, 0, 0, 0, 0, 0, 0, 0, 0};
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7vfog: start\r\n");
    soft_begin();
    soft_open(SIDE, 0);
    ((GIVE)SLOT(soft_device, 16))(soft_device, MATERIAL);
    set(139, 0xffffffffu);
    set(28, 1);
    set(34, 0xff20e010u);
    set(38, bits_of(1.5f));
    transform(1, PLAIN_MATRIX);
    transform(2, PLAIN_MATRIX);
    transform(3, PLAIN_MATRIX);
    put("identity\r\n");
    modes(NEAR_DEPTHS, 0.25f, 0.75f);
    put("reversed\r\n");
    modes(NEAR_DEPTHS, 0.75f, 0.25f);
    put("equal\r\n");
    modes(NEAR_DEPTHS, 0.5f, 0.5f);
    transform(3, DEEP);
    put("deep\r\n");
    modes(FAR_DEPTHS, 2.0f, 8.0f);
    transform(2, AWAY);
    put("away\r\n");
    modes(FAR_DEPTHS, 2.0f, 8.0f);
    put("range\r\n");
    set(48, 1);
    modes(FAR_DEPTHS, 2.0f, 8.0f);
    set(48, 0);
    put("table\r\n");
    set(35, 3);
    transform(2, PLAIN_MATRIX);
    transform(3, PLAIN_MATRIX);
    modes(NEAR_DEPTHS, 0.25f, 0.75f);
    soft_close();
    soft_end();
    put("d3d7vfog: exit\r\n");
    ExitProcess(42);
}
