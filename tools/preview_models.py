"""Renders a contact sheet of the exported GLBs, for checking the art.

    Blender -b --factory-startup -P tools/preview_models.py -- assets/models shots/sheet.png name [name...]
"""
import math
import os
import sys

import bpy
from mathutils import Vector

src, out, *names = sys.argv[sys.argv.index("--") + 1:]
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
cols = math.ceil(math.sqrt(len(names) * 1.6))
rows = math.ceil(len(names) / cols)
STEP = 3.0
for i, n in enumerate(names):
    before = set(bpy.data.objects)
    bpy.ops.import_scene.gltf(filepath=os.path.join(os.path.abspath(src), n + ".glb"))
    new = [o for o in bpy.data.objects if o not in before]
    bpy.context.view_layer.update()
    pts = [o.matrix_world @ Vector(c) for o in new if o.type == "MESH" for c in o.bound_box]
    lo = Vector([min(p[k] for p in pts) for k in range(3)])
    hi = Vector([max(p[k] for p in pts) for k in range(3)])
    s = 2.1 / max(hi - lo)
    e = bpy.data.objects.new(n, None)
    sc.collection.objects.link(e)
    for o in new:
        if o.parent is None:
            o.parent = e
    e.scale = (s,) * 3
    e.rotation_euler = (0, 0, math.radians(145))
    e.location = ((i % cols) * STEP, -(i // cols) * STEP * 1.15, -lo.z * s)

bpy.ops.mesh.primitive_plane_add(size=200)
m = bpy.data.materials.new("floor")
m.use_nodes = True
next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED").inputs["Base Color"].default_value = (0.32, 0.22, 0.15, 1)
bpy.context.object.data.materials.append(m)

sun = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
sun.data.energy, sun.data.angle, sun.data.color = 4.0, 0.06, (1, 0.9, 0.75)
sun.rotation_euler = (math.radians(48), math.radians(12), math.radians(35))
sc.collection.objects.link(sun)
sc.world = bpy.data.worlds.new("w")
sc.world.use_nodes = True
bg = next((n for n in sc.world.node_tree.nodes if n.type == "BACKGROUND"), None) or sc.world.node_tree.nodes.new("ShaderNodeBackground")
bg.inputs[0].default_value = (0.35, 0.45, 0.6, 1)
bg.inputs[1].default_value = 0.6

cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
sc.collection.objects.link(cam)
cam.data.type = "ORTHO"
cam.data.ortho_scale = cols * STEP * 1.02
mid = Vector(((cols - 1) * STEP / 2, -(rows - 1) * STEP * 1.15 / 2, 0.7))
cam.rotation_euler = (math.radians(55), 0, 0)
cam.location = mid + Vector((0, -math.sin(math.radians(55)), math.cos(math.radians(55)))) * 40
sc.camera = cam
sc.render.engine = "CYCLES"
sc.cycles.samples = 40
sc.cycles.use_denoising = True
try:
    p = bpy.context.preferences.addons["cycles"].preferences
    p.compute_device_type = "METAL"
    p.get_devices()
    for d in p.devices:
        d.use = True
    sc.cycles.device = "GPU"
except Exception as ex:
    print("GPU unavailable", ex)
sc.render.resolution_x = 1600
sc.render.resolution_y = int(1600 * (rows * STEP * 1.15 * 0.82 + 1.9) / (cols * STEP * 1.02))
sc.render.filepath = os.path.abspath(out)
bpy.ops.render.render(write_still=True)
