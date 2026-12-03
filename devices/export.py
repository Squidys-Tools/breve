# Exports a headset as the model.glb topsy renders its turntable from: the final, smoothed meshes,
# each material reduced to its Principled BSDF's base colour, metallic and roughness values, and
# ambient occlusion baked into the vertex colours, which topsy reads as occlusion, not colour.
# usage: blender --background --factory-startup --python devices/export.py -- <source> <model.glb>
#   source: a model.blend or a generic shape's module (devices/generic/over_ear.py)
#   (or `cargo devices generic` / `cargo devices render <folder>`)
import importlib
import os
import sys

import bpy

HERE = os.path.dirname(os.path.abspath(__file__))
for path in (HERE, os.path.join(HERE, "generic")):
    if path not in sys.path:
        sys.path.insert(0, path)

OCCLUSION = "occlusion"
# Enough to smooth the bake on parts as small as a bud's tip.
AO_SAMPLES = 128
# Triangles in the whole model: past this the file grows and the card shows no more detail.
BUDGET = 24000


def args():
    rest = sys.argv[sys.argv.index("--") + 1 :]
    if len(rest) != 2:
        sys.exit("usage: blender -b -P export.py -- <source> <model.glb>")
    return rest[0], rest[1]


def load(source):
    if source.endswith(".py"):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        importlib.import_module(os.path.splitext(os.path.basename(source))[0]).build()
    else:
        bpy.ops.wm.open_mainfile(filepath=source)


def meshes():
    return [o for o in bpy.context.scene.objects if o.type in ("MESH", "CURVE") and o.visible_get()]


def apply_modifiers():
    """Turn every part into the mesh it renders as, so the bake lands on the final vertices."""
    bpy.ops.object.select_all(action="DESELECT")
    for obj in meshes():
        obj.select_set(True)
    bpy.context.view_layer.objects.active = meshes()[0]
    bpy.ops.object.convert(target="MESH")


def triangles(obj):
    return sum(len(polygon.vertices) - 2 for polygon in obj.data.polygons)


def decimate():
    """Bring the whole model under BUDGET triangles, each part in proportion; a card is 112 px."""
    total = sum(triangles(obj) for obj in meshes())
    if total <= BUDGET:
        return
    for obj in meshes():
        modifier = obj.modifiers.new("budget", "DECIMATE")
        modifier.ratio = BUDGET / total
        modifier.use_collapse_triangulate = True
        bpy.context.view_layer.objects.active = obj
        bpy.ops.object.modifier_apply(modifier=modifier.name)


def flatten_materials():
    """Keep each Principled BSDF's own values; procedural detail plugged into them is Cycles'."""
    for material in bpy.data.materials:
        if not material.use_nodes:
            continue
        tree = material.node_tree
        for node in tree.nodes:
            if node.type != "BSDF_PRINCIPLED":
                continue
            for name in ("Base Color", "Metallic", "Roughness", "Normal", "Coat Normal"):
                for link in list(node.inputs[name].links):
                    tree.links.remove(link)


def bake_occlusion():
    scene = bpy.context.scene
    scene.render.engine = "CYCLES"
    scene.cycles.samples = AO_SAMPLES
    scene.world = scene.world or bpy.data.worlds.new("export")
    # The distance AO looks for occluders, in metres: a crease's depth, not the whole headset.
    scene.world.light_settings.distance = 0.01
    for obj in meshes():
        attributes = obj.data.color_attributes
        layer = attributes.get(OCCLUSION) or attributes.new(OCCLUSION, "BYTE_COLOR", "POINT")
        attributes.active_color = layer
        obj.select_set(True)
    bpy.ops.object.bake(type="AO", target="VERTEX_COLORS")


def main():
    source, out = args()
    load(source)
    apply_modifiers()
    decimate()
    flatten_materials()
    bake_occlusion()
    bpy.ops.export_scene.gltf(
        filepath=out,
        export_format="GLB",
        use_selection=False,
        export_apply=True,
        export_normals=True,
        export_texcoords=False,
        export_vertex_color="ACTIVE",
        export_all_vertex_colors=False,
        export_materials="EXPORT",
        export_cameras=False,
        export_lights=False,
        export_yup=False,
    )


main()
