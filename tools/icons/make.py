#!/usr/bin/env python3
"""Makes the "Bluecosm" icon theme: Lucide's icons, which Bluecosm's own screens use, under the names that
GNOME and COSMIC apps ask for. Other icons come from COSMIC's theme and then GNOME's.

    pip install picosvg
    npm pack lucide-static@1.96.0 && tar xzf lucide-static-1.96.0.tgz
    tools/icons/make.py package/icons

Apps colour the shapes of an icon and not its lines, so the lines become shapes here.
"""

import shutil
import sys
from pathlib import Path

from picosvg.svg import SVG

NAMES = Path(__file__).with_name("names.txt")
THEME = Path(__file__).parents[2] / "system_files/usr/share/icons/Bluecosm"
INDEX = """[Icon Theme]
Name=Bluecosm
Comment=The line icons of Bluecosm's desktop, from Lucide
Inherits=Cosmic,Adwaita,hicolor
Example=folder
Directories=symbolic

[symbolic]
Context=Actions
Size=16
MinSize=8
MaxSize=512
Type=Scalable
"""


def shapes(file: Path) -> str:
    """The icon with every line as a shape."""
    svg = file.read_text().replace("currentColor", "#000000")
    paths = SVG.fromstring(svg).topicosvg().shapes()
    lines = "".join(f'<path d="{shape.as_path().round_floats(2).d}"/>' for shape in paths)
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" width="16" height="16" viewBox="0 0 24 24" fill="#222">'
        f"{lines}</svg>\n"
    )


def main() -> None:
    source = Path(sys.argv[1])
    folder = THEME / "symbolic"
    shutil.rmtree(THEME, ignore_errors=True)
    folder.mkdir(parents=True)
    (THEME / "index.theme").write_text(INDEX)
    shutil.copy(source.parent / "LICENSE", THEME / "LICENSE")
    count = 0
    for line in NAMES.read_text().splitlines():
        icon, _, names = line.partition(":")
        if not names or line.startswith("#"):
            continue
        svg = shapes(source / f"{icon}.svg")
        for name in names.split():
            file = folder / f"{name}-symbolic.svg"
            if file.exists():
                sys.exit(f"{name} is there twice")
            file.write_text(svg)
            count += 1
    print(f"{count} icons in {THEME}")


if __name__ == "__main__":
    main()
