/* 予備の場所と置き場を得られないとき。 */
#include "fdicopy.h"

void entry(void) {
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("fdireserve: start\r\n");
    HMODULE cabinet = LoadLibraryA("cabinet.dll");
    create = (Create)GetProcAddress(cabinet, "FDICreate");
    copy = (Copy)GetProcAddress(cabinet, "FDICopy");
    handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
    /* 予備の場所の大きさは HFDI の初めの書庫で決まるので、書庫ごとに開き直す。 */
    static const DWORD RESERVES[][3] = {{6, 3, 5}, {0, 0, 4}, {0, 3, 0}, {6, 0, 0}, {60000, 0, 0}};
    for (int at = 0; at < 5; at++) {
        add_text("== fresh");
        finish();
        handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
        defaults();
        header_reserve = RESERVES[at][0];
        folder_reserve = RESERVES[at][1];
        data_reserve = RESERVES[at][2];
        build(LITTLE, 2, FEW, 5);
        run("reserve");
        run("reserve.again");
        if (at == 0) {
            defaults();
            build(SMALL, 1, TWO, 2);
            run("reserve.then.none");
        }
        add_text("== destroy");
        finish();
        ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    }
    for (DWORD allowed = 0; allowed < 5; allowed++) {
        add_text("== allocs ");
        add_number(allowed);
        finish();
        defaults();
        handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
        build(SMALL_ZIP, 1, TWO, 2);
        allocs_left = allowed;
        run("alloc.fails");
        defaults();
        build(SMALL, 1, TWO, 2);
        run("after");
        add_text("== destroy");
        finish();
        ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    }
    static const DWORD PAIRS[][6] = {
        {6, 3, 5, 6, 3, 5}, {6, 3, 5, 7, 3, 5}, {6, 3, 5, 5, 3, 5}, {6, 3, 5, 6, 4, 5},
        {6, 3, 5, 6, 2, 5}, {6, 3, 5, 6, 3, 6}, {6, 3, 5, 6, 3, 4}, {6, 3, 5, 0, 3, 5},
        {0, 0, 0, 0, 0, 4}, {0, 0, 0, 0, 3, 0}, {0, 0, 0, 6, 0, 0}, {0, 0, 4, 0, 0, 0},
        {0, 0, 4, 6, 0, 4},
    };
    for (int at = 0; at < 13; at++) {
        add_text("== pair ");
        add_number(at);
        finish();
        handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
        defaults();
        header_reserve = PAIRS[at][0];
        folder_reserve = PAIRS[at][1];
        data_reserve = PAIRS[at][2];
        build(SMALL, 1, TWO, 2);
        cabinet_info_answer = -1;
        run("first");
        defaults();
        header_reserve = PAIRS[at][3];
        folder_reserve = PAIRS[at][4];
        data_reserve = PAIRS[at][5];
        build(SMALL, 1, TWO, 2);
        cabinet_info_answer = -1;
        run("second");
        defaults();
        header_reserve = PAIRS[at][0];
        folder_reserve = PAIRS[at][1];
        data_reserve = PAIRS[at][2];
        build(SMALL, 1, TWO, 2);
        cabinet_info_answer = -1;
        run("third");
        add_text("== destroy");
        finish();
        ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    }
    for (DWORD allowed = 0; allowed < 3; allowed++) {
        add_text("== reserve.allocs ");
        add_number(allowed);
        finish();
        handle = create(give, take, open_file, read_file, write_file, close_file, seek_file, -1, &erf);
        for (int again = 0; again < (allowed == 0 ? 1 : 2); again++) {
            defaults();
            header_reserve = 6;
            folder_reserve = 3;
            data_reserve = 5;
            build(SMALL, 1, TWO, 2);
            cabinet_info_answer = -1;
            if (again == 0) {
                allocs_left = allowed;
            }
            run(again == 0 ? "short" : "after");
        }
        add_text("== destroy");
        finish();
        ((Destroy)GetProcAddress(cabinet, "FDIDestroy"))(handle);
    }
    put("fdireserve: end\r\n");
    ExitProcess(42);
}
