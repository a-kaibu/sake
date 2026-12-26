/*
 * Direct3D 5・6 の頂点の霧。光の状態 FOGMODE・FOGSTART・FOGEND・FOGDENSITY と描画の状態 FOGENABLE・FOGCOLOR の組で、
 * 深さの違う三角形を描いて、画素に書かれた色を書き出す。
 */
#include "d3d6pix.h"

int _fltused = 0;

/* 座標変換の行列。行ベクトルを左から掛ける。 */
static void transform(DWORD which, const float *matrix) {
    word("transform", (DWORD)DEVICE(set_transform)(device, which, matrix));
}

static const float PLAIN_MATRIX[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
/* 視点を z の向きに 1 ずらす。 */
static const float AWAY[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 1, 1};
/* 視点の z が 1 から 10 の範囲を映し、w が視点の z になる射影。 */
static const float DEEP[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.1111111f, 1, 0, 0, -1.1111111f, 0};

static DWORD handle;

static void triangles(DWORD version, const float *depth) {
    static const DWORD FORMS[2][3] = {{1, 2, 3}, {0x112, 0x1e2, 0x1c4}};
    float lit[3][8] = {{-0.875f, -0.875f, 0.0f, 0.0f, 0.0f, -1.0f, 0.0f, 0.0f}, {-0.875f, 0.875f, 0.0f, 0.0f, 0.0f, -1.0f, 0.0f, 1.0f}, {0.875f, -0.25f, 0.0f, 0.0f, 0.0f, -1.0f, 1.0f, 0.0f}};
    struct colored unlit[3] = {{{-0.875f, -0.875f, 0.0f}, 0, 0xffc04080u, 0x20000000u, {0.0f, 0.0f}}, {{-0.875f, 0.875f, 0.0f}, 0, 0xffc04080u, 0x80000000u, {0.0f, 0.0f}}, {{0.875f, -0.25f, 0.0f}, 0, 0xffc04080u, 0xe0000000u, {0.0f, 0.0f}}};
    DWORD i;
    for (i = 0; i < 3; i++) {
        lit[i][0] *= depth[i] > 1.0f ? depth[i] : 1.0f;
        lit[i][1] *= depth[i] > 1.0f ? depth[i] : 1.0f;
        lit[i][2] = depth[i];
        unlit[i].at[0] = lit[i][0];
        unlit[i].at[1] = lit[i][1];
        unlit[i].at[2] = depth[i];
    }
    scene("lit", 4, FORMS[version][0], lit, 3, 0);
    scene("colored", 4, FORMS[version][1], unlit, 3, 0);
}

static void placed(DWORD version) {
    static const DWORD FORMS[2] = {3, 0x1c4};
    static const struct placed PLACED[3] = {{{1.0f, 1.0f, 0.125f, 1.0f}, 0xffc04080u, 0x20000000u, {0.0f, 0.0f}}, {{1.0f, 15.0f, 0.5f, 1.0f}, 0xffc04080u, 0x80000000u, {0.0f, 0.0f}}, {{15.0f, 6.0f, 0.875f, 0.25f}, 0xffc04080u, 0xe0000000u, {0.0f, 0.0f}}};
    scene("placed", 4, FORMS[version], PLACED, 3, 0);
}

static void modes(DWORD version, const float *depth, float start, float end, float density) {
    DWORD mode;
    DEVICE(set_light_state)(device, 5, bits_of(start));
    DEVICE(set_light_state)(device, 6, bits_of(end));
    DEVICE(set_light_state)(device, 7, bits_of(density));
    for (mode = 0; mode < 4; mode++) {
        say("mode", DEVICE(set_light_state)(device, 4, mode));
        word("is", mode);
        put("\r\n");
        triangles(version, depth);
        placed(version);
    }
}

/* 始めと終わりが同じ霧、材料の無い描画、specular の無い FVF。 */
static void edges(DWORD version) {
    static const float DEPTHS[3] = {0.125f, 0.5f, 0.875f};
    static const float BARE[3][4] = {{-0.875f, -0.875f, 0.125f, 0.0f}, {-0.875f, 0.875f, 0.5f, 0.0f}, {0.875f, -0.25f, 0.875f, 0.0f}};
    static const float NORMAL[3][7] = {{-0.875f, -0.875f, 0.125f, 0.0f, 0.0f, -1.0f, 0.0f}, {-0.875f, 0.875f, 0.5f, 0.0f, 0.0f, -1.0f, 0.0f}, {0.875f, -0.25f, 0.875f, 0.0f, 0.0f, -1.0f, 0.0f}};
    struct {
        float at[3];
        DWORD color;
    } plain[3];
    struct {
        float at[6];
        DWORD color;
    } normal[3];
    DWORD mode;
    DWORD i;
    DWORD k;
    for (i = 0; i < 3; i++) {
        for (k = 0; k < 3; k++) {
            plain[i].at[k] = BARE[i][k];
        }
        for (k = 0; k < 6; k++) {
            normal[i].at[k] = NORMAL[i][k];
        }
        plain[i].color = normal[i].color = 0xffc04080u;
    }
    put("edges\r\n");
    DEVICE(set_render_state)(device, 35, 0);
    DEVICE(set_light_state)(device, 4, 3);
    DEVICE(set_light_state)(device, 5, bits_of(0.5f));
    DEVICE(set_light_state)(device, 6, bits_of(0.5f));
    triangles(version, DEPTHS);
    DEVICE(set_light_state)(device, 5, bits_of(0.25f));
    DEVICE(set_light_state)(device, 6, bits_of(0.75f));
    say("nomaterial", DEVICE(set_light_state)(device, 1, 0));
    put("\r\n");
    for (mode = 0; mode < 4; mode += 3) {
        DEVICE(set_light_state)(device, 4, mode);
        triangles(version, DEPTHS);
    }
    if (version == 1) {
        say("material", DEVICE(set_light_state)(device, 1, handle));
        put("\r\n");
        for (mode = 0; mode < 4; mode += 3) {
            DEVICE(set_light_state)(device, 4, mode);
            scene("plain", 4, 0x042, plain, 3, 0);
            scene("normal", 4, 0x052, normal, 3, 0);
        }
    }
}

static void version_of(DWORD version) {
    static const float NEAR_DEPTHS[3] = {0.125f, 0.5f, 0.875f};
    static const float FAR_DEPTHS[3] = {2.0f, 5.0f, 9.0f};
    DWORD given[20];
    DWORD i;
    handle = 0;
    open_version(version, SIDE);
    put(at->name);
    put("\r\n");
    open_view();
    DEVICE(set_render_state)(device, 22, 1);
    ROOT(create_material)(root3d, &material, NULL);
    for (i = 0; i < 20; i++) {
        given[i] = 0;
    }
    given[0] = 80;
    given[1] = bits_of(0.75f);
    given[2] = bits_of(0.5f);
    given[3] = bits_of(1.0f);
    given[4] = bits_of(1.0f);
    given[13] = bits_of(0.75f);
    given[14] = bits_of(0.5f);
    given[15] = bits_of(1.0f);
    given[19] = 1;
    MATERIAL(material, set_material)(material, given);
    MATERIAL(material, get_handle)(material, device, &handle);
    DEVICE(set_light_state)(device, 1, handle);
    say("fogenable", DEVICE(set_render_state)(device, 28, 1));
    say("fogcolor", DEVICE(set_render_state)(device, 34, 0xff20e010u));
    put("\r\n");

    transform(1, PLAIN_MATRIX);
    transform(2, PLAIN_MATRIX);
    transform(3, PLAIN_MATRIX);
    put("\r\nidentity\r\n");
    modes(version, NEAR_DEPTHS, 0.25f, 0.75f, 1.5f);
    put("reversed\r\n");
    modes(version, NEAR_DEPTHS, 0.75f, 0.25f, 0.5f);

    put("deep\r\n");
    transform(3, DEEP);
    put("\r\n");
    modes(version, FAR_DEPTHS, 2.0f, 8.0f, 0.25f);
    put("away\r\n");
    transform(2, AWAY);
    put("\r\n");
    modes(version, FAR_DEPTHS, 2.0f, 8.0f, 0.25f);
    put("world\r\n");
    transform(1, AWAY);
    put("\r\n");
    modes(version, FAR_DEPTHS, 2.0f, 8.0f, 0.25f);

    put("switches\r\n");
    transform(1, PLAIN_MATRIX);
    transform(2, PLAIN_MATRIX);
    transform(3, PLAIN_MATRIX);
    put("\r\n");
    DEVICE(set_light_state)(device, 4, 3);
    DEVICE(set_light_state)(device, 5, bits_of(0.25f));
    DEVICE(set_light_state)(device, 6, bits_of(0.75f));
    DEVICE(set_render_state)(device, 28, 0);
    put("disabled\r\n");
    triangles(version, NEAR_DEPTHS);
    placed(version);
    DEVICE(set_render_state)(device, 28, 1);
    say("table", DEVICE(set_render_state)(device, 35, 3));
    put("\r\n");
    triangles(version, NEAR_DEPTHS);
    placed(version);
    DEVICE(set_light_state)(device, 4, 0);
    put("table only\r\n");
    triangles(version, NEAR_DEPTHS);
    placed(version);
    edges(version);

    word("end", release(view));
    word("end", release(material));
    close_version();
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d6fog: start\r\n");
    open_all(OLD);
    version_of(0);
    version_of(1);
    end_all();
    put("d3d6fog: exit\r\n");
    ExitProcess(42);
}
