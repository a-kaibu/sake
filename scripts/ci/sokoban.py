"""公開されている倉庫番の全 3 面を Windows x86 で実行し、実機記録と比較する。"""

from hashlib import sha256
import json
import os
from pathlib import Path
import re
import subprocess
from urllib.request import urlopen

ROOT = Path(__file__).resolve().parents[2]
WORK = ROOT / "target/games/sokoban"
GUEST = ROOT / "guest"
LLVM = Path(os.environ.get("SAKE_LLVM_BIN", ""))
REV = "7fe17fffca519adec0981d841f4df5410505ea45"
URL = f"https://raw.githubusercontent.com/openm1ke/C-games/{REV}/sokoban.c"
SOURCE_HASH = "a54e254a50a8c7dc951241e41ce90195c2c8872f60e95506ebe8ab6de1d2dbd3"
# Windows の msvcrt.dll で実行した全出力。カーソル制御・全手の盤面・改行も含む。
OUTPUT_HASH = "9d04d34db90ae0a17b77b589850204eee2a79b58e826163887f776366c2c37bc"
MOVES = [
    "addaswwaassdsddwdwwawaa",
    "sdwsddwaddwdsaaawasdsadwwdd",
    ("dwwwwdwwaaasaawasswdddwdddssawsssssdddwwaaddssawdwassaawwwwssaawaasaawdwwdddwddd"
     "ssawsssssddwasawwwwdddwwwasassassaawaasaawdwwdddwddddassawsssaawaasaawdwwdddwddd"
     "assssaawaasawwsdddsddssawdwwwwwaasaawaasddassdddsdsdwwwwssssddwasawwwdwwadssawdsddwasaw"),
]


def tool(name, *args):
    subprocess.run([LLVM / name, *args], cwd=WORK, check=True)


def build():
    WORK.mkdir(parents=True, exist_ok=True)
    path = WORK / "sokoban.c"
    if path.exists():
        source = path.read_bytes()
    else:
        with urlopen(URL, timeout=45) as response:
            source = response.read()
    if sha256(source).hexdigest() != SOURCE_HASH:
        raise ValueError("sokoban.c が固定した版と一致しない")
    path.write_bytes(source)
    # 入力は端末でなくバイナリファイル。端末のエコーと行編集の設定だけ不要になる。
    # ゲームの原本には手を加えず、標準入出力と割り当ては sake の CRT に接続する。
    (WORK / "sys").mkdir(exist_ok=True)
    for header in ["stdio.h", "stdlib.h", "string.h", "unistd.h", "sys/ioctl.h"]:
        (WORK / header).write_bytes(b"")
    (WORK / "termios.h").write_text("""
struct termios {int c_lflag;};
#define STDIN_FILENO 0
#define ICANON 2
#define ECHO 8
#define TCSANOW 0
#define tcgetattr(fd, ptr) ((ptr)->c_lflag=0)
#define tcsetattr(fd, action, ptr) ((void)(ptr))
""")
    (WORK / "platform.c").write_text("""#include "win.h"
#include "crt.h"
#include "sokoban.c"

void entry(void) {
    if (!freopen("moves.txt", "rb", stdin)) ExitProcess(90);
    int result = main();
    if (fflush(stdout)) ExitProcess(91);
    ExitProcess(result);
}
""")
    for library in ["kernel32", "crt/msvcrt"]:
        tool("llvm-dlltool", "-m", "i386", "-k", "-d", GUEST / (library + ".def"),
             "-l", Path(library).name + ".lib")
    tool("clang", "--target=i686-pc-windows-msvc", "-march=i686", "-mno-sse", "-Os",
         "-ffreestanding", "-fno-builtin", "-fno-stack-protector", "-mno-stack-arg-probe",
         "-nostdinc", "-I.", "-I", GUEST, "-c", "platform.c", "-o", "sokoban.obj")
    tool("lld-link", "/machine:x86", "/subsystem:console", "/entry:entry", "/nodefaultlib",
         "/fixed:no", "/dynamicbase", "/Brepro", "/out:sokoban.exe",
         "sokoban.obj", "kernel32.lib", "msvcrt.lib")


def play():
    # 面の末尾の空白はクリア後の「次へ」。終了操作は送らない。
    (WORK / "moves.txt").write_bytes("".join(m + " " for m in MOVES).encode())
    profiler = ROOT / "target/release" / ("sake-prof.exe" if os.name == "nt" else "sake-prof")
    for engine in ["reference", "baseline", "optimizing"]:
        trace = "game.trace"
        args = (["run", "sokoban.exe", "--steps", "50000000", "--record", trace]
                if engine == "reference" else ["replay", "sokoban.exe", trace, "--cross"])
        profile = f"{engine}.sakeprof"
        result = subprocess.run([profiler, *args, "--engine", engine, "-o", profile],
                                cwd=WORK, stdout=subprocess.PIPE, timeout=180, check=True)
        if engine == "reference":
            output = result.stdout
            (WORK / "game.out").write_bytes(output)
            if re.findall(rb"Level (\d+) completed!", output) != [b"1", b"2", b"3"]:
                raise ValueError("全 3 面の順次クリアを確認できない")
            if b"You have completed all levels!" not in output or sha256(output).hexdigest() != OUTPUT_HASH:
                raise ValueError("ゲーム終了または途中の盤面が Windows の記録と異なる")
            # 端末の制御文字を取り除き、画面ごとの記録も読める形で残す。
            text = re.sub(rb"\x1b\[\d+;\d+H", b"\n", output.replace(b"\x1b[2J", b"\n"))
            (WORK / "boards.txt").write_bytes(re.sub(rb"\x1b\[[?\d;]*[a-zA-Z]", b"", text).strip() + b"\n")
        report = subprocess.check_output([profiler, "triage", profile], cwd=WORK)
        data = json.loads(report)
        if data["end"] != "Exited { code: 0, exception: None }":
            raise ValueError(f"{engine} が正常終了しなかった: {data['end']}")
        print(f"{engine}: {data['end']} / {data['steps']} 命令 / {data['us']} µs", flush=True)


if __name__ == "__main__":
    build()
    play()
