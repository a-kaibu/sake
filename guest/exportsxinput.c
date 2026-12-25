/*
 * guest/exports.c と同じ書き方で、XInput の三つの版の DLL が export する名前を全て書くゲスト。guest/exports.golden と別の時に
 * 測ったので別の golden に置く。
 */
#define EXPORTS_NAME "exportsxinput"
static const char *const dlls[] = {
    "xinput1_3.dll",
    "xinput1_4.dll",
    "xinput9_1_0.dll",
};
#include "exports.c"
