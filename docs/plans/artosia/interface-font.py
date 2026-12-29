"""Cuts the two lighter weights of the window's own typeface, Archivo SemiCondensed, from its SIL OFL source
(github.com/google/fonts, ofl/archivo), beside the heavier cuts the poster styles already bundle.

python -I docs/plans/artosia/interface-font.py "<Archivo[wdth,wght].ttf>" crates/artosia-slides/assets/warta/fonts
"""
import os, sys
from fontTools.ttLib import TTFont
from fontTools.varLib import instancer

FAMILY = "Archivo SemiCondensed"

source, out = sys.argv[1:3]
for weight in (400, 500):
    font = instancer.instantiateVariableFont(TTFont(source), {"wdth": 87.5, "wght": weight})
    for record in list(font["name"].names):
        if record.nameID in (16, 17, 21, 22, 25):
            font["name"].removeNames(nameID=record.nameID)
    for name_id, words in ((1, FAMILY), (2, str(weight)), (4, f"{FAMILY} {weight}"), (6, f"ArchivoSemiCondensed-{weight}")):
        font["name"].setName(words, name_id, 3, 1, 0x409)
        font["name"].setName(words, name_id, 1, 0, 0)
    font["OS/2"].usWeightClass, font["OS/2"].usWidthClass = weight, 4
    font.save(os.path.join(out, f"ArchivoSemiCondensed-{weight}.ttf"))
