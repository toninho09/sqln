"""Draws the images side by side with their names, to check many images at one time."""

from PIL import Image, ImageDraw

COLUMNS = ROWS = 3
WIDTH, HEIGHT, TITLE = 600, 370, 18
# A color that no theme uses, so the edge of each image is clear.
EDGE = (255, 0, 255)


def write_sheets(images, folder):
    """Writes sheet-1.png and the next sheets into `folder`."""
    folder.mkdir(parents=True)
    count = COLUMNS * ROWS
    for number, start in enumerate(range(0, len(images), count), 1):
        sheet = Image.new("RGB", (COLUMNS * WIDTH, ROWS * HEIGHT), EDGE)
        draw = ImageDraw.Draw(sheet)
        for index, path in enumerate(images[start : start + count]):
            x, y = index % COLUMNS * WIDTH, index // COLUMNS * HEIGHT
            image = Image.open(path).convert("RGB")
            image.thumbnail((WIDTH - 6, HEIGHT - TITLE - 2))
            sheet.paste(image, (x, y + TITLE))
            draw.text((x + 4, y + 4), path.name, fill=(0, 0, 0))
        sheet.save(folder / f"sheet-{number}.png")
