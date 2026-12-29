import struct, zlib, os

W = H = 32

def pixel(x, y):
    # rounded dark panel with a cyan border and a green play triangle
    # rounded corners mask
    def in_round(x, y, r=4):
        cx, cy = min(max(x, r), W - 1 - r), min(max(y, r), H - 1 - r)
        dx, dy = x - cx, y - cy
        return dx * dx + dy * dy <= r * r
    if not in_round(x, y):
        return (0, 0, 0, 0)
    # border
    if x < 2 or y < 2 or x > W - 3 or y > H - 3:
        return (77, 208, 138, 255)
    # play triangle
    pts = [(10, 7), (10, 25), (25, 16)]
    def cross(a, b, p):
        return (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0])
    inside = all(cross(pts[i], pts[(i + 1) % 3], (x, y)) >= 0 for i in range(3))
    if inside:
        return (124, 237, 168, 255)
    return (35, 38, 46, 255)

raw = bytearray()
for y in range(H):
    raw.append(0)  # filter type 0
    for x in range(W):
        raw.extend(pixel(x, y))

def chunk(tag, data):
    c = struct.pack(">I", len(data)) + tag + data
    return c + struct.pack(">I", zlib.crc32(tag + data) & 0xFFFFFFFF)

png = b"\x89PNG\r\n\x1a\n"
png += chunk(b"IHDR", struct.pack(">IIBBBBB", W, H, 8, 6, 0, 0, 0))
png += chunk(b"IDAT", zlib.compress(bytes(raw), 9))
png += chunk(b"IEND", b"")

ico = struct.pack("<HHH", 0, 1, 1)
ico += struct.pack("<BBBBHHII", W, H, 0, 0, 1, 32, len(png), 22)
ico += png

os.makedirs("icons", exist_ok=True)
open("icons/icon.ico", "wb").write(ico)
print("wrote icons/icon.ico", len(ico), "bytes")