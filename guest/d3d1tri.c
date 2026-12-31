/*
 * IDirect3D の最初の版の実行バッファの三角形の旗: 三辺の旗とストリップの旗を変えて塗り (3) で描いた画素と、線の塗り (2) と塗りを実行の間と命令の間で変えた画素を書き出す。
 */
#include "d3d1run.h"

int _fltused = 0;

/* 三角形を一つ、三辺の旗 `flags` と塗り方 `fill` で描く。 */
static void triangle(DWORD fill, DWORD flags) {
    DWORD start;
    lock("lock");
    at = 0;
    placed(2.0f, 2.0f, 0xffff0000u);
    placed(13.0f, 3.0f, 0xff00ff00u);
    placed(3.0f, 13.0f, 0xff0000ffu);
    start = at;
    instruction(8, 8, 2);
    push_dword(9);
    push_dword(2);
    push_dword(8);
    push_dword(fill);
    instruction(9, 16, 1);
    push_dword(2);
    push_dword(0);
    push_dword(3);
    push_dword(0);
    instruction(3, 8, 1);
    push_dword(0 | 1u << 16);
    push_dword(2 | flags << 16);
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    execute_data(3, start, at - start);
}

static void corner(float x, float y) {
    placed(x, y, 0xffff0000u);
    placed(x + 6.0f, y, 0xff00ff00u);
    placed(x, y + 6.0f, 0xff0000ffu);
}

/* 塗り方を命令の間で変える。三つの三角形を、塗り方を `fills` の順に置きながら描く。 */
static void mixed(const char *name, DWORD first, DWORD second, DWORD third) {
    DWORD fills[3];
    DWORD start;
    DWORD i;
    fills[0] = first;
    fills[1] = second;
    fills[2] = third;
    lock("lock");
    at = 0;
    corner(1.0f, 1.0f);
    corner(8.0f, 1.0f);
    corner(1.0f, 8.0f);
    start = at;
    instruction(9, 16, 1);
    push_dword(2);
    push_dword(0);
    push_dword(9);
    push_dword(0);
    for (i = 0; i < 3; i++) {
        if (fills[i] != 0) {
            instruction(8, 8, 1);
            push_dword(8);
            push_dword(fills[i]);
        }
        instruction(3, 8, 1);
        push_dword((i * 3) | (i * 3 + 1) << 16);
        push_dword((i * 3 + 2) | 0x700u << 16);
    }
    instruction(11, 0, 0);
    say("unlock", BUFFER(unlock)(buffer));
    end_line();
    execute_data(9, start, at - start);
    put(name);
    end_line();
    run("first", 1);
    run("again", 1);
}

static void buffers(void) {
    static const DWORD FLAGS[12] = {0, 0x100, 0x200, 0x400, 0x300, 0x500, 0x600, 3, 0x1e, 0x1f, 0x71e, 0xf800};
    DWORD desc[5] = {20, 1, 0, 1024, 0};
    static const DWORD ORDER[5] = {3, 2, 2, 3, 3};
    DWORD i;
    say("create", DEV(create_execute_buffer)(device, desc, &buffer, NULL));
    end_line();
    for (i = 0; i < 12; i++) {
        word("flags", FLAGS[i]);
        end_line();
        triangle(3, FLAGS[i]);
        run("solid", 1);
    }
    /* 頂点を作る命令より前に置いた塗り方は、次の実行から効く。 */
    for (i = 0; i < 5; i++) {
        word("fill", ORDER[i]);
        end_line();
        triangle(ORDER[i], 0x700);
        run("order", 1);
    }
    mixed("solid wire solid", 3, 2, 3);
    mixed("wire solid wire", 2, 3, 2);
    mixed("kept solid wire", 0, 3, 2);
    say("release", (HRESULT)release(buffer));
    end_line();
}

void entry(void) {
    HRESULT hr;
    out = GetStdHandle(STD_OUTPUT_HANDLE);
    put("d3d1tri: start\r\n");
    open_all(OLD);
    hr = ((CALL3)SLOT(dd[3], 0))(dd[3], &D3DS[0].iid, &root3d);
    say("root", hr);
    end_line();
    open_device();
    viewport();
    buffers();
    say("delete", DEV(delete_viewport)(device, view));
    end_line();
    word("view", release(view));
    word("device", release(device));
    word("target", release(target));
    end_line();
    word("root", release(root3d));
    end_line();
    end_all();
    put("d3d1tri: exit\r\n");
    ExitProcess(42);
}
