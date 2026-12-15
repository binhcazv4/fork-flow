"""Prepare the font locally from the user's own Flow source checkout; no bundled font."""
from pathlib import Path
import sys
from fontTools.ttLib import TTFont
from fontTools.varLib.instancer import instantiateVariableFont
source = Path(sys.argv[1]) / 'public/fonts/figtree/Figtree-Variable.woff2'
if not source.is_file():
    raise SystemExit('Figtree not found in the local Flow checkout')
font = TTFont(source)
font.flavor = None
instantiateVariableFont(font, {'wght': 400}, inplace=True)
font.save(Path(__file__).resolve().parents[1] / 'assets/Figtree.ttf')
