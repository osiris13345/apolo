"""Genera la imagen social (1200x630) de APOLO en la paleta violeta.

Uso: python3 design/make-og.py   (desde reproductor-music/Rust)
Necesita Outfit en /tmp/Outfit.ttf; si no está, usa DejaVu Sans Bold.
"""
from PIL import Image, ImageDraw, ImageFilter, ImageFont

W, H = 1200, 630
BG = (10, 10, 19)
ACCENT = (139, 125, 255)
MUTED = (176, 181, 204)
FONT_PATH = "/tmp/Outfit.ttf"

try:
    _f = ImageFont.truetype(FONT_PATH, 40)
    _f.set_variation_by_name("Regular")
    HAS_OUTFIT = True
except Exception:
    FONT_PATH = "/usr/share/fonts/truetype/dejavu/DejaVuSans-Bold.ttf"
    HAS_OUTFIT = False


def font(size, weight="Bold"):
    f = ImageFont.truetype(FONT_PATH, size)
    if HAS_OUTFIT:
        f.set_variation_by_name(weight)
    return f


def cover(img, w, h):
    s = max(w / img.width, h / img.height)
    img = img.resize((round(img.width * s), round(img.height * s)), Image.LANCZOS)
    left = (img.width - w) // 2
    top = (img.height - h) // 2
    return img.crop((left, top, left + w, top + h))


def tracked_text(draw, xy, text, f, fill, tracking=0):
    x, y = xy
    for ch in text:
        draw.text((x, y), ch, font=f, fill=fill)
        x += draw.textlength(ch, font=f) + tracking
    return x


# fondo
bg = cover(Image.open("docs/assets/apolo-hero-violeta.jpg").convert("RGB"), W, H)

# oscurecido horizontal (texto a la izquierda)
mask = Image.new("L", (W, 1))
for x in range(W):
    mask.putpixel((x, 0), int(240 - 190 * (x / (W - 1))))
bg = Image.composite(Image.new("RGB", (W, H), BG), bg, mask.resize((W, H)))

# oscurecido inferior
mask2 = Image.new("L", (1, H))
for y in range(H):
    mask2.putpixel((0, y), max(0, min(255, int(170 * (y / (H - 1)) - 40))))
bg = Image.composite(Image.new("RGB", (W, H), BG), bg, mask2.resize((W, H)))

draw = ImageDraw.Draw(bg, "RGBA")

# halo violeta suave arriba a la izquierda
glow = Image.new("RGBA", (W, H), (0, 0, 0, 0))
gd = ImageDraw.Draw(glow)
gd.ellipse((-260, -300, 620, 420), fill=(139, 125, 255, 46))
glow = glow.filter(ImageFilter.GaussianBlur(90))
bg = Image.alpha_composite(bg.convert("RGBA"), glow).convert("RGB")
draw = ImageDraw.Draw(bg, "RGBA")

# logo
logo = Image.open("docs/assets/apolo-logo-violeta.png").convert("RGBA")
logo = logo.resize((104, 104), Image.LANCZOS)
bg.paste(logo, (72, 58), logo)

# título
title_font = font(104, "ExtraBold")
tracked_text(draw, (64, 176), "APOLO", title_font, (240, 240, 252), tracking=3)

# reclamo
draw.text((72, 306), "Reproductor de música en Rust", font=font(36, "Medium"), fill=MUTED)

# píldoras
def pill(x, y, text, f, bg_col, fg_col, pad_x=22, pad_y=11):
    tw = draw.textlength(text, font=f)
    th = f.size
    box = (x, y, x + tw + pad_x * 2, y + th + pad_y * 2 + 4)
    draw.rounded_rectangle(box, radius=(box[3] - box[1]) // 2, fill=bg_col)
    draw.text((x + pad_x, y + pad_y), text, font=f, fill=fg_col)
    return box[2]


pill_font = font(26, "SemiBold")
x = 72
x = pill(x, 380, "1.5 «Prometeo»", pill_font, ACCENT + (255,), (11, 7, 32))
pill(x + 12, 380, "Windows · Linux · Android (alpha)", pill_font, (255, 255, 255, 22), (226, 226, 240))

# pie
draw.text((72, 546), "osiris13345.github.io/apolo", font=font(24, "Regular"), fill=(126, 130, 156))

bg.save("docs/assets/og-apolo.png", optimize=True)
print("ok docs/assets/og-apolo.png", bg.size)
