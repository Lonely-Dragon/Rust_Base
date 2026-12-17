"""任务A —— 示例任务脚本（被桌面端 `task_start` 按轮次调用）。

调用方式：python task_a.py <轮次, 从1开始> <总轮数>
环境变量：TASK_MODE / TASK_ROUND / TASK_TOTAL / TASK_SCRIPTS_DIR
约定：
  - 退出码 0 = 成功，非 0 = 失败（桌面端记为 failed，后续轮次不再执行）
  - print 的每一行会显示在「日志」页；写 stderr 的行显示为 warn
  - 把下面的 simulate_work() 换成真实任务步骤即可（OCR / 点击 / 网络请求等）
"""

import os
import sys
import time


def simulate_work(round_no: int, total: int) -> None:
    """TODO: 替换为真实任务步骤。这里用 sleep 模拟一轮耗时。"""
    time.sleep(0.6)


def main() -> int:
    round_no = int(sys.argv[1]) if len(sys.argv) > 1 else 1
    total = int(sys.argv[2]) if len(sys.argv) > 2 else 1
    mode = os.environ.get("TASK_MODE", "任务A")

    print(f"[{mode}] 第 {round_no}/{total} 轮：开始")
    simulate_work(round_no, total)
    print(f"[{mode}] 第 {round_no}/{total} 轮：完成")
    return 0


if __name__ == "__main__":
    sys.exit(main())
