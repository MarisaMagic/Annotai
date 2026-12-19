"""Re-export the Windows resource after editing icon.svg (Pillow + CairoSVG)."""
from io import BytesIO
from pathlib import Path

from cairosvg import svg2png
from PIL import Image

here = Path(__file__).resolve().parent
png = svg2png(bytestring=(here / 'icon.svg').read_bytes(), output_width=1024, output_height=1024)
image = Image.open(BytesIO(png)).convert('RGBA')
sizes = [(n, n) for n in (16, 20, 24, 32, 40, 48, 64, 96, 128, 256)]
image.save(here / 'icon.ico', sizes=sizes)
