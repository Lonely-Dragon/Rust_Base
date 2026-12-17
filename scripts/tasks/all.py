"""一键执行 —— 按顺序调用各子任务脚本（子任务的 Python 逻辑仍留在各自脚本里）。

调用方式：python all.py <轮次> <总轮数>（参数原样转给每个子任务脚本）
任一子任务退出码非 0 则立即返回该退出码，桌面端记为 failed。
"""

import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
SUB_TASKS = ["task_a.py", "task_b.py"]


def main() -> int:
    args = sys.argv[1:]
    for name in SUB_TASKS:
        rc = subprocess.call([sys.executable, str(HERE / name), *args], cwd=str(HERE))
        if rc != 0:
            print(f"[一键执行] {name} 失败，退出码 {rc}")
            return rc
    return 0


if __name__ == "__main__":
    sys.exit(main())
