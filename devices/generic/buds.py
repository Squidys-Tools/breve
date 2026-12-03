# Stemless earbuds, shown as their charging case: a squircle of a case, lid closed, in a light
# bronze, as a dark case disappears on the black notch. The model is "Samsung Galaxy Buds Live" by
# DatSketch (CC BY 4.0, see buds/LICENSE), in buds/source.glb as downloaded; it is recoloured and
# its logo left out.
import os

import bpy

from shapes import imported, refinish

SOURCE = os.path.join(os.path.dirname(os.path.abspath(__file__)), "buds", "source.glb")


def build():
    parts = imported(SOURCE, lambda obj: obj.active_material.name != "Logo")
    refinish(bpy.data.materials["Body"], colour=(0.62, 0.42, 0.3), roughness=0.22, metallic=0.0)
    refinish(bpy.data.materials["Matte"], colour=(0.5, 0.34, 0.25), roughness=0.6, metallic=0.0)
    refinish(bpy.data.materials["Gray"], colour=(0.3, 0.3, 0.3), roughness=0.6)
    return parts
