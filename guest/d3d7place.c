/*
 * ソフトウェアの装置の、変換つきの頂点。ビューポートの大きさと場所ごとの画面の座標のビット、頂点の数と索引が半端なときの図形、
 * 手前と奥の面で切れる図形の画素、画面の外へ出る画面座標の線と三角形。
 */
#include "d3d7soft.h"

int _fltused = 0;

#define SIDE 32
#define WIDE 1024
#define POINTS 1
#define PATH 3
#define STRIP 5
#define FAN 6
/* D3DFVF_XYZ | D3DFVF_DIFFUSE。 */
#define SPOT 0x42

typedef HRESULT(WINAPI *INDEXED)(void *self, DWORD kind, DWORD fvf, const void *vertices, DWORD count, const WORD *indices, DWORD index_count, DWORD flags);
typedef HRESULT(WINAPI *BUFFERED)(void *self, DWORD kind, void *buffer, DWORD start, DWORD count, DWORD flags);
typedef HRESULT(WINAPI *INDEXED_BUFFERED)(void *self, DWORD kind, void *buffer, DWORD start, DWORD count, const WORD *indices, DWORD index_count, DWORD flags);
typedef HRESULT(WINAPI *MAKE_BUFFER)(void *self, const DWORD *form, void **buffer, DWORD flags);
typedef HRESULT(WINAPI *LOCK_BUFFER)(void *self, DWORD flags, void **data, DWORD *size);
typedef HRESULT(WINAPI *PROCESS)(void *self, DWORD work, DWORD to, DWORD count, void *from, DWORD first, void *device, DWORD flags);
typedef HRESULT(WINAPI *MATRIX)(void *self, DWORD which, const float *matrix);
typedef HRESULT(WINAPI *VIEW)(void *self, const void *view);

struct spot {
    float x;
    float y;
    float z;
    DWORD diffuse;
};

struct view {
    DWORD x;
    DWORD y;
    DWORD width;
    DWORD height;
    float low;
    float high;
};

/* D3DDRAWPRIMITIVESTRIDEDDATA。 */
struct strided {
    struct {
        const void *data;
        DWORD stride;
    } parts[12];
};

static const DWORD COLORS[] = {0xffff0000u, 0xff00ff00u, 0xff0000ffu, 0xffffff00u, 0xff00ffffu, 0xffff00ffu, 0xff808080u, 0xffff8040u};
/* 三角形の並びは、渡した 8 個の次の索引まで読む。 */
static const WORD ORDER[] = {5, 4, 3, 2, 1, 0, 2, 4, 0};
static const DWORD KINDS[] = {POINTS, LINES, PATH, TRIANGLES, STRIP, FAN};
static const float PLAIN_VIEW[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1};
/* w が z になり、z が 2/3 から 2 までの奥行きを写す。 */
static const float DEEP_VIEW[16] = {1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1.5f, 1, 0, 0, -1.0f, 0};

static struct spot spots[8];
static struct corner corners[8];
static DWORD seed = 1;

/* `low` から 1/256 刻みで `steps` 通り。 */
static float some(int low, DWORD steps) {
    seed = seed * 1103515245u + 12345u;
    return (float)(low + (int)((seed >> 12) % steps)) / 256.0f;
}

static void named(const char *kind, DWORD first, DWORD second, DWORD third) {
    put(kind);
    put(" ");
    digits(first);
    put(" ");
    digits(second);
    put(" ");
    digits(third);
}

static void begin(void) {
    ((CLEAR)SLOT(soft_device, 10))(soft_device, 0, NULL, soft_depth != NULL ? 3 : 1, EMPTY, 1.0f, 0);
    ((CALL1)SLOT(soft_device, 5))(soft_device);
}

static void shown(HRESULT hr) {
    word("hr", (DWORD)hr);
    soft_dump(soft_target, SIDE, 4, EMPTY);
    put("\r\n");
}

static void done(HRESULT hr) {
    ((CALL1)SLOT(soft_device, 6))(soft_device);
    shown(hr);
}

static void *buffer_of(DWORD fvf, DWORD count) {
    DWORD form[4] = {16, 0x800, 0, 0};
    void *buffer = NULL;
    form[2] = fvf;
    form[3] = count;
    if (((MAKE_BUFFER)SLOT(soft_root, 5))(soft_root, form, &buffer, 0) != 0) {
        put("no vertex buffer\r\n");
        ExitProcess(1);
    }
    return buffer;
}

static void *open_buffer(void *buffer) {
    void *data = NULL;
    DWORD size = 0;
    ((LOCK_BUFFER)SLOT(buffer, 3))(buffer, 0x800, &data, &size);
    return data;
}

static void close_buffer(void *buffer) {
    ((CALL1)SLOT(buffer, 4))(buffer);
}

static void fill(void *buffer, const DWORD *from, DWORD words) {
    DWORD *to = open_buffer(buffer);
    DWORD i;
    for (i = 0; i < words; i++) {
        to[i] = from[i];
    }
    close_buffer(buffer);
}

static void spot_at(DWORD i, float x, float y, float z) {
    spots[i].x = x;
    spots[i].y = y;
    spots[i].z = z;
    spots[i].diffuse = COLORS[i];
}

static void corner_at(DWORD i, float x, float y, float z) {
    corners[i].x = x;
    corners[i].y = y;
    corners[i].z = z;
    corners[i].rhw = 1.0f;
    corners[i].diffuse = COLORS[i];
    corners[i].specular = 0xff000000u;
    corners[i].u = 0.0f;
    corners[i].v = 0.0f;
}

/* 画面の座標: ビューポートごとに、置いた頂点の x・y・z・rhw のビット。 */
static void places(void) {
    static const DWORD SIZES[][2] = {{8, 8}, {16, 16}, {20, 12}, {32, 32}, {33, 31}, {64, 48}, {100, 75}, {256, 255}, {640, 480}, {800, 600}, {1024, 768}, {1, 2}};
    static const DWORD CORNERS[][2] = {{0, 0}, {1, 3}, {7, 100}, {200, 64}};
    void *from = buffer_of(2, 8);
    void *to = buffer_of(4, 8);
    float *data = open_buffer(from);
    DWORD deep;
    DWORD size;
    DWORD corner;
    DWORD i;
    static const float SPOTS[24] = {0, 0, 1, -1, 1, 1, 1, -1, 1, 0.1f, 0.3f, 1.25f, -0.7f, 0.013f, 1.5f, 0.3333333f, -0.6666667f, 0.9f, 2.5f, -3.75f, 1.7f, -0.001f, 0.999f, 1.9f};
    for (i = 0; i < 24; i++) {
        data[i] = SPOTS[i];
    }
    close_buffer(from);
    for (deep = 0; deep < 2; deep++) {
        ((MATRIX)SLOT(soft_device, 11))(soft_device, 3, deep ? DEEP_VIEW : PLAIN_VIEW);
        for (size = 0; size < sizeof SIZES / sizeof SIZES[0]; size++) {
            for (corner = 0; corner < sizeof CORNERS / sizeof CORNERS[0]; corner++) {
                struct view view = {0, 0, 0, 0, 0.0f, 1.0f};
                const DWORD *seen;
                HRESULT hr;
                view.x = CORNERS[corner][0];
                view.y = CORNERS[corner][1];
                view.width = SIZES[size][0];
                view.height = SIZES[size][1];
                if (view.x + view.width > WIDE || view.y + view.height > WIDE) {
                    continue;
                }
                hr = ((VIEW)SLOT(soft_device, 13))(soft_device, &view);
                named("place", deep, size, corner);
                word("hr", (DWORD)hr);
                word("work", (DWORD)((PROCESS)SLOT(to, 5))(to, 1, 0, 8, from, 0, soft_device, 0));
                seen = open_buffer(to);
                for (i = 0; i < 32; i++) {
                    word(i % 4 == 0 ? "x" : i % 4 == 1 ? "y" : i % 4 == 2 ? "z" : "w", seen[i]);
                }
                close_buffer(to);
                put("\r\n");
            }
        }
    }
    release(from);
    release(to);
}

static void round_spots(void) {
    spot_at(0, -0.875f, 0.8125f, 0.5f);
    spot_at(1, -0.125f, 0.9375f, 0.5f);
    spot_at(2, 0.625f, 0.75f, 0.5f);
    spot_at(3, 0.75f, 0.375f, 0.5f);
    spot_at(4, -0.25f, 0.125f, 0.5f);
    spot_at(5, -0.9375f, 0.4375f, 0.5f);
    spot_at(6, 0.5f, -0.5f, 0.5f);
    spot_at(7, -0.5f, -0.625f, 0.5f);
}

static void amounts(void) {
    void *buffer = buffer_of(SPOT, 8);
    void *placed = buffer_of(0x1c4, 8);
    struct strided strided;
    DWORD *clear = (DWORD *)&strided;
    DWORD kind;
    DWORD count;
    DWORD i;
    for (i = 0; i < sizeof strided / 4; i++) {
        clear[i] = 0;
    }
    round_spots();
    fill(buffer, (const DWORD *)spots, sizeof spots / 4);
    for (i = 0; i < 8; i++) {
        corner_at(i, 16.0f + 16.0f * spots[i].x, 16.0f - 16.0f * spots[i].y, 0.5f);
    }
    fill(placed, (const DWORD *)corners, sizeof corners / 4);
    strided.parts[0].data = spots;
    strided.parts[0].stride = sizeof spots[0];
    strided.parts[2].data = &spots[0].diffuse;
    strided.parts[2].stride = sizeof spots[0];
    for (kind = 0; kind < sizeof KINDS / sizeof KINDS[0]; kind++) {
        for (count = 1; count < 6; count++) {
            /* 三角形の並びは、数を 3 で割って 2 余ると、足りない一つに前の描画の残りを使う。残りは決まらないので描かない。 */
            if (KINDS[kind] != TRIANGLES || count % 3 != 2) {
                named("spots", KINDS[kind], count, 0);
                begin();
                done(((DRAW)SLOT(soft_device, 25))(soft_device, KINDS[kind], SPOT, spots, count, 0));
                named("strided", KINDS[kind], count, 0);
                begin();
                done(((DRAW)SLOT(soft_device, 29))(soft_device, KINDS[kind], SPOT, &strided, count, 0));
                named("buffer", KINDS[kind], count, 0);
                begin();
                done(((BUFFERED)SLOT(soft_device, 31))(soft_device, KINDS[kind], buffer, 1, count, 0));
            }
            /* 扇の頂点が 1 つなら、実機はここで落ちる (0xC0000005)。2 つの答えは最後に見る。 */
            if (KINDS[kind] != FAN || count > 2) {
                named("placed", KINDS[kind], count, 0);
                begin();
                done(((BUFFERED)SLOT(soft_device, 31))(soft_device, KINDS[kind], placed, 1, count, 0));
            }
        }
        for (count = 2; count < 9; count += 3) {
            named("spots", KINDS[kind], count, 1);
            begin();
            done(((INDEXED)SLOT(soft_device, 26))(soft_device, KINDS[kind], SPOT, spots, 8, ORDER, count, 0));
            named("strided", KINDS[kind], count, 1);
            begin();
            done(((INDEXED)SLOT(soft_device, 30))(soft_device, KINDS[kind], SPOT, &strided, 8, ORDER, count, 0));
            named("buffer", KINDS[kind], count, 1);
            begin();
            done(((INDEXED_BUFFERED)SLOT(soft_device, 32))(soft_device, KINDS[kind], buffer, 0, 8, ORDER, count, 0));
            named("placed", KINDS[kind], count, 1);
            begin();
            done(((INDEXED_BUFFERED)SLOT(soft_device, 32))(soft_device, KINDS[kind], placed, 0, 8, ORDER, count, 0));
            named("corners", KINDS[kind], count, 1);
            begin();
            done(((INDEXED)SLOT(soft_device, 26))(soft_device, KINDS[kind], 0x1c4, corners, 8, ORDER, count, 0));
        }
    }
    release(placed);
    release(buffer);
}

/* 手前か奥で切れる三角形と線。`deep` なら w が 1 でない。 */
static void cuts(DWORD deep) {
    DWORD turn;
    DWORD i;
    ((MATRIX)SLOT(soft_device, 11))(soft_device, 3, deep ? DEEP_VIEW : PLAIN_VIEW);
    for (turn = 0; turn < 24; turn++) {
        DWORD kind = turn % 4 == 3 ? LINES : TRIANGLES;
        for (i = 0; i < 3; i++) {
            float z = deep ? some(64, 640) : some(-128, 512);
            float far = deep && z > 0 ? z : 1.0f;
            spot_at(i, some(-240, 480) * far, some(-240, 480) * far, z);
        }
        named("cut", deep, kind, turn);
        begin();
        done(((DRAW)SLOT(soft_device, 25))(soft_device, kind, SPOT, spots, kind == LINES ? 2 : 3, 0));
    }
}

/* 画面の外へ出る画面座標の図形。 */
static void astray(DWORD deep) {
    DWORD turn;
    DWORD i;
    for (turn = 0; turn < 24; turn++) {
        DWORD kind = turn % 3 == 0 ? TRIANGLES : LINES;
        for (i = 0; i < 3; i++) {
            corner_at(i, some(-4096, 16384), some(-4096, 16384), turn < 12 ? 0.5f : some(0, 256));
        }
        named("astray", deep, kind, turn);
        shown(soft_draw(kind, corners, kind == LINES ? 2 : 3));
    }
}

/* 画面の座標の頂点バッファの、頂点が 2 つの扇。 */
static void narrow(void) {
    void *placed = buffer_of(0x1c4, 8);
    fill(placed, (const DWORD *)corners, sizeof corners / 4);
    named("narrow", FAN, 2, 0);
    begin();
    done(((BUFFERED)SLOT(soft_device, 31))(soft_device, FAN, placed, 1, 2, 0));
    release(placed);
}

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d7place: start\r\n");
    soft_begin();
    soft_open(WIDE, 0);
    places();
    soft_close();
    soft_open(SIDE, 0);
    set(137, 0);
    amounts();
    cuts(0);
    cuts(1);
    astray(0);
    soft_close();
    soft_open(SIDE, 16);
    set(7, 1);
    astray(16);
    narrow();
    soft_close();
    soft_end();
    put("d3d7place: exit\r\n");
    ExitProcess(42);
}
