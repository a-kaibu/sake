/*
 * XAudio2 (2.9) が混ぜた後の標本を、主の声に置いた自作の効果 (XAPO) で取り出して書くゲスト。場面は guest/xaudiomix.h。
 *
 * 乱数の場面は 2 拍目の初めの 64 標本を全て、続く音の場面は 2 拍目から値の変わった標本だけを、番号と左右の単精度のビットで書く。
 */
#include "xaudiocapture.h"

static void show(const SCENE *scene) {
    DWORD quantum = kept / PASSES;
    DWORD i;
    value("frames", kept);
    put("\r\n");
    for (i = quantum; i < (scene->kind == NOISE ? quantum + 64 : kept); i++) {
        if (scene->kind == FLAT && i != quantum && bits_of(heard[2 * i]) == bits_of(heard[2 * i - 2]) && bits_of(heard[2 * i + 1]) == bits_of(heard[2 * i - 1])) {
            continue;
        }
        put_hex(i - quantum);
        put(" ");
        put_hex(bits_of(heard[2 * i]));
        put(" ");
        put_hex(bits_of(heard[2 * i + 1]));
        put("\r\n");
    }
}

void entry(void) {
    DWORD i;
    CHAIN *chain = capture_chain();
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("xaudiomix: start\r\n");
    CoInitialize(NULL);
    for (i = 0; i < SCENES; i++) {
        kept = 0;
        play(&scenes[i], chain);
        put("== ");
        put(scenes[i].name);
        put(" ");
        show(&scenes[i]);
        if (crossed != 0) {
            line("crossed", crossed);
            crossed = 0;
        }
    }
    close_engine();
    put("xaudiomix: end\r\n");
    ExitProcess(42);
}
