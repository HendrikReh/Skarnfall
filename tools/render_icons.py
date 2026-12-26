"""Renders interface icons (from the game's own models) and the app icon.

    Blender -b --factory-startup -P tools/render_icons.py -- assets/icons tools/icon.png
    Blender -b --factory-startup -P tools/render_icons.py -- some/folder - 640    # large, without the app icon
    Blender -b --factory-startup -P tools/render_icons.py -- assets/icons - 176 sexton tower_mines    # only these
"""
import math
import os
import sys

import bpy
import numpy as np
from mathutils import Vector

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import build_models as bm
from build_models import Part, xf


def ore():
    b = Part("base")
    b.crystal("x_amber", 0.26, 1.15, (0, 0, 0), (8, -6, 10))
    b.crystal("x_amber", 0.19, 0.8, (0.26, 0.05, 0), (4, 24, 40))
    b.crystal("x_amber", 0.17, 0.66, (-0.26, 0.0, 0), (6, -28, 20))
    b.rock("rock_dk", 0.42, (0, 0, -0.02), (1.1, 1, 0.4), 31)


def strike():
    b = Part("base")
    b.cyl("lamp", 0.16, 2.3, (0, 0, 0.05), r2=0.30, seg=20)
    for r in (0.45, 0.78):
        b.lathe("orange", [(r, 0), (r + 0.09, 0.05), (r, 0.10)], (0, 0, 0), seg=32)
    for i in range(8):
        a = math.tau * i / 8
        b.crystal("x_amber", 0.07, 0.5, (0.42 * math.cos(a), 0.42 * math.sin(a), 0.05), (-40 * math.sin(a), 40 * math.cos(a), 0), 5)


def overclock():
    b = Part("base")
    m = (62, 0, 20)
    b.lathe("teal", [(0.40, -0.12), (0.72, -0.12), (0.76, 0), (0.72, 0.12), (0.40, 0.12)], (0, 0, 0.9), m, 32)
    rot = xf(rot=m).to_3x3()
    for i in range(10):
        a = math.tau * i / 10
        b.box("teal", (0.24, 0.22, 0.22), Vector((0, 0, 0.9)) + rot @ Vector((0.80 * math.cos(a), 0.80 * math.sin(a), 0)), (62, 0, 20 + math.degrees(a)), 0.04)
    bolt = [(0.10, 0.52), (-0.30, -0.06), (-0.04, -0.06), (-0.12, -0.52), (0.30, 0.10), (0.04, 0.10)]
    b.sheet("lamp", [(x * 1.25, y * 1.25, 0) for x, y in bolt], 0.16, xf((0, 0, 0.9), m))


# Full game emission burns out to white at icon size.
for k, v in bm.MATS.items():
    if v[4] > 1:
        bm.MATS[k] = (*v[:4], v[4] * (0.16 if k.startswith("x_") else 0.35), v[5])

bm.MODELS.update(ore=ore, icon_strike=strike, icon_overclock=overclock)


def stage(size, samples, transparent):
    sc = bpy.context.scene
    sc.render.engine = "CYCLES"
    sc.cycles.samples = samples
    sc.cycles.use_denoising = True
    try:
        p = bpy.context.preferences.addons["cycles"].preferences
        p.compute_device_type = "METAL"
        p.get_devices()
        for d in p.devices:
            d.use = True
        sc.cycles.device = "GPU"
    except Exception:
        pass
    sc.render.film_transparent = transparent
    sc.render.resolution_x = sc.render.resolution_y = size
    sc.render.image_settings.file_format = "PNG"
    sc.render.image_settings.color_mode = "RGBA"
    for rot, e, col in (((50, 10, 40), 4.5, (1, 0.92, 0.8)), ((60, 0, -130), 2.2, (0.5, 0.7, 1.0))):
        s = bpy.data.objects.new("sun", bpy.data.lights.new("sun", "SUN"))
        s.data.energy, s.data.color = e, col
        s.rotation_euler = [math.radians(a) for a in rot]
        sc.collection.objects.link(s)
    sc.world = bpy.data.worlds.new("w")
    sc.world.use_nodes = True
    bg = next(n for n in sc.world.node_tree.nodes if n.type == "BACKGROUND")
    bg.inputs[0].default_value = (0.6, 0.7, 0.8, 1)
    bg.inputs[1].default_value = 0.7
    cam = bpy.data.objects.new("cam", bpy.data.cameras.new("cam"))
    sc.collection.objects.link(cam)
    sc.camera = cam
    return sc, cam


def bounds(objs):
    bpy.context.view_layer.update()
    return [o.matrix_world @ v.co for o in objs if o.type == "MESH" for v in o.data.vertices]


def frame(cam, pts, elev, margin=1.08):
    cam.data.type = "ORTHO"
    cam.rotation_euler = (math.radians(90 - elev), 0, 0)
    r = cam.rotation_euler.to_matrix()
    loc = [r.transposed() @ p for p in pts]
    lo = [min(p[k] for p in loc) for k in range(2)]
    hi = [max(p[k] for p in loc) for k in range(2)]
    cam.data.ortho_scale = max(hi[0] - lo[0], hi[1] - lo[1]) * margin
    cam.location = r @ Vector(((lo[0] + hi[0]) / 2, (lo[1] + hi[1]) / 2, 50))


def rear_up(objs):
    """The worm lies straight in its file. Pose it bursting out of the ground."""
    curve = [Vector(p) for p in ((0, 1.06, 1.66), (0, 0.52, 1.80), (0, -0.02, 1.62), (0, -0.38, 1.20), (0, -0.54, 0.67), (0, -0.56, 0.12))]
    for o in objs:
        if o.name.startswith("seg_"):
            k = int(o.name[4:])
            if k >= len(curve):
                o.hide_render = True
                continue
            a, c = curve[max(k - 1, 0)], curve[min(k + 1, len(curve) - 1)]
            o.location = curve[k]
            o.rotation_euler = (math.atan2((a - c).z, (a - c).y), 0, 0)
        elif o.name.startswith("mound_"):
            a = math.radians(60 + 120 * int(o.name[6:]))
            o.location = (0.52 * math.cos(a), -0.56 + 0.52 * math.sin(a), 0)


def icon(name, path, turn, size):
    bm.build(name)
    objs = list(bpy.data.objects)
    for o in objs:
        if o.name.startswith(("lvl2", "lvl3", "footing")):
            o.hide_render = True
    if name == "sexton":
        rear_up(objs)
    e = bpy.data.objects.new("turn", None)
    bpy.context.scene.collection.objects.link(e)
    for o in objs:
        if o.parent is None:
            o.parent = e
    e.rotation_euler = (0, 0, math.radians(turn))
    sc, cam = stage(size, 48, True)
    frame(cam, bounds([o for o in objs if not o.hide_render]), 32)
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    print("ICON", name)


def app_icon(path):
    """The Beacon at dusk with something large behind it."""
    bm.build("beacon")
    beacon = list(bpy.data.objects)
    bm.PARTS.clear()
    bm.cathedral()
    for p in bm.PARTS:
        p.finish()
    boss = [o for o in bpy.data.objects if o not in beacon]
    for group, loc, rot, s in ((beacon, (0, 0, -0.3), 160, 1.0), (boss, (0.3, 6.6, -0.6), 176, 1.55)):
        e = bpy.data.objects.new("g", None)
        bpy.context.scene.collection.objects.link(e)
        for o in group:
            if o.parent is None:
                o.parent = e
        e.location, e.rotation_euler, e.scale = loc, (0, 0, math.radians(rot)), (s,) * 3
    bpy.ops.mesh.primitive_plane_add(size=300, location=(0, 0, -0.3))
    g = bpy.data.materials.new("g")
    g.use_nodes = True
    n = next(n for n in g.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    n.inputs["Base Color"].default_value = (0.30, 0.12, 0.055, 1)
    bpy.context.object.data.materials.append(g)
    size = 1024
    sc, cam = stage(size, 160, True)
    bg = next(n for n in sc.world.node_tree.nodes if n.type == "BACKGROUND")
    bg.inputs[0].default_value = (0.9, 0.42, 0.22, 1)
    bg.inputs[1].default_value = 0.55
    cam.data.lens = 50
    cam.location = (0, -13.5, 2.0)
    cam.rotation_euler = (math.radians(94.5), 0, 0)
    sc.render.filepath = path
    bpy.ops.render.render(write_still=True)
    # Dusk sky behind the render, then the rounded Mac icon shape.
    img = bpy.data.images.load(path)
    px = np.array(img.pixels[:]).reshape(size, size, 4)
    y = np.linspace(0, 1, size)[:, None, None]
    top, mid = np.array([0.05, 0.13, 0.16]), np.array([0.97, 0.47, 0.17])
    k = np.clip((y - 0.28) / 0.72, 0, 1) ** 0.7
    sky = (mid * (1 - k) + top * k) * np.ones((size, size, 1))
    a = px[..., 3:4]
    rgb = px[..., :3] * a + sky * (1 - a)
    m, r = 100, 185
    yy, xx = np.mgrid[0:size, 0:size] + 0.5
    half = size / 2 - m
    q = np.maximum(np.abs(np.stack([xx, yy]) - size / 2) - (half - r), 0)
    d = (q[0] ** 4 + q[1] ** 4) ** 0.25 - r
    mask = np.clip(0.5 - d, 0, 1)
    out = np.dstack([rgb, mask])
    # Fit the picture into the shape instead of cropping its edges.
    idx = np.clip(((np.arange(size) + 0.5 - size / 2) * (size / 2) / half + size / 2), 0, size - 1).astype(int)
    out[..., :3] = rgb[idx][:, idx]
    img.pixels = out.ravel().tolist()
    img.filepath_raw = path
    img.file_format = "PNG"
    img.save()
    print("ICON app")


if __name__ == "__main__":
    args = sys.argv[sys.argv.index("--") + 1:]
    out, app = os.path.abspath(args[0]), args[1]
    size = int(args[2]) if len(args) > 2 else 176
    os.makedirs(out, exist_ok=True)
    names = [n for n in bm.MODELS if n.startswith(("tower_", "icon_"))] + ["nib", "drudge", "veil", "brooder", "chorister", "bulwark", "cathedral", "sexton", "beacon", "ore"]
    names = [n for n in names if n in args[3:]] or names
    for n in names:
        icon(n, os.path.join(out, n + ".png"), 150 if n == "veil" else 208 if n == "sexton" else 215 if n.startswith("tower_") else 0 if n.startswith("icon_") or n == "ore" else 205, size)
    if app != "-":
        app_icon(os.path.abspath(app))
