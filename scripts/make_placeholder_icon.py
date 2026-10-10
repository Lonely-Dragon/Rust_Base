"""生成占位应用图标 icon.png (1024x1024, 纯 Python 无依赖)。

用法:
    python scripts/make_placeholder_icon.py

生成后用 Tauri CLI 产出全套图标 (ico/icns/各尺寸 png):
    npm run tauri icon src-tauri/icons/icon.png

换成正式 Logo 时, 用任意 1024x1024 PNG 重跑上面第二条命令即可。
"""

import struct
import zlib

SIZE = 1024
CORNER_M = 64    # 圆角起始内边距
CORNER_R = 200   # 圆角半径


def inside_rounded_rect(x: int, y: int) -> bool:
    cx = min(max(x, CORNER_M), SIZE - CORNER_M)
    cy = min(max(y, CORNER_M), SIZE - CORNER_M)
    return (x - cx) ** 2 + (y - cy) ** 2 <= CORNER_R**2


def pixel(x: int, y: int) -> tuple[int, int, int, int]:
    if not inside_rounded_rect(x, y):
        return (0, 0, 0, 0)
    # 垂直渐变: 靛蓝 -> 紫罗兰
    t = y / SIZE
    r = int(79 + (139 - 79) * t)
    g = int(70 + (92 - 70) * t)
    b = int(229 + (246 - 229) * t)
    return (r, g, b, 255)


def main() -> None:
    rows = bytearray()
    for y in range(SIZE):
        rows.append(0)  # PNG 行 filter type 0
        for x in range(SIZE):
            rows.extend(pixel(x, y))

    def chunk(tag: bytes, data: bytes) -> bytes:
        return (
            struct.pack(">I", len(data))
            + tag
            + data
            + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)
        )

    png = b"\x89PNG\r\n\x1a\n"
    png += chunk(b"IHDR", struct.pack(">IIBBBBB", SIZE, SIZE, 8, 6, 0, 0, 0))
    png += chunk(b"IDAT", zlib.compress(bytes(rows), 9))
    png += chunk(b"IEND", b"")

    out = "src-tauri/icons/icon.png"
    with open(out, "wb") as f:
        f.write(png)
    print(f"generated {out} ({SIZE}x{SIZE})")


if __name__ == "__main__":
    main()
