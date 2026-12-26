/* 壊れた書庫とブロック。 */
#include "fdicopy.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fdidamage: start\r\n");
    HMODULE cabinet = LoadLibraryA("cabinet.dll");
    create = (Create)GetProcAddress(cabinet, "FDICreate");
    copy = (Copy)GetProcAddress(cabinet, "FDICopy");
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
    /* ブロックの見出しと中身を書き換える (検査の数は 0 にして確かめさせない)。 */
    static const DWORD PATCHES[][3] = {
        {CK_STORED, 6, 160}, {CK_STORED, 6, 140}, {CK_STORED, 13, 0}, {CK_STORED, 10, 7}, {CK_STORED, 10, 0},
        {CK_STORED, 4, 0x100}, {CK_STORED, 4, 0x90}, {0, 6, 160}, {0, 6, 140}, {0, 4, 0x8001},
        {0, 6, 0x8001}, {0, 6, 0}, {0, 4, 0}, {CK_STORED, 6, 0x8001},
        {0, 4, 0x8000}, {CK_STORED, 4, 0x8001}, {CK_STORED, 4, 0x800c}, {CK_STORED, 4, 0x800d},
    };
    for (int at = 0; at < 18; at++) {
        add_text("== patch ");
        add_number(at);
        finish();
        defaults();
        sum_mode = NO_SUM;
        build(PATCHES[at][0] ? SMALL_ZIP : SMALL, 1, TWO, 2);
        sum_mode = 0;
        DWORD block = image[36] | image[37] << 8;
        image[block + PATCHES[at][1]] = (BYTE)PATCHES[at][2];
        if (PATCHES[at][1] == 4 || PATCHES[at][1] == 6) {
            image[block + PATCHES[at][1] + 1] = (BYTE)(PATCHES[at][2] >> 8);
        }
        run("patched");
        defaults();
        build(SMALL_ZIP, 1, TWO, 2);
        run("after");
    }
    for (DWORD length = 254; length < 258; length++) {
        static char name[300];
        for (DWORD at = 0; at < length; at++) {
            name[at] = 'n';
        }
        name[length] = 0;
        FILE_PLAN files[] = {{0, 0, 100, name, 0x20}};
        add_text("== name ");
        add_number(length);
        finish();
        defaults();
        build(SMALL, 1, files, 1);
        run("long");
    }
    ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    /* 流れの後に余りのあるブロック、展開後の大きさが 0 のブロック、窓より前を指す一致。 */
    static const BYTE TOO_FAR[] = {3, 2, 0};
    static const FILE_PLAN THREE[] = {{0, 0, 3, "three", 0}};
    static const FOLDER_PLAN SMALL_THREE[] = {{CK_STORED, 1, {3}}};
    for (int at = 0; at < 3; at++) {
        add_text("== stream ");
        add_number((DWORD)at);
        finish();
        used = 0;
        handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
        defaults();
        sum_mode = NO_SUM;
        if (at == 2) {
            build(SMALL_THREE, 1, THREE, 1);
        } else {
            build(SMALL_ZIP, 1, TWO, 2);
        }
        sum_mode = 0;
        DWORD block = image[36] | image[37] << 8;
        if (at == 0) {
            image[block + 4] += 5;
            image_size += 5;
        } else if (at == 1) {
            image[block + 6] = 0;
        } else {
            for (DWORD index = 0; index < sizeof(TOO_FAR); index++) {
                image[block + 10 + index] = TOO_FAR[index];
            }
            image[block + 4] = 2 + sizeof(TOO_FAR);
        }
        run("stream");
        ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    }
    add_text("== destroy.null");
    finish();
    SetLastError(MARK);
    add_text("=");
    add_number((DWORD)((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(NULL));
    add_error(GetLastError());
    finish();
    /* まとまりのブロックの数を超えて読むファイル (次のまとまりの中身が続く)。 */
    static const FOLDER_PLAN PAIR[] = {{0, 1, {150}}, {0, 1, {50}}};
    static const FILE_PLAN PAST[] = {{0, 140, 20, "past", 0}};
    add_text("== past");
    finish();
    used = 0;
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
    defaults();
    build(PAIR, 2, PAST, 1);
    run("past.folder");
    ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    put("fdidamage: end\r\n");
    ExitProcess(42);
}
