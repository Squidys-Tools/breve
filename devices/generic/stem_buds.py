# Stem earbuds, shown as their charging case: a glossy white pebble of a case, lid closed, its
# status light to the front. The model is "AirPods Pro" by eltayerkebulan (CC BY 4.0, see
# stem-buds/LICENSE), in stem-buds/source.glb as downloaded; the printing on its back is left out.
import math
import os

import bpy

from shapes import imported, refinish

SOURCE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "stem-buds", "source.glb")
# The regulatory text on the back, a few pixels of noise on the card.
PRINTING = {"Plastic", "Metal_2"}


def build():
    # As modelled, the light faces away from the camera.
    parts = imported(SOURCE, lambda obj: obj.active_material.name not in PRINTING, math.pi)
    refinish(bpy.data.materials["Plastic_1"], colour=(0.86, 0.86, 0.85), roughness=0.18)
    return parts
