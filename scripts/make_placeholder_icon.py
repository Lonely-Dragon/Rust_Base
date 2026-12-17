"""生成应用图标 icon.png (1024x1024)：白底、黑字的大写 Z。

依赖: Pillow (pip install pillow)

用法:
    python scripts/make_placeholder_icon.py
    npm run tauri icon src-tauri/icons/icon.png   # 产出全套 ico/icns/各尺寸 png

如需换别的图标: 准备 1024x1024 PNG 覆盖 src-tauri/icons/icon.png 后重跑第二条命令。
"""

import math
import os

from PIL import Image, ImageDraw

SIZE = 1024          # 最终尺寸
SS = 4               # 超采样倍数（抗锯齿）
CORNER_M = 64        # 圆角起始内边距
CORNER_R = 200       # 圆角半径

WHITE = (255, 255, 255, 255)
BLACK = (0, 0, 0, 255)


def z_polygon(size: int) -> list[tuple[float, float]]:
    """大写 Z 的轮廓顶点（几何绘制，不依赖字体）。"""
    w_box = size * 0.52
    h_box = size * 0.62
    x0 = (size - w_box) / 2
    x1 = x0 + w_box
    y0 = (size - h_box) / 2
    y1 = y0 + h_box
    t = h_box * 0.19           # 横笔粗细
    # 斜笔水平宽度 w：让斜笔的垂直粗细与横笔一致
    w = t
    for _ in range(8):
        angle = math.atan2(h_box - 2 * t, w_box - w)
        w = t / max(math.sin(angle), 1e-6)
    return [
        (x0, y0), (x1, y0), (x1, y0 + t),
        (x0 + w, y1 - t), (x1, y1 - t), (x1, y1),
        (x0, y1), (x0, y1 - t), (x1 - w, y0 + t), (x0, y0 + t),
    ]


def render(size: int) -> Image.Image:
    big = size * SS
    img = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    draw = ImageDraw.Draw(img)
    # 白色圆角背景（四角透明）
    draw.rounded_rectangle(
        [CORNER_M * SS, CORNER_M * SS, (size - CORNER_M) * SS, (size - CORNER_M) * SS],
        radius=CORNER_R * SS,
        fill=WHITE,
    )
    # 黑色大写 Z
    draw.polygon([(x * SS, y * SS) for x, y in z_polygon(size)], fill=BLACK)
    return img.resize((size, size), Image.LANCZOS)


def main() -> None:
    out = "src-tauri/icons/icon.png"
    render(SIZE).save(out)
    print(f"generated {out} ({SIZE}x{SIZE})")
    # 前端 favicon（index.html 引用 /favicon.png）
    os.makedirs("public", exist_ok=True)
    render(256).save("public/favicon.png")
    print("generated public/favicon.png (256x256)")


if __name__ == "__main__":
    main()
