from pathlib import Path
from PIL import Image, ImageDraw

ROOT = Path(__file__).resolve().parent.parent
ORANGE = "#d9501c"
BIRD = [(9, 12), (32, 23), (55, 12), (32, 55)]
SVG = (
    '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><mask id="m"><path fill="#fff" d="M0 0h64v64H0z"/>'
    '<path d="M23.500 30H40.500M27 38.500H37" stroke="#000" stroke-width="4.200" stroke-linecap="round"/></mask>'
    '<path mask="url(#m)" d="M9 12 32 23 55 12 32 55z" fill="{0}" stroke="{0}" stroke-width="7" stroke-linejoin="round"/></svg>\n'
)


def line(pen, ax, ay, bx, by, wide, fill, scale):
    pen.line((ax * scale, ay * scale, bx * scale, by * scale), fill=fill, width=round(wide * scale))
    for x, y in ((ax, ay), (bx, by)):
        half = wide / 2
        pen.ellipse(((x - half) * scale, (y - half) * scale, (x + half) * scale, (y + half) * scale), fill=fill)


def picture(size):
    big = max(size * 8, 512)
    scale = big / 64
    mask = Image.new("L", (big, big), 0)
    pen = ImageDraw.Draw(mask)
    pen.polygon([(x * scale, y * scale) for x, y in BIRD], fill=255)
    for (ax, ay), (bx, by) in zip(BIRD, BIRD[1:] + BIRD[:1]):
        line(pen, ax, ay, bx, by, 7, 255, scale)
    wide, high, low = (4.2, 30, 38.5) if size >= 32 else (4.6, 29.5, 39)
    line(pen, 23.5, high, 40.5, high, wide, 0, scale)
    line(pen, 27, low, 37, low, wide, 0, scale)
    image = Image.new("RGBA", (big, big), ORANGE)
    image.putalpha(mask)
    return image.resize((size, size), Image.LANCZOS)


def paper(size):
    big = max(size * 8, 512)
    scale = big / 64
    image = Image.new("RGBA", (big, big), (0, 0, 0, 0))
    pen = ImageDraw.Draw(image)
    box = [(side * scale) for side in (10, 3, 54, 61)]
    pen.rounded_rectangle(box, 7 * scale, fill="#ffffff", outline="#c9c9c9", width=max(round(1.6 * scale), round(big / size)))
    logo = picture(256).resize((round(38 * scale), round(38 * scale)), Image.LANCZOS)
    image.alpha_composite(logo, (round(13 * scale), round(14 * scale)))
    return image.resize((size, size), Image.LANCZOS)


sizes = [16, 20, 24, 32, 40, 48, 64, 128, 256]
for name, draw in (("vibeview", picture), ("paper", paper)):
    pictures = [draw(size) for size in sizes]
    pictures[-1].save(ROOT / f"crates/app/assets/{name}.ico", append_images=pictures[:-1], sizes=[(size, size) for size in sizes])
picture(512).save(ROOT / "docs/logo.png")
(ROOT / "docs/logo.svg").write_text(SVG.format(ORANGE), newline="\n")
(ROOT / "crates/app/assets/icons/logo.svg").write_text(SVG.format("#000"), newline="\n")
