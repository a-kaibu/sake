/*
 * Direct2D の円形グラデーションのブラシで塗った画素の縦断シナリオ。
 *
 * 24 x 16 画素の描画先へ塗り、EndDraw の後の画素を書く (前の行と同じ行は =)。中心、半径、原点のずれ、範囲の外の塗り方、色の空間、
 * 濃さ、ブラシと描画先の変換ごとに描く。
 */
#include "d2dpaint.h"

static const float stops[][5] = {{0.0f, 1.0f, 0.0f, 0.0f, 1.0f}, {0.4f, 0.0f, 1.0f, 0.0f, 0.5f}, {1.0f, 0.0f, 0.0f, 1.0f, 1.0f}};

static void *radial(void *collection, float x, float y, float ox, float oy, float rx, float ry, const float *brush_properties) {
    float place[6];
    void *made = NULL;
    place[0] = x;
    place[1] = y;
    place[2] = ox;
    place[3] = oy;
    place[4] = rx;
    place[5] = ry;
    SLOT(CALL4, target, TARGET_CREATE_RADIAL_GRADIENT_BRUSH)(target, (DWORD)place, (DWORD)brush_properties, (DWORD)collection, (DWORD)&made);
    return made;
}

static void draw(const char *name, void *brush) {
    start();
    rectangle(target, 1.0f, 1.0f, 23.0f, 15.0f, brush);
    show(name, end(target));
    release(brush);
}

void entry(void) {
    static const float places[][6] = {
        {12.0f, 8.0f, 0.0f, 0.0f, 8.0f, 8.0f},  {12.0f, 8.0f, 0.0f, 0.0f, 10.0f, 5.0f}, {7.3f, 5.6f, 0.0f, 0.0f, 3.5f, 9.25f}, {12.0f, 8.0f, 3.0f, -2.0f, 8.0f, 8.0f},
        {12.0f, 8.0f, 8.0f, 0.0f, 8.0f, 8.0f},  {12.0f, 8.0f, 14.0f, 3.0f, 8.0f, 8.0f}, {12.0f, 8.0f, -4.0f, 2.5f, 9.0f, 6.0f}, {12.5f, 8.5f, 0.0f, 0.0f, 0.4f, 0.4f},
        {12.0f, 8.0f, 0.0f, 0.0f, 0.0f, 5.0f},  {12.0f, 8.0f, 0.0f, 0.0f, -6.0f, 6.0f}, {0.0f, 0.0f, 0.0f, 0.0f, 40.0f, 30.0f},
    };
    static const float brushes[][7] = {
        {0.5f, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f},
        {1.0f, 0.8f, 0.6f, -0.6f, 0.8f, 6.0f, -4.0f},
        {1.0f, 1.5f, 0.0f, 0.0f, 0.5f, 1.25f, 2.0f},
    };
    static const float targets[][6] = {{2.0f, 0.0f, 0.0f, 1.0f, -6.0f, 0.0f}, {0.0f, 1.0f, -1.0f, 0.0f, 20.0f, -4.0f}};
    DWORD got[2], gamma, mode, i;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    paint_start("d2dradialfill");
    (void)got;
    for (gamma = 0; gamma < 2; gamma++) {
        for (mode = 0; mode < 3; mode++) {
            void *collection = NULL;
            SLOT(CALL5, target, TARGET_CREATE_GRADIENT_STOP_COLLECTION)(target, (DWORD)stops, 3, gamma, mode, (DWORD)&collection);
            for (i = 0; i < (gamma == 0 ? 11u : 2u); i++) {
                const float *p = places[i];
                draw("radial", radial(collection, p[0], p[1], p[2], p[3], p[4], p[5], NULL));
            }
            if (gamma == 0) {
                for (i = 0; i < 3; i++) {
                    draw("radial.brush", radial(collection, 12.0f, 8.0f, 2.0f, 1.0f, 7.0f, 5.0f, brushes[i]));
                    draw("radial.brush.centered", radial(collection, 12.0f, 8.0f, 0.0f, 0.0f, 7.0f, 5.0f, brushes[i]));
                }
                for (i = 0; i < 2; i++) {
                    void *brush = radial(collection, 12.0f, 8.0f, 0.0f, 0.0f, 7.0f, 5.0f, NULL);
                    start();
                    SLOT(CALL1, target, TARGET_SET_TRANSFORM)(target, (DWORD)targets[i]);
                    rectangle(target, 3.0f, 2.0f, 21.0f, 14.0f, brush);
                    transform(target, 1.0f, 0.0f, 0.0f, 1.0f, 0.0f, 0.0f);
                    show("radial.target", end(target));
                    release(brush);
                }
                {
                    static const float ellipse[4] = {12.0f, 8.0f, 9.0f, 6.5f};
                    void *brush = radial(collection, 9.0f, 7.0f, 0.0f, 0.0f, 9.0f, 9.0f, NULL);
                    DWORD smooth;
                    for (smooth = 0; smooth < 2; smooth++) {
                        smoothing(smooth);
                        start();
                        SLOT(CALL2, target, TARGET_FILL_ELLIPSE)(target, (DWORD)ellipse, (DWORD)brush);
                        show("radial.ellipse", end(target));
                    }
                    smoothing(PER_PRIMITIVE);
                    release(brush);
                }
            }
            release(collection);
        }
    }
    release(target);
    target_end("d2dradialfill");
    ExitProcess(42);
}
