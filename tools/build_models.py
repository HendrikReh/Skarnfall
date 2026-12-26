"""Generates every Skarnfall model as a GLB.

    Blender -b --factory-startup -P tools/build_models.py -- assets/models [--preview shots/models.png] [names...]

Conventions the game relies on:
  * models face +Y in Blender, which becomes -Z (forward) in Bevy
  * bug legs are nodes called leg_l0.. / leg_r0.., wings wing_l / wing_r, pivoted at the joint
  * the sandworm is a chain of nodes seg_0 (head) to seg_8 (tail), each facing +Y around its own
    centre; the game bends the chain along the road. mound_0..2 are the earth it pushes up
  * minefields have nodes mine_0.., hidden when spent
  * the barricade stands across the road (+Y is where the creatures go); its coils wire_0.. shiver
  * turrets have `yaw` > `pitch` > `muzzle*` nodes; `lvl2*` / `lvl3*` nodes appear when upgraded
"""
import math
import os
import random
import sys

import bmesh
import bpy
from mathutils import Euler, Matrix, Vector

TAU = math.tau

# name: (base colour, metallic, roughness, emission colour, emission strength, alpha)
MATS = {
    # The Compact: enamelled civic hardware
    "enamel": ((0.80, 0.74, 0.60), 0.0, 0.38, None, 0, 1),
    "enamel_dk": ((0.42, 0.40, 0.34), 0.1, 0.5, None, 0, 1),
    "orange": ((0.90, 0.26, 0.05), 0.0, 0.42, None, 0, 1),
    "teal": ((0.05, 0.30, 0.31), 0.1, 0.45, None, 0, 1),
    "steel": ((0.20, 0.22, 0.24), 0.85, 0.36, None, 0, 1),
    "gun": ((0.05, 0.055, 0.065), 0.8, 0.42, None, 0, 1),
    "brass": ((0.72, 0.46, 0.16), 0.95, 0.30, None, 0, 1),
    "concrete": ((0.36, 0.34, 0.31), 0.0, 0.92, None, 0, 1),
    "canvas": ((0.40, 0.33, 0.21), 0.0, 0.95, None, 0, 1),
    "timber": ((0.33, 0.20, 0.10), 0.0, 0.85, None, 0, 1),
    "wire": ((0.27, 0.28, 0.29), 0.75, 0.42, None, 0, 1),
    "rubber": ((0.03, 0.03, 0.03), 0.0, 0.8, None, 0, 1),
    "lamp": ((1.0, 0.80, 0.42), 0.0, 0.3, (1.0, 0.66, 0.25), 14, 1),
    "visor": ((1.0, 0.55, 0.12), 0.0, 0.2, (1.0, 0.45, 0.08), 3, 1),
    "status": ((0.2, 1.0, 0.6), 0.0, 0.3, (0.1, 1.0, 0.5), 5, 1),
    "arc": ((0.5, 0.75, 1.0), 0.0, 0.2, (0.25, 0.55, 1.0), 12, 1),
    "cryo": ((0.6, 0.95, 1.0), 0.0, 0.15, (0.2, 0.8, 1.0), 5, 1),
    "lance": ((1.0, 0.4, 0.5), 0.0, 0.2, (1.0, 0.12, 0.22), 11, 1),
    "glass": ((0.75, 0.9, 0.95), 0.0, 0.08, None, 0, 0.28),
    # The Skarn: basalt shell, crystal ore
    "shell": ((0.055, 0.050, 0.065), 0.25, 0.42, None, 0, 1),
    "shell_lt": ((0.15, 0.13, 0.155), 0.2, 0.5, None, 0, 1),
    "shell_rust": ((0.23, 0.085, 0.05), 0.15, 0.5, None, 0, 1),
    "flesh": ((0.30, 0.10, 0.13), 0.0, 0.55, None, 0, 1),
    "hide": ((0.34, 0.235, 0.15), 0.05, 0.62, None, 0, 1),
    "hide_dk": ((0.15, 0.10, 0.075), 0.1, 0.55, None, 0, 1),
    "x_cyan": ((0.2, 0.9, 1.0), 0.0, 0.15, (0.05, 0.75, 1.0), 6, 1),
    "x_amber": ((1.0, 0.6, 0.15), 0.0, 0.15, (1.0, 0.40, 0.04), 6, 1),
    "x_green": ((0.5, 1.0, 0.25), 0.0, 0.15, (0.30, 1.0, 0.08), 6, 1),
    "x_violet": ((0.7, 0.4, 1.0), 0.0, 0.15, (0.50, 0.14, 1.0), 7, 1),
    "x_rose": ((1.0, 0.5, 0.7), 0.0, 0.15, (1.0, 0.16, 0.42), 7, 1),
    "x_sulphur": ((1.0, 0.92, 0.25), 0.0, 0.15, (1.0, 0.80, 0.05), 6, 1),
    "x_white": ((1.0, 0.95, 0.9), 0.0, 0.15, (1.0, 0.78, 0.60), 10, 1),
    "wing": ((0.62, 0.38, 0.95), 0.0, 0.25, (0.30, 0.08, 0.60), 1.2, 0.5),
    "sac": ((1.0, 0.42, 0.10), 0.0, 0.2, (1.0, 0.26, 0.03), 2.2, 0.82),
    # Landscape (left neutral, tinted per map in game)
    "rock": ((0.33, 0.27, 0.23), 0.0, 0.95, None, 0, 1),
    "rock_dk": ((0.17, 0.145, 0.135), 0.0, 0.9, None, 0, 1),
    "stalk": ((0.24, 0.30, 0.20), 0.0, 0.85, None, 0, 1),
    "frond": ((0.52, 0.20, 0.16), 0.0, 0.7, None, 0, 1),
    "bone": ((0.70, 0.62, 0.47), 0.0, 0.75, None, 0, 1),
    "ice": ((0.45, 0.68, 0.86), 0.0, 0.10, (0.10, 0.32, 0.55), 0.35, 1),
    "bulb": ((0.95, 0.75, 0.35), 0.0, 0.4, (1.0, 0.55, 0.15), 2.2, 1),
    "void": ((0.004, 0.003, 0.006), 0.0, 1.0, None, 0, 1),
}


def material(name):
    if name in bpy.data.materials:
        return bpy.data.materials[name]
    base, metal, rough, em, strength, alpha = MATS[name]
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    b = next(n for n in m.node_tree.nodes if n.type == "BSDF_PRINCIPLED")
    b.inputs["Base Color"].default_value = (*base, 1)
    b.inputs["Metallic"].default_value = metal
    b.inputs["Roughness"].default_value = rough
    if em:
        b.inputs["Emission Color"].default_value = (*em, 1)
        b.inputs["Emission Strength"].default_value = strength
    if alpha < 1:
        b.inputs["Alpha"].default_value = alpha
        m.surface_render_method = "BLENDED"
    m.use_backface_culling = name not in ("wing", "frond")
    return m


def xf(loc=(0, 0, 0), rot=(0, 0, 0), scale=(1, 1, 1)):
    if isinstance(scale, (int, float)):
        scale = (scale,) * 3
    r = Euler([math.radians(a) for a in rot]).to_matrix().to_4x4()
    return Matrix.Translation(loc) @ r @ Matrix.Diagonal((*scale, 1))


class Part:
    """One glTF node: a mesh assembled from primitives, with its origin at `pivot`."""

    def __init__(self, name, pivot=(0, 0, 0), parent=None):
        self.name, self.pivot, self.parent = name, Vector(pivot), parent
        self.bm = bmesh.new()
        self.slots = []
        self.obj = None
        PARTS.append(self)

    def _add(self, bm, mat, m, smooth=True):
        if mat not in self.slots:
            self.slots.append(mat)
        idx = self.slots.index(mat)
        bm.transform(m)
        if m.determinant() < 0:
            bmesh.ops.reverse_faces(bm, faces=bm.faces)
        for f in bm.faces:
            f.material_index = idx
            f.smooth = smooth
        me = bpy.data.meshes.new("tmp")
        bm.to_mesh(me)
        bm.free()
        self.bm.from_mesh(me)
        bpy.data.meshes.remove(me)
        return self

    def box(self, mat, size, loc=(0, 0, 0), rot=(0, 0, 0), bevel=0.03, taper=1.0):
        bm = bmesh.new()
        bmesh.ops.create_cube(bm, size=1)
        for v in bm.verts:
            k = taper if v.co.z > 0 else 1.0
            v.co = Vector((v.co.x * size[0] * k, v.co.y * size[1] * k, v.co.z * size[2]))
        if bevel:
            bmesh.ops.bevel(bm, geom=bm.edges[:], offset=min(bevel, min(size) * 0.3),
                            segments=2, profile=0.6, affect="EDGES")
        return self._add(bm, mat, xf(loc, rot))

    def cyl(self, mat, r, h, loc=(0, 0, 0), rot=(0, 0, 0), r2=None, seg=16, bevel=0.0):
        """Cylinder or cone standing on `loc`, growing along local +Z."""
        bm = bmesh.new()
        r2 = r if r2 is None else r2
        bmesh.ops.create_cone(bm, cap_ends=True, segments=seg, radius1=r, radius2=max(r2, 1e-4), depth=h)
        bmesh.ops.translate(bm, verts=bm.verts, vec=(0, 0, h / 2))
        if bevel:
            rims = [e for e in bm.edges if abs(e.verts[0].co.z - e.verts[1].co.z) < 1e-5]
            bmesh.ops.bevel(bm, geom=rims, offset=bevel, segments=2, profile=0.6, affect="EDGES")
        return self._add(bm, mat, xf(loc, rot))

    def ball(self, mat, r, loc=(0, 0, 0), scale=(1, 1, 1), rot=(0, 0, 0), seg=16, rings=10, flat=None):
        """Sphere; `flat` squashes everything below the equator to make a shell plate."""
        bm = bmesh.new()
        bmesh.ops.create_uvsphere(bm, u_segments=seg, v_segments=rings, radius=r)
        if flat is not None:
            for v in bm.verts:
                if v.co.z < 0:
                    v.co.z *= flat
        return self._add(bm, mat, xf(loc, rot, scale))

    def crystal(self, mat, r, h, loc=(0, 0, 0), rot=(0, 0, 0), sides=6, waist=0.72):
        """Faceted crystal: a prism that swells slightly, then comes to a point."""
        bm = bmesh.new()
        rings = [(r * 0.7, 0), (r, h * 0.22), (r * 0.86, h * waist)]
        loops = []
        for rad, z in rings:
            loops.append([bm.verts.new((rad * math.cos(TAU * i / sides), rad * math.sin(TAU * i / sides), z))
                          for i in range(sides)])
        tip = bm.verts.new((r * 0.12, 0, h))
        for a, b in zip(loops, loops[1:]):
            for i in range(sides):
                j = (i + 1) % sides
                bm.faces.new((a[i], a[j], b[j], b[i]))
        for i in range(sides):
            bm.faces.new((loops[-1][i], loops[-1][(i + 1) % sides], tip))
        bm.faces.new(list(reversed(loops[0])))
        return self._add(bm, mat, xf(loc, rot), smooth=False)

    def tube(self, mat, pts, radii, seg=8):
        bm = bmesh.new()
        pts = [Vector(p) for p in pts]
        loops = []
        for i, p in enumerate(pts):
            d = (pts[min(i + 1, len(pts) - 1)] - pts[max(i - 1, 0)]).normalized()
            q = Vector((0, 0, 1)).rotation_difference(d)
            loops.append([bm.verts.new(p + q @ Vector((radii[i] * math.cos(TAU * k / seg),
                                                       radii[i] * math.sin(TAU * k / seg), 0)))
                          for k in range(seg)])
        for a, b in zip(loops, loops[1:]):
            for k in range(seg):
                j = (k + 1) % seg
                bm.faces.new((a[k], a[j], b[j], b[k]))
        bm.faces.new(list(reversed(loops[0])))
        bm.faces.new(loops[-1])
        return self._add(bm, mat, Matrix.Identity(4))

    def coil(self, mat, r, wire, a, b, turns, seed=0, seg=4):
        """Barbed wire: a loose helix from point a to point b along X, with a barb every so often."""
        rnd = random.Random(seed)
        a, b = Vector(a), Vector(b)
        n = turns * 12
        bm = bmesh.new()
        wob = [rnd.uniform(0.88, 1.10) for _ in range(turns + 2)]
        loops, barbs = [], []
        for i in range(n + 1):
            t = i / n
            q = TAU * i / 12
            k = i // 12
            rad = r * (wob[k] + (wob[k + 1] - wob[k]) * (i % 12) / 12)
            out = Vector((0, math.cos(q), math.sin(q)))
            p = a.lerp(b, t) + out * rad
            tan = ((b - a) / n + Vector((0, -math.sin(q), math.cos(q))) * rad * TAU / 12).normalized()
            side = tan.cross(out).normalized()
            loops.append([bm.verts.new(p + (out * math.cos(TAU * s / seg) + side * math.sin(TAU * s / seg)) * wire) for s in range(seg)])
            if i % 4 == 2:
                barbs.append((p, out, side))
        for u, v in zip(loops, loops[1:]):
            for s in range(seg):
                j = (s + 1) % seg
                bm.faces.new((u[s], u[j], v[j], v[s]))
        for p, out, side in barbs:
            for d in (out + side, side - out):
                d = d.normalized() * wire * 4.2
                w = d.cross(out + side * 0.3).normalized() * wire * 0.9
                f = [bm.verts.new(p + v) for v in (d, w, -d, -w)]
                bm.faces.new(f)
                bm.faces.new([bm.verts.new(v.co) for v in reversed(f)])
        return self._add(bm, mat, Matrix.Identity(4))

    def lathe(self, mat, profile, loc=(0, 0, 0), rot=(0, 0, 0), seg=24):
        bm = bmesh.new()
        loops = [[bm.verts.new((r * math.cos(TAU * k / seg), r * math.sin(TAU * k / seg), z)) for k in range(seg)]
                 for r, z in profile]
        for a, b in zip(loops, loops[1:]):
            for k in range(seg):
                j = (k + 1) % seg
                bm.faces.new((a[k], a[j], b[j], b[k]))
        bm.faces.new(list(reversed(loops[0])))
        bm.faces.new(loops[-1])
        return self._add(bm, mat, xf(loc, rot))

    def sheet(self, mat, outline, thick=0.02, m=None):
        """Thin flat panel from a 2D outline (x, y, z)."""
        bm = bmesh.new()
        f = bm.faces.new([bm.verts.new(p) for p in outline])
        ext = bmesh.ops.extrude_face_region(bm, geom=[f])
        bmesh.ops.translate(bm, verts=[v for v in ext["geom"] if isinstance(v, bmesh.types.BMVert)], vec=(0, 0, thick))
        bmesh.ops.recalc_face_normals(bm, faces=bm.faces)
        return self._add(bm, mat, m or Matrix.Identity(4))

    def rock(self, mat, r, loc=(0, 0, 0), scale=(1, 1, 1), seed=0, rough=0.28, sub=2):
        rnd = random.Random(seed)
        bm = bmesh.new()
        bmesh.ops.create_icosphere(bm, subdivisions=sub, radius=r)
        # Chop with random planes for hard, quarried facets.
        for _ in range(9):
            n = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-0.4, 1))).normalized()
            d = r * rnd.uniform(0.62, 0.9)
            for v in bm.verts:
                over = v.co.dot(n) - d
                if over > 0:
                    v.co -= n * over
        for v in bm.verts:
            v.co += Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-1, 1))) * r * rough * 0.18
        return self._add(bm, mat, xf(loc, (0, 0, rnd.uniform(0, 360)), scale), smooth=False)

    def finish(self):
        self.bm.transform(Matrix.Translation(-self.pivot))
        me = bpy.data.meshes.new(self.name)
        self.bm.to_mesh(me)
        self.bm.free()
        for s in self.slots:
            me.materials.append(material(s))
        if me.polygons:
            me.set_sharp_from_angle(angle=math.radians(38))
        self.obj = bpy.data.objects.new(self.name, me if me.polygons else None)
        bpy.context.scene.collection.objects.link(self.obj)
        origin = self.pivot
        if self.parent:
            self.obj.parent = self.parent.obj
            origin = self.pivot - self.parent.pivot
        self.obj.location = origin


PARTS = []

# --------------------------------------------------------------------------- the Skarn


def legs(body, n, hips_y, hip_x, hip_z, reach, knee, foot_r, mat="shell", joint="shell_lt", splay=0.25, claw=None):
    """n pairs of jointed legs, each its own node pivoted at the hip."""
    for i in range(n):
        y = hips_y[i]
        t = (i / max(n - 1, 1)) - 0.5
        for side, s in (("l", -1), ("r", 1)):
            hip = Vector((s * hip_x, y, hip_z))
            kn = hip + Vector((s * reach * 0.52, -t * reach * splay * 2, knee))
            ft = Vector((s * (hip_x + reach), y - t * reach * splay * 5, 0.0))
            p = Part(f"leg_{side}{i}", hip, body)
            p.tube(mat, [hip, hip.lerp(kn, 0.5) + Vector((0, 0, knee * 0.12)), kn], [foot_r * 1.5, foot_r * 2.1, foot_r * 1.3], 7)
            p.ball(joint, foot_r * 1.75, kn, seg=8, rings=6)
            p.tube(mat, [kn, kn.lerp(ft, 0.35) + Vector((s * reach * 0.06, 0, 0)), ft], [foot_r * 1.4, foot_r * 1.7, foot_r * 0.35], 7)
            if claw:
                p.crystal(claw, foot_r * 1.1, foot_r * 5, kn, (0, s * 25, 0), 5)


def nib():
    b = Part("body")
    b.ball("shell", 0.25, (0, -0.02, 0.24), (1.0, 1.15, 0.85), flat=0.45)
    b.ball("shell_lt", 0.19, (0, 0.18, 0.21), (1.05, 0.9, 0.75), flat=0.4)
    b.crystal("x_cyan", 0.085, 0.36, (0, -0.10, 0.38), (24, 0, 0))
    b.crystal("x_cyan", 0.05, 0.22, (0.09, -0.02, 0.38), (12, 24, 0))
    b.crystal("x_cyan", 0.05, 0.20, (-0.09, -0.04, 0.38), (14, -26, 0))
    for s in (-1, 1):
        b.ball("x_cyan", 0.032, (s * 0.09, 0.335, 0.24), seg=8, rings=6)
        b.tube("shell_lt", [(s * 0.08, 0.32, 0.15), (s * 0.12, 0.42, 0.12), (s * 0.05, 0.50, 0.11)], [0.03, 0.026, 0.008], 6)
    legs(b, 3, [0.14, 0.0, -0.14], 0.17, 0.20, 0.27, 0.13, 0.018)


def drudge():
    b = Part("body")
    # Overlapping trilobite plates, widest at the shoulder.
    for i in range(7):
        t = i / 6
        w = 0.40 * (1 - 0.62 * t ** 1.6)
        b.ball("shell_rust" if i % 2 else "shell", 0.5, (0, 0.34 - i * 0.165, 0.33 - 0.03 * t), (w * 2, 0.34, 0.50 - 0.16 * t),
               (-14, 0, 0), flat=0.35, seg=18)
        if i < 6:
            b.crystal("x_amber", 0.052 - 0.004 * i, 0.24 - 0.02 * i, (0, 0.28 - i * 0.165, 0.53 - 0.05 * t), (28, 0, 0))
        for s in (-1, 1):
            b.tube("shell_lt", [(s * w * 0.85, 0.32 - i * 0.165, 0.28), (s * (w + 0.10), 0.22 - i * 0.165, 0.18)], [0.035, 0.008], 6)
    # Broad shovel head it ploughs with.
    b.ball("shell_lt", 0.5, (0, 0.52, 0.26), (0.92, 0.50, 0.36), (12, 0, 0), flat=0.25, seg=20)
    for s in (-1, 1):
        for k in range(2):
            b.ball("x_amber", 0.036 - 0.008 * k, (s * (0.17 + 0.09 * k), 0.70 - 0.05 * k, 0.325), seg=8, rings=6)
        b.tube("shell_lt", [(s * 0.36, 0.60, 0.20), (s * 0.44, 0.78, 0.16), (s * 0.34, 0.95, 0.14)], [0.05, 0.045, 0.01], 7)
    legs(b, 4, [0.30, 0.10, -0.12, -0.34], 0.27, 0.27, 0.36, 0.20, 0.026)


def bulwark():
    b = Part("body")
    b.ball("x_green", 0.80, (0, -0.05, 0.62), (0.95, 1.16, 0.62), flat=0.4, seg=20)
    rnd = random.Random(7)
    r = 0.155
    for q in range(-7, 8):
        for s in range(-7, 8):
            x = r * 1.74 * (q + s / 2)
            y = r * 1.52 * s - 0.05
            d = math.hypot(x / 0.86, (y + 0.05) / 1.06)
            if d > 1:
                continue
            top = 0.62 + 0.60 * math.sqrt(max(0.0, 1 - d * d * 0.86)) + rnd.uniform(-0.05, 0.09)
            tilt = (-(y + 0.05) * 26, x * 30, 30)
            b.cyl(rnd.choice(["shell", "shell", "shell_lt"]), r * 0.94, top - 0.42, (x * 0.9, y * 0.94, 0.42), tilt, r2=r * 0.88, seg=6, bevel=0.018)
    b.ball("shell", 0.5, (0, 1.02, 0.52), (0.98, 0.72, 0.66), flat=0.6)
    b.box("shell_lt", (0.84, 0.20, 0.40), (0, 1.32, 0.50), (-18, 0, 0), 0.07)
    for s in (-1, 1):
        b.ball("x_green", 0.055, (s * 0.26, 1.33, 0.76), seg=8, rings=6)
        b.tube("shell_lt", [(s * 0.40, 1.24, 0.44), (s * 0.56, 1.54, 0.40), (s * 0.36, 1.80, 0.34)], [0.11, 0.10, 0.03], 8)
    for i, y in enumerate((0.66, -0.05, -0.78)):
        for side, s in (("l", -1), ("r", 1)):
            hip = Vector((s * 0.72, y, 0.50))
            p = Part(f"leg_{side}{i}", hip, b)
            p.tube("shell", [hip, hip + Vector((s * 0.34, 0, 0.12)), hip + Vector((s * 0.44, 0, -0.20)), (s * 1.18, y, 0)],
                   [0.17, 0.20, 0.17, 0.20], 8)
            p.ball("shell_lt", 0.20, hip + Vector((s * 0.36, 0, 0.12)), seg=10, rings=8)


def veil():
    b = Part("body")
    b.tube("shell", [(0, 0.52, 0), (0, 0.34, 0.03), (0, 0.05, 0.04), (0, -0.30, 0.0), (0, -0.72, -0.05), (0, -1.10, -0.02)],
           [0.05, 0.15, 0.17, 0.11, 0.05, 0.012], 10)
    b.ball("shell_lt", 0.16, (0, 0.44, 0.02), (1, 1.05, 0.8))
    for i in range(5):
        b.crystal("x_violet", 0.045 - 0.004 * i, 0.22 - 0.025 * i, (0, 0.12 - i * 0.17, 0.14 - 0.03 * i), (30, 0, 0))
    for s in (-1, 1):
        b.ball("x_violet", 0.045, (s * 0.09, 0.55, 0.05), seg=8, rings=6)
        b.tube("shell_lt", [(s * 0.05, 0.55, 0.08), (s * 0.18, 0.80, 0.24), (s * 0.30, 0.92, 0.22)], [0.018, 0.012, 0.004], 5)
        b.tube("shell", [(s * 0.08, 0.10, -0.08), (s * 0.14, -0.05, -0.32), (s * 0.08, -0.30, -0.44)], [0.028, 0.02, 0.005], 5)
        for name, pts, piv in (
            ("wing_a", [(0.06, 0.30, 0.06), (0.62, 0.66, 0.12), (1.22, 0.52, 0.10), (1.30, 0.20, 0.07), (0.72, -0.02, 0.05), (0.10, 0.02, 0.05)], (0.08, 0.15, 0.05)),
            ("wing_b", [(0.08, 0.00, 0.04), (0.66, -0.10, 0.06), (0.94, -0.42, 0.05), (0.72, -0.74, 0.02), (0.36, -0.52, 0.02), (0.08, -0.22, 0.03)], (0.08, -0.10, 0.04)),
        ):
            w = Part(f"{name}_{'l' if s < 0 else 'r'}", (s * piv[0], piv[1], piv[2]), b)
            w.sheet("wing", [(s * x, y, z) for x, y, z in pts], 0.012)
            root = (s * piv[0], piv[1], piv[2] + 0.01)
            for tip in pts[1:4]:
                w.tube("shell_lt", [root, (s * tip[0] * 0.96, tip[1] * 0.96, tip[2] + 0.012)], [0.022, 0.006], 5)


def brooder():
    b = Part("body")
    b.ball("shell_rust", 0.5, (0, 0.38, 0.44), (0.92, 0.86, 0.66), flat=0.5)
    b.ball("shell_lt", 0.5, (0, 0.74, 0.38), (0.62, 0.5, 0.46), flat=0.5)
    b.ball("sac", 0.46, (0, -0.42, 0.66), (1.02, 1.18, 0.98), seg=20, rings=14)
    b.ball("sac", 0.27, (0.36, 0.02, 0.66), seg=14)
    b.ball("sac", 0.25, (-0.37, -0.02, 0.62), seg=14)
    rnd = random.Random(3)
    for _ in range(9):  # unborn nibs, visible through the skin
        v = Vector((rnd.uniform(-1, 1), rnd.uniform(-1, 1), rnd.uniform(-0.6, 1))).normalized() * 0.36
        b.ball("shell", 0.10, (v.x, -0.42 + v.y * 1.12, 0.66 + v.z), (1, 1.2, 0.8), seg=8, rings=6)
    for a in range(5):  # rib cage gripping the sac
        y = -0.02 - a * 0.20
        w = 0.50 * math.sqrt(max(0.08, 1 - ((y + 0.42) / 0.60) ** 2))
        b.tube("shell", [(-w, y, 0.42), (-w * 0.98, y, 0.76), (-w * 0.5, y - 0.03, 0.66 + w * 0.92), (0, y - 0.05, 0.68 + w),
                         (w * 0.5, y - 0.03, 0.66 + w * 0.92), (w * 0.98, y, 0.76), (w, y, 0.42)], [0.04] * 7, 6)
    for s in (-1, 1):
        b.ball("x_amber", 0.045, (s * 0.15, 0.96, 0.44), seg=8, rings=6)
        b.tube("shell_lt", [(s * 0.20, 0.90, 0.30), (s * 0.28, 1.08, 0.22), (s * 0.12, 1.20, 0.18)], [0.05, 0.04, 0.01], 7)
    legs(b, 3, [0.56, 0.24, -0.10], 0.36, 0.38, 0.52, 0.32, 0.036)


def chorister():
    b = Part("body")
    b.ball("shell", 0.5, (0, 0.0, 0.52), (0.70, 1.0, 0.50), flat=0.6)
    b.ball("shell_lt", 0.5, (0, 0.46, 0.56), (0.42, 0.42, 0.38))
    # Organ pipes. It sings; the others stop dying.
    pipes = [(0, 0.10, 1.05, 0.085), (0.14, 0.02, 0.86, 0.075), (-0.14, 0.02, 0.86, 0.075), (0.09, -0.16, 0.70, 0.07),
             (-0.09, -0.16, 0.70, 0.07), (0.23, -0.12, 0.56, 0.06), (-0.23, -0.12, 0.56, 0.06), (0, -0.32, 0.48, 0.06)]
    for x, y, h, r in pipes:
        tilt = (y * -30 + 4, x * 45, 0)
        b.lathe("shell_lt", [(r * 0.8, 0), (r * 0.9, h * 0.8), (r * 1.35, h), (r * 0.9, h - 0.01), (r * 0.7, h - 0.09)], (x, y, 0.66), tilt, 10)
        d = Euler([math.radians(a) for a in tilt]).to_matrix() @ Vector((0, 0, h - 0.03))
        b.ball("x_rose", r * 0.92, Vector((x, y, 0.66)) + d, (1, 1, 0.7), seg=10, rings=6)
        for k in (0.35, 0.6):
            c = Euler([math.radians(a) for a in tilt]).to_matrix() @ Vector((0, 0, h * k))
            b.cyl("x_rose", r * 0.95, 0.035, Vector((x, y, 0.66)) + c, tilt, seg=10)
    for s in (-1, 1):
        b.ball("x_rose", 0.04, (s * 0.10, 0.64, 0.60), seg=8, rings=6)
    legs(b, 3, [0.26, 0.0, -0.28], 0.26, 0.50, 0.58, 0.40, 0.024)


def cathedral():
    b = Part("body")
    b.ball("shell", 1.0, (0, -0.1, 2.0), (1.15, 1.75, 0.72), flat=0.7, seg=26, rings=16)
    b.ball("shell_rust", 0.8, (0, 1.35, 1.92), (1.0, 0.9, 0.78), flat=0.7, seg=22)
    # The rose window: a glowing core in its face.
    b.lathe("shell_lt", [(0.62, 0), (0.70, 0.10), (0.62, 0.22), (0.50, 0.22), (0.46, 0.10)], (0, 1.98, 1.96), (-84, 0, 0), 24)
    b.cyl("x_white", 0.47, 0.10, (0, 2.02, 1.97), (-84, 0, 0), seg=24)
    for i in range(8):
        a = i * 45
        b.box("shell", (0.055, 0.10, 0.50), (0.24 * math.sin(math.radians(a)), 2.16, 1.985 + 0.24 * math.cos(math.radians(a))), (0, a, 0), 0.01)
    b.ball("x_rose", 0.13, (0, 2.16, 1.985), seg=12, rings=8)
    # Spires.
    rnd = random.Random(11)
    spires = [(0, 0.30, 2.1, 0.30), (0.42, -0.10, 1.55, 0.23), (-0.42, -0.10, 1.55, 0.23), (0, -0.62, 1.5, 0.24),
              (0.68, -0.62, 1.0, 0.17), (-0.68, -0.62, 1.0, 0.17), (0.34, -1.10, 0.95, 0.17), (-0.34, -1.10, 0.95, 0.17),
              (0.62, 0.62, 0.95, 0.15), (-0.62, 0.62, 0.95, 0.15)]
    for x, y, h, r in spires:
        tilt = (-y * 13 + 3, x * 20, rnd.uniform(0, 60))
        z = 2.0 + 0.60 * math.sqrt(max(0.05, 1 - (x / 1.15) ** 2 - ((y + 0.1) / 1.75) ** 2))
        b.crystal("shell_lt", r * 1.12, h * 0.55, (x, y, z), tilt, 6, 0.8)
        b.crystal("x_rose", r * 0.74, h, (x, y, z), tilt, 6)
        for k in range(3):
            a = rnd.uniform(0, TAU)
            b.crystal("x_violet", r * 0.3, h * 0.36, (x + math.cos(a) * r, y + math.sin(a) * r, z - 0.02), (rnd.uniform(-25, 25), rnd.uniform(-25, 25), 0), 5)
    # Flying buttresses, naturally.
    for s in (-1, 1):
        for y in (0.4, -0.3, -1.0):
            b.tube("shell_lt", [(s * 0.35, y, 3.0), (s * 0.95, y, 2.85), (s * 1.22, y, 2.2)], [0.05, 0.07, 0.09], 7)
        b.tube("shell_lt", [(s * 0.45, 1.85, 1.55), (s * 0.80, 2.40, 1.25), (s * 0.35, 2.85, 0.95)], [0.17, 0.15, 0.03], 9)
    for i, y in enumerate((1.15, 0.40, -0.45, -1.25)):
        t = i / 3 - 0.5
        for side, s in (("l", -1), ("r", 1)):
            hip = Vector((s * 0.95, y, 1.85))
            kn = hip + Vector((s * 1.05, -t * 1.2, 1.05))
            ft = Vector((s * 2.75, y - t * 2.6, 0))
            p = Part(f"leg_{side}{i}", hip, b)
            p.tube("shell", [hip, hip.lerp(kn, 0.5) + Vector((0, 0, 0.18)), kn], [0.20, 0.24, 0.15], 9)
            p.ball("shell_lt", 0.21, kn, seg=10, rings=8)
            p.crystal("x_rose", 0.10, 0.55, kn, (0, s * 20, 0), 6)
            p.tube("shell", [kn, kn.lerp(ft, 0.4) + Vector((s * 0.14, 0, 0)), ft], [0.16, 0.18, 0.04], 9)


def toward(d):
    """Rotation in degrees that points local +Z along d."""
    return tuple(math.degrees(a) for a in Vector(d).to_track_quat("Z", "Y").to_euler())


SEGMENTS, SEGMENT_STEP = 9, 0.56


def sexton():
    """A worm of overlapping plates behind a round, crystal-toothed maw. No eyes; it listens."""
    b = Part("body")
    rnd = random.Random(19)
    fwd = (-90, 0, 0)
    h = Part("seg_0", (0, 0, 0), b)
    h.lathe("hide_dk", [(0.36, -0.46), (0.47, -0.22), (0.50, 0.04), (0.46, 0.24), (0.37, 0.30), (0.31, 0.16), (0.27, -0.10)], rot=fwd, seg=22)
    h.cyl("x_sulphur", 0.275, 0.03, (0, -0.09, 0), fwd, seg=22)
    for i in range(7):  # lips: thick plates that fold back when it bites
        a = TAU * i / 7 + math.pi / 2
        o = Vector((math.cos(a), 0, math.sin(a)))
        t = Vector((-math.sin(a), 0, math.cos(a)))
        h.sheet("hide", [tuple(v) for v in (o * 0.47 - t * 0.20 + Vector((0, -0.16, 0)), o * 0.47 + t * 0.20 + Vector((0, -0.16, 0)), o * 0.54 + t * 0.15 + Vector((0, 0.24, 0)),
                                            o * 0.50 + Vector((0, 0.46, 0)), o * 0.54 - t * 0.15 + Vector((0, 0.24, 0)))], 0.05)
    for ring, (n, r, y, size) in enumerate(((12, 0.385, 0.24, 0.30), (9, 0.27, 0.04, 0.22))):
        for i in range(n):
            a = TAU * (i + 0.5 * ring) / n
            h.crystal("x_white" if ring else "x_sulphur", 0.045, size, (r * math.cos(a), y, r * math.sin(a)), toward((-0.62 * math.cos(a), 1, -0.62 * math.sin(a))), 5)
    for a in (35, 63, 90, 117, 145):  # crest
        r = math.radians(a)
        o = Vector((math.cos(r), 0, math.sin(r)))
        h.crystal("x_sulphur", 0.06, 0.40 if a == 90 else 0.30, o * 0.42 + Vector((0, -0.24, 0)), toward(o + Vector((0, -1.1, 0))), 5)
    for k in range(1, SEGMENTS):
        y = -k * SEGMENT_STEP
        t = (k - 1) / (SEGMENTS - 2)
        r = 0.50 - 0.05 * math.cos(t * 5) - 0.27 * t ** 2.2
        p = Part(f"seg_{k}", (0, y, 0), b)
        p.lathe("hide" if k % 2 else "hide_dk", [(r * 0.62, -0.42), (r * 1.03, -0.36), (r * 1.08, -0.26), (r * 0.98, 0.06), (r * 0.80, 0.40)], (0, y, 0), fwd, 20)
        p.lathe("shell", [(r * 0.98, -0.02), (r * 1.05, 0.02), (r * 0.98, 0.06)], (0, y, 0), fwd, 20)
        for a in ((90,) if k % 2 else (62, 118)):
            q = math.radians(a)
            o = Vector((math.cos(q), 0, math.sin(q)))
            p.crystal("x_sulphur", r * 0.15, r * 0.95, Vector((0, y - 0.10, 0)) + o * r * 0.86, toward(o + Vector((rnd.uniform(-0.1, 0.1), -0.75, 0))), 5)
        for s in (-1, 1):  # digging bristles
            for dz in (-0.35, 0.12):
                p.tube("shell_lt", [(s * r * 0.92, y - 0.04, dz * r), (s * (r + 0.13), y - 0.16, dz * r - 0.03), (s * (r + 0.17), y - 0.36, dz * r - 0.07)], [0.05, 0.038, 0.006], 6)
        if k == SEGMENTS - 1:
            p.crystal("x_sulphur", 0.09, 0.62, (0, y - 0.36, 0), toward((0, -1, 0.12)), 6)
    for k in range(3):  # the furrow it leaves; tinted per map like other rock
        m = Part(f"mound_{k}", (0, 0, 0), b)
        m.rock("rock_dk", 0.62, (0, 0, -0.10), (1.0, 1.15, 0.52), 60 + k, 0.4)
        for i in range(9):
            a = TAU * i / 9 + rnd.uniform(-0.25, 0.25)
            d = rnd.uniform(0.40, 0.72)
            m.box("rock_dk", (rnd.uniform(0.20, 0.36), rnd.uniform(0.26, 0.44), 0.09), (d * math.cos(a), d * 1.1 * math.sin(a), 0.10 + 0.20 * (0.75 - d)),
                  (rnd.uniform(10, 34) * math.sin(a), -rnd.uniform(10, 34) * math.cos(a), math.degrees(a)), 0.02)


# --------------------------------------------------------------------------- the Compact


def pad(b, trim="orange"):
    """Common hexagonal foundation, so towers read as one product line."""
    b.cyl("concrete", 0.94, 0.14, (0, 0, 0), (0, 0, 30), seg=6, bevel=0.035)
    # Reaches down to the ground where the ground falls away.
    Part("footing", (0, 0, 0), b).cyl("concrete", 0.98, 0.95, (0, 0, -0.93), (0, 0, 30), r2=0.88, seg=6)
    b.cyl("enamel_dk", 0.80, 0.09, (0, 0, 0.13), (0, 0, 30), seg=6, bevel=0.02)
    for i in range(6):
        a = math.radians(i * 60)
        b.cyl("steel", 0.045, 0.05, (0.78 * math.cos(a), 0.78 * math.sin(a), 0.13), seg=6)
    b.box(trim, (0.34, 0.07, 0.05), (0, 0.76, 0.155), bevel=0.01)


def militia(name, loc, parent, facing=0, scale=1.0):
    """Colonial militia: quilted coat, diving-bell helmet, orange scarf."""
    x, y, z = loc
    p = Part(name, loc, parent)
    k = scale
    for s in (-1, 1):
        p.tube("canvas", [(x + s * 0.055 * k, y, z), (x + s * 0.06 * k, y, z + 0.13 * k), (x + s * 0.045 * k, y, z + 0.24 * k)], [0.05 * k, 0.045 * k, 0.05 * k], 8)
        p.box("rubber", (0.075 * k, 0.13 * k, 0.05 * k), (x + s * 0.057 * k, y + 0.02 * k, z + 0.025 * k), bevel=0.012)
    p.lathe("teal", [(0.11 * k, 0), (0.135 * k, 0.05 * k), (0.12 * k, 0.17 * k), (0.125 * k, 0.25 * k), (0.07 * k, 0.30 * k)], (x, y, z + 0.20 * k), seg=12)
    p.lathe("orange", [(0.075 * k, 0), (0.105 * k, 0.025 * k), (0.075 * k, 0.05 * k)], (x, y, z + 0.475 * k), seg=12)
    p.box("orange", (0.05 * k, 0.02 * k, 0.17 * k), (x + 0.03 * k, y - 0.125 * k, z + 0.41 * k), (8, 0, 0), 0.006)
    p.ball("enamel", 0.115 * k, (x, y, z + 0.60 * k), (1, 1.02, 1.0), seg=16)
    p.ball("visor", 0.075 * k, (x, y + 0.062 * k, z + 0.605 * k), (1.15, 0.85, 0.62), seg=12)
    p.lathe("brass", [(0.118 * k, 0), (0.127 * k, 0.012 * k), (0.118 * k, 0.024 * k)], (x, y, z + 0.535 * k), seg=16)
    p.box("canvas", (0.17 * k, 0.09 * k, 0.19 * k), (x, y - 0.145 * k, z + 0.34 * k), bevel=0.02)
    p.box("gun", (0.045 * k, 0.40 * k, 0.07 * k), (x + 0.07 * k, y + 0.20 * k, z + 0.40 * k), bevel=0.01)
    p.cyl("steel", 0.014 * k, 0.17 * k, (x + 0.07 * k, y + 0.39 * k, z + 0.41 * k), (-90, 0, 0), seg=8)
    for s, hx in ((-1, 0.05), (1, 0.09)):
        p.tube("teal", [(x + s * 0.12 * k, y, z + 0.44 * k), (x + s * 0.15 * k, y + 0.09 * k, z + 0.35 * k), (x + hx * k, y + (0.26 if s < 0 else 0.14) * k, z + 0.385 * k)], [0.042 * k, 0.038 * k, 0.03 * k], 7)
    return p


def sandbags(p, r, z, n, seed=0, gap=None):
    rnd = random.Random(seed)
    for i in range(n):
        a = TAU * i / n
        if gap and gap[0] < math.degrees(a) < gap[1]:
            continue
        p.box("canvas", (0.27, 0.15, 0.12), (r * math.cos(a), r * math.sin(a), z), (rnd.uniform(-4, 4), rnd.uniform(-4, 4), math.degrees(a) + 90 + rnd.uniform(-6, 6)), 0.05)


def tower_muster():
    b = Part("base")
    pad(b)
    sandbags(b, 0.70, 0.28, 16, 1)
    sandbags(b, 0.70, 0.39, 15, 2, gap=(60, 120))
    b.cyl("steel", 0.02, 1.15, (-0.62, 0.30, 0.2), seg=8)
    b.sheet("orange", [(0, 0, 0), (0.42, 0.02, 0.02), (0.36, 0.0, 0.13), (0.42, 0.02, 0.26), (0, 0, 0.26)], 0.012, xf((-0.62, 0.30, 1.07)))
    b.box("enamel", (0.26, 0.20, 0.18), (0.42, -0.36, 0.31), (0, 0, 25), 0.02)
    militia("yaw_0", (0.0, 0.30, 0.22), b)
    militia("yaw_1", (-0.32, -0.08, 0.22), b)
    p = militia("yaw_2", (0.32, 0.0, 0.22), b)
    Part("muzzle_0", (0.07, 0.86, 0.63), PARTS[-3])
    Part("muzzle_1", (-0.25, 0.48, 0.63), PARTS[-3])
    Part("muzzle_2", (0.39, 0.56, 0.63), PARTS[-3])
    l2 = Part("lvl2_wall", (0, 0, 0), b)
    for a in (90, 210, 330):
        r = math.radians(a)
        l2.box("enamel", (0.62, 0.05, 0.34), (0.82 * math.cos(r), 0.82 * math.sin(r), 0.36), (0, 0, a - 90), 0.02)
        l2.box("orange", (0.62, 0.055, 0.05), (0.82 * math.cos(r), 0.82 * math.sin(r), 0.46), (0, 0, a - 90), 0.008)
    l3 = Part("lvl3_roof", (0, 0, 0), b)
    for x, y in ((-0.5, -0.5), (0.5, -0.5)):
        l3.cyl("steel", 0.025, 1.0, (x, y, 0.2), seg=8)
    l3.box("teal", (1.25, 0.62, 0.05), (0, -0.40, 1.19), (-12, 0, 0), 0.02)
    l3.box("enamel", (0.20, 0.20, 0.10), (0.35, -0.42, 1.27), bevel=0.02)
    l3.cyl("gun", 0.012, 0.55, (0.35, -0.42, 1.30), seg=6)
    l3.ball("lamp", 0.035, (0.35, -0.42, 1.87), seg=8, rings=6)


def turret(b, z):
    b.cyl("steel", 0.42, 0.12, (0, 0, 0.21), seg=20, bevel=0.02)
    b.cyl("enamel", 0.30, z - 0.30, (0, 0, 0.30), r2=0.24, seg=16, bevel=0.02)
    y = Part("yaw", (0, 0, z), b)
    return y


def tower_autocannon():
    b = Part("base")
    pad(b)
    y = turret(b, 0.62)
    y.cyl("steel", 0.34, 0.08, (0, 0, 0.60), seg=20, bevel=0.015)
    y.box("enamel", (0.62, 0.72, 0.38), (0, -0.08, 0.86), bevel=0.09, taper=0.86)
    y.box("orange", (0.64, 0.10, 0.30), (0, -0.28, 0.85), bevel=0.02, taper=0.9)
    y.box("teal", (0.20, 0.30, 0.16), (0.36, -0.12, 0.86), bevel=0.03)
    y.cyl("brass", 0.12, 0.26, (-0.46, -0.12, 0.86), (0, 90, 0), seg=14, bevel=0.015)
    y.ball("status", 0.03, (0.16, -0.43, 0.98), seg=8, rings=6)
    p = Part("pitch", (0, 0.22, 0.88), y)
    p.box("gun", (0.40, 0.22, 0.22), (0, 0.28, 0.88), bevel=0.04)
    for s in (-1, 1):
        p.cyl("steel", 0.052, 0.62, (s * 0.11, 0.36, 0.88), (-90, 0, 0), seg=12)
        p.cyl("gun", 0.072, 0.15, (s * 0.11, 0.88, 0.88), (-90, 0, 0), seg=12, bevel=0.012)
        for k in range(3):
            p.cyl("gun", 0.066, 0.03, (s * 0.11, 0.48 + k * 0.10, 0.88), (-90, 0, 0), seg=12)
        Part(f"muzzle_{(s + 1) // 2}", (s * 0.11, 1.05, 0.88), p)
    l2 = Part("lvl2_armour", (0, 0.22, 0.88), p)
    l2.box("enamel", (0.70, 0.05, 0.44), (0, 0.44, 0.90), (-10, 0, 0), 0.03)
    l2.box("orange", (0.70, 0.055, 0.06), (0, 0.45, 0.78), (-10, 0, 0), 0.01)
    l3 = Part("lvl3_guns", (0, 0.22, 0.88), p)
    for s in (-1, 1):
        l3.cyl("steel", 0.06, 0.80, (s * 0.27, 0.26, 1.02), (-90, 0, 0), seg=12)
        l3.cyl("brass", 0.082, 0.15, (s * 0.27, 1.02, 1.02), (-90, 0, 0), seg=12, bevel=0.012)
        l3.box("gun", (0.14, 0.34, 0.16), (s * 0.27, 0.10, 1.02), bevel=0.03)


def tower_mortar():
    b = Part("base")
    pad(b, "teal")
    sandbags(b, 0.74, 0.28, 17, 5)
    b.cyl("steel", 0.46, 0.10, (0, 0, 0.21), seg=20, bevel=0.02)
    for i in range(4):
        b.cyl("brass", 0.055, 0.24, (-0.50 + 0.12 * (i % 2), -0.42 + 0.12 * (i // 2), 0.22), seg=10)
        b.cyl("orange", 0.055, 0.11, (-0.50 + 0.12 * (i % 2), -0.42 + 0.12 * (i // 2), 0.46), r2=0.01, seg=10)
    y = Part("yaw", (0, 0, 0.32), b)
    y.cyl("enamel_dk", 0.38, 0.07, (0, 0, 0.31), seg=20, bevel=0.015)
    for s in (-1, 1):
        y.box("enamel", (0.09, 0.44, 0.46), (s * 0.27, 0, 0.56), bevel=0.03, taper=0.7)
        y.cyl("orange", 0.10, 0.05, (s * 0.30, 0, 0.66), (0, s * 90, 0), seg=14, bevel=0.01)
    p = Part("pitch", (0, 0, 0.66), y)
    # Modelled pointing forward; the game elevates it.
    p.lathe("teal", [(0.12, -0.32), (0.20, -0.28), (0.215, 0.05), (0.185, 0.30), (0.185, 0.72), (0.225, 0.74), (0.225, 0.86), (0.145, 0.86), (0.14, 0.55)], (0, 0, 0.66), (-90, 0, 0), 20)
    p.lathe("brass", [(0.205, 0), (0.22, 0.03), (0.205, 0.06)], (0, 0.38, 0.66), (-90, 0, 0), 20)
    Part("muzzle_0", (0, 0.92, 0.66), p)
    l2 = Part("lvl2_rack", (0, 0, 0.32), y)
    l2.box("enamel", (0.30, 0.22, 0.30), (0.50, -0.14, 0.50), bevel=0.03)
    for i in range(3):
        l2.cyl("brass", 0.045, 0.16, (0.41 + i * 0.09, -0.14, 0.62), seg=10)
    l3 = Part("lvl3_shroud", (0, 0, 0.66), p)
    l3.lathe("enamel", [(0.23, 0.0), (0.27, 0.03), (0.27, 0.26), (0.23, 0.29)], (0, 0, 0.66), (-90, 0, 0), 8)
    l3.lathe("orange", [(0.24, 0), (0.265, 0.03), (0.265, 0.12), (0.24, 0.15)], (0, 0.60, 0.66), (-90, 0, 0), 20)


def tower_cryo():
    b = Part("base")
    pad(b, "teal")
    for i in range(3):
        a = math.radians(210 + i * 60)
        x, y0 = 0.54 * math.cos(a), 0.54 * math.sin(a)
        b.lathe("enamel", [(0.10, 0), (0.15, 0.05), (0.15, 0.42), (0.09, 0.52), (0.04, 0.55)], (x, y0, 0.21), seg=14)
        b.cyl("cryo", 0.153, 0.06, (x, y0, 0.44), seg=14)
        b.tube("steel", [(x, y0, 0.74), (x * 0.8, y0 * 0.8, 0.86), (x * 0.4, y0 * 0.4, 0.80), (0, 0, 0.66)], [0.03] * 4, 8)
    y = turret(b, 0.60)
    y.cyl("steel", 0.30, 0.08, (0, 0, 0.58), seg=18, bevel=0.015)
    y.ball("enamel", 0.30, (0, 0, 0.86), (1, 1.1, 0.85), seg=20)
    y.lathe("teal", [(0.29, 0), (0.315, 0.03), (0.29, 0.06)], (0, 0, 0.84), seg=20)
    p = Part("pitch", (0, 0.10, 0.88), y)
    p.lathe("steel", [(0.10, 0), (0.11, 0.20), (0.07, 0.30), (0.08, 0.46), (0.17, 0.66), (0.14, 0.66), (0.05, 0.46)], (0, 0.14, 0.88), (-90, 0, 0), 18)
    p.cyl("cryo", 0.115, 0.03, (0, 0.72, 0.88), (-90, 0, 0), seg=18)
    for k in range(3):
        p.lathe("cryo", [(0.115, 0), (0.135, 0.018), (0.115, 0.036)], (0, 0.18 + k * 0.08, 0.88), (-90, 0, 0), 16)
    Part("muzzle_0", (0, 0.82, 0.88), p)
    l2 = Part("lvl2_fins", (0, 0, 0.60), y)
    for s in (-1, 1):
        for k in range(3):
            l2.box("steel", (0.025, 0.34, 0.26), (s * (0.33 + k * 0.06), -0.10, 0.88), bevel=0.008)
    l3 = Part("lvl3_crown", (0, 0, 0.60), y)
    for i in range(6):
        a = math.radians(i * 60)
        l3.crystal("cryo", 0.05, 0.36, (0.15 * math.cos(a), 0.15 * math.sin(a) - 0.05, 1.06), (-18 * math.sin(a), 18 * math.cos(a), 0), 6)


def tower_arc():
    b = Part("base")
    pad(b)
    b.lathe("enamel", [(0.46, 0), (0.44, 0.10), (0.26, 0.26), (0.20, 0.50), (0.17, 0.90)], (0, 0, 0.21), seg=20)
    for k in range(5):
        b.lathe("brass", [(0.20, 0), (0.27 - 0.012 * k, 0.03), (0.20, 0.06)], (0, 0, 0.66 + k * 0.10), seg=20)
    for i in range(3):
        a = math.radians(30 + i * 120)
        b.box("orange", (0.09, 0.36, 0.34), (0.42 * math.cos(a), 0.42 * math.sin(a), 0.36), (0, 0, math.degrees(a) - 90), 0.03, 0.6)
    y = Part("spin", (0, 0, 1.30), b)
    y.lathe("steel", [(0.10, -0.12), (0.22, -0.04), (0.24, 0.0), (0.22, 0.04), (0.10, 0.12)], (0, 0, 1.30), seg=20)
    y.ball("arc", 0.17, (0, 0, 1.50), seg=18, rings=12)
    for i in range(3):
        a = TAU * i / 3
        pts = [(0.20 * math.cos(a), 0.20 * math.sin(a), 1.30), (0.33 * math.cos(a + 0.2), 0.33 * math.sin(a + 0.2), 1.46), (0.24 * math.cos(a + 0.4), 0.24 * math.sin(a + 0.4), 1.68)]
        y.tube("gun", pts, [0.03, 0.028, 0.012], 7)
    Part("muzzle_0", (0, 0, 1.52), b)
    l2 = Part("lvl2_coils", (0, 0, 0), b)
    for i in range(3):
        a = math.radians(90 + i * 120)
        x, yy = 0.58 * math.cos(a), 0.58 * math.sin(a)
        l2.cyl("steel", 0.045, 0.50, (x, yy, 0.2), seg=10)
        l2.ball("arc", 0.075, (x, yy, 0.76), seg=10, rings=8)
        l2.lathe("brass", [(0.05, 0), (0.09, 0.02), (0.05, 0.04)], (x, yy, 0.56), seg=12)
    l3 = Part("lvl3_halo", (0, 0, 1.30), y)
    ring = [(0.44 * math.cos(TAU * i / 24), 0.44 * math.sin(TAU * i / 24), 1.50) for i in range(25)]
    l3.tube("brass", ring, [0.028] * 25, 8)
    for i in range(6):
        a = TAU * i / 6
        l3.ball("arc", 0.05, (0.44 * math.cos(a), 0.44 * math.sin(a), 1.50), seg=8, rings=6)


def tower_lance():
    b = Part("base")
    pad(b, "teal")
    b.lathe("enamel", [(0.42, 0), (0.40, 0.12), (0.22, 0.22), (0.20, 0.80), (0.26, 0.88)], (0, 0, 0.21), seg=8)
    for i in range(4):
        a = math.radians(45 + i * 90)
        b.tube("steel", [(0.60 * math.cos(a), 0.60 * math.sin(a), 0.2), (0.22 * math.cos(a), 0.22 * math.sin(a), 0.78)], [0.035, 0.03], 8)
    y = Part("yaw", (0, 0, 1.12), b)
    y.cyl("steel", 0.28, 0.08, (0, 0, 1.08), seg=18, bevel=0.015)
    for s in (-1, 1):
        y.box("enamel", (0.09, 0.40, 0.36), (s * 0.23, -0.02, 1.32), bevel=0.03, taper=0.75)
    p = Part("pitch", (0, 0, 1.36), y)
    p.box("enamel", (0.30, 0.66, 0.26), (0, -0.20, 1.36), bevel=0.06)
    p.box("orange", (0.31, 0.12, 0.27), (0, -0.40, 1.36), bevel=0.03)
    for s in (-1, 1):
        p.box("gun", (0.055, 1.20, 0.14), (s * 0.085, 0.66, 1.36), bevel=0.015)
    p.box("lance", (0.045, 1.10, 0.05), (0, 0.62, 1.36), bevel=0.01)
    for k in range(4):
        p.box("steel", (0.25, 0.05, 0.19), (0, 0.24 + k * 0.29, 1.36), bevel=0.012)
    p.cyl("brass", 0.05, 0.30, (0, -0.30, 1.54), (-90, 0, 0), seg=12, bevel=0.01)
    p.cyl("visor", 0.042, 0.02, (0, -0.005, 1.54), (-90, 0, 0), seg=12)
    Part("muzzle_0", (0, 1.30, 1.36), p)
    l2 = Part("lvl2_cells", (0, 0, 1.36), p)
    for s in (-1, 1):
        l2.cyl("teal", 0.085, 0.46, (s * 0.23, -0.46, 1.38), (-90, 0, 0), seg=12, bevel=0.02)
        l2.cyl("lance", 0.088, 0.05, (s * 0.23, -0.26, 1.38), (-90, 0, 0), seg=12)
    l3 = Part("lvl3_vanes", (0, 0, 1.36), p)
    for a in (0, 120, 240):
        r = math.radians(a + 90)
        l3.box("enamel", (0.03, 0.55, 0.17), (0.19 * math.cos(r), 0.95, 1.36 + 0.19 * math.sin(r)), (0, -a, 0), 0.01)
        l3.box("lance", (0.034, 0.40, 0.025), (0.28 * math.cos(r), 0.95, 1.36 + 0.28 * math.sin(r)), (0, -a, 0), 0.004)


def tower_skyhook():
    b = Part("base")
    pad(b)
    y = turret(b, 0.70)
    y.cyl("steel", 0.30, 0.08, (0, 0, 0.68), seg=18, bevel=0.015)
    y.box("enamel_dk", (0.34, 0.34, 0.26), (0, 0, 0.86), bevel=0.05)
    y.lathe("steel", [(0.02, 0), (0.16, 0.05), (0.20, 0.09), (0.17, 0.08), (0.03, 0.03)], (0, -0.24, 1.10), (50, 0, 0), 18)
    y.cyl("gun", 0.02, 0.22, (0, -0.16, 0.95), (20, 0, 0), seg=8)
    p = Part("pitch", (0, 0, 0.98), y)
    for s in (-1, 1):
        p.box("enamel", (0.32, 0.66, 0.34), (s * 0.34, 0.06, 1.00), bevel=0.04)
        p.box("orange", (0.33, 0.08, 0.35), (s * 0.34, 0.26, 1.00), bevel=0.02)
        for i in range(4):
            x, z = s * 0.34 + (0.075 if i % 2 else -0.075), 1.00 + (0.08 if i > 1 else -0.08)
            p.cyl("gun", 0.062, 0.02, (x, 0.385, z), (-90, 0, 0), seg=12)
            p.cyl("teal", 0.045, 0.07, (x, 0.385, z), (-90, 0, 0), r2=0.008, seg=10)
        Part(f"muzzle_{(s + 1) // 2}", (s * 0.34, 0.45, 1.00), p)
    p.cyl("steel", 0.06, 0.70, (-0.35, 0, 0.98), (0, 90, 0), seg=12)
    l2 = Part("lvl2_pods", (0, 0, 0.98), p)
    for s in (-1, 1):
        l2.box("enamel", (0.26, 0.54, 0.16), (s * 0.34, 0.04, 1.27), bevel=0.03)
        for i in (-1, 1):
            l2.cyl("orange", 0.045, 0.08, (s * 0.34 + i * 0.06, 0.30, 1.27), (-90, 0, 0), r2=0.008, seg=10)
    l3 = Part("lvl3_mast", (0, 0, 0.70), y)
    l3.cyl("steel", 0.03, 0.72, (0, -0.30, 0.92), seg=8)
    l3.box("teal", (0.46, 0.05, 0.16), (0, -0.30, 1.62), (8, 0, 0), 0.02)
    l3.ball("lamp", 0.04, (0, -0.30, 1.76), seg=8, rings=6)


MINES = [(-0.40, 0.42), (0.46, 0.08), (-0.16, -0.46), (0.34, 0.66), (0.44, -0.60), (-0.68, -0.08)]


def tower_mines():
    """Lies on the road, so it has no foundation: flags at the corners, the rest is up to you."""
    b = Part("base")
    for i, (x, y) in enumerate(((-0.92, 0.92), (0.92, 0.92), (0.92, -0.92), (-0.92, -0.92))):
        b.cyl("steel", 0.026, 0.72, (x, y, 0), (0, 4 if x > 0 else -4, 0), seg=8)
        z = 0.44
        b.sheet("orange", [(x, y, z), (x - math.copysign(0.32, x), y, z + 0.12), (x, y, z + 0.25)], 0.014, Matrix.Identity(4))
    b.box("enamel", (0.20, 0.16, 0.20), (-0.90, 0.66, 0.10), (0, 0, 8), 0.02)
    b.box("orange", (0.205, 0.165, 0.045), (-0.90, 0.66, 0.15), (0, 0, 8), 0.008)
    b.ball("lamp", 0.035, (-0.90, 0.66, 0.225), seg=8, rings=6)
    for i, (x, y) in enumerate(MINES):
        m = Part(f"mine_{i}", (x, y, 0), b)
        m.cyl("enamel", 0.245, 0.085, (x, y, 0), seg=18, bevel=0.025)
        m.lathe("orange", [(0.225, 0), (0.258, 0.018), (0.225, 0.036)], (x, y, 0.025), seg=18)
        m.cyl("gun", 0.105, 0.04, (x, y, 0.08), seg=14, bevel=0.01)
        m.ball("visor", 0.05, (x, y, 0.125), (1, 1, 0.8), seg=10, rings=6)
        for k in range(3):
            a = TAU * k / 3 + i
            m.cyl("steel", 0.011, 0.13, (x + 0.09 * math.cos(a), y + 0.09 * math.sin(a), 0.08), (-24 * math.sin(a), 24 * math.cos(a), 0), seg=6)
    # Geophones: they hear what the garrison cannot.
    l2 = Part("lvl2_ears", (0, 0, 0), b)
    for x, y in ((0.92, 0.55), (-0.92, -0.55)):
        l2.cyl("steel", 0.03, 0.30, (x, y, 0), seg=8)
        l2.cyl("teal", 0.085, 0.13, (x, y, 0.28), seg=12, bevel=0.02)
        l2.ball("status", 0.04, (x, y, 0.43), seg=8, rings=6)
    l3 = Part("lvl3_plates", (0, 0, 0), b)
    for x, y in MINES:
        l3.lathe("brass", [(0.255, 0), (0.315, 0.012), (0.30, 0.05), (0.255, 0.055)], (x, y, 0), seg=18)


def tower_barricade():
    """Knife rests across the road, wrapped in wire. Steel and concrete join them for the heavy ones."""
    b = Part("base")
    for x in (-0.98, 0.0, 0.98):
        for s in (-1, 1):
            b.box("timber", (0.10, 0.10, 1.12), (x + s * 0.055, 0, 0.40), (s * 40, 0, 0), 0.02)
            b.box("orange", (0.104, 0.104, 0.12), (x + s * 0.055, -s * 0.335, 0.80), (s * 40, 0, 0), 0.02)
    b.cyl("timber", 0.055, 2.30, (-1.15, 0, 0.44), (0, 90, 0), seg=10, bevel=0.01)
    # A sign for those who can read.
    b.cyl("steel", 0.026, 0.86, (1.20, 0.42, 0), seg=8)
    b.box("enamel", (0.34, 0.035, 0.26), (1.20, 0.40, 0.80), bevel=0.01)
    b.sheet("orange", [(1.09, 0.375, 0.71), (1.31, 0.375, 0.71), (1.20, 0.375, 0.89)], 0.0, Matrix.Translation((0, -0.004, 0)))
    b.ball("lamp", 0.045, (1.20, 0.42, 0.96), seg=8, rings=6)
    for i, (y, z, r) in enumerate(((0.0, 0.46, 0.33), (-0.42, 0.20, 0.22), (0.42, 0.20, 0.22))):
        w = Part(f"wire_{i}", (0, y, z), b)
        w.coil("wire", r, 0.021, (-1.16, y, z), (1.16, y, z), 11 if i == 0 else 13, 7 + i)
    # Three beams bolted through one another.
    l2 = Part("lvl2_hogs", (0, 0, 0), b)
    stand = Vector((1, 1, 1)).rotation_difference(Vector((0, 0, 1)))
    for i, x in enumerate((-0.93, -0.31, 0.31, 0.93)):
        turn = Euler((0, 0, 0.9 * i + 0.4)).to_quaternion() @ stand
        c = Vector((x, -0.86 + 0.07 * (-1) ** i, 0.30))
        for ax in (Vector((1, 0, 0)), Vector((0, 1, 0)), Vector((0, 0, 1))):
            q = turn @ Vector((0, 0, 1)).rotation_difference(ax)
            rot = [math.degrees(v) for v in q.to_euler()]
            for f in (-1, 1):
                l2.box("steel", (0.115, 0.026, 0.98), c + q @ Vector((0, f * 0.045, 0)), rot, 0)
            l2.box("steel", (0.026, 0.08, 0.98), c, rot, 0)
            for e in (-1, 1):
                l2.box("orange", (0.125, 0.125, 0.13), c + q @ Vector((0, 0, e * 0.44)), rot, 0.01)
    l3 = Part("lvl3_teeth", (0, 0, 0), b)
    for i, x in enumerate((-0.90, -0.30, 0.30, 0.90)):
        l3.box("concrete", (0.46, 0.46, 0.62), (x, 0.88, 0.27), (0, 0, 4 * (-1) ** i), 0.03, 0.42)
        l3.box("orange", (0.31, 0.31, 0.07), (x, 0.88, 0.40), (0, 0, 4 * (-1) ** i), 0.01, 0.92)


def beacon():
    b = Part("base")
    b.cyl("concrete", 1.90, 0.24, (0, 0, 0), (0, 0, 22.5), seg=8, bevel=0.06)
    b.cyl("enamel_dk", 1.60, 0.16, (0, 0, 0.22), (0, 0, 22.5), seg=8, bevel=0.04)
    prof = lambda z: 0.98 - 0.40 * (z / 3.6) ** 0.8
    n = 6
    for i in range(n):
        z0, z1 = 3.6 * i / n, 3.6 * (i + 1) / n
        b.lathe("orange" if i % 2 else "enamel", [(prof(z0), z0), (prof((z0 + z1) / 2), (z0 + z1) / 2), (prof(z1), z1)], (0, 0, 0.36), seg=32)
    b.box("teal", (0.50, 0.16, 0.86), (0, 0.96, 0.78), bevel=0.05)
    b.box("brass", (0.58, 0.10, 0.08), (0, 0.98, 1.24), bevel=0.02)
    for a, z in ((40, 1.7), (160, 2.4), (280, 3.0), (330, 1.8), (90, 2.7)):
        r = math.radians(a)
        d = prof(z) + 0.0
        b.box("lamp", (0.16, 0.06, 0.24), (d * math.cos(r), d * math.sin(r), z + 0.36), (0, 0, a - 90), 0.02)
    b.cyl("steel", 0.92, 0.10, (0, 0, 3.96), seg=24, bevel=0.03)
    for i in range(12):
        a = TAU * i / 12
        b.cyl("steel", 0.018, 0.30, (0.84 * math.cos(a), 0.84 * math.sin(a), 4.05), seg=6)
    b.tube("steel", [(0.84 * math.cos(TAU * i / 24), 0.84 * math.sin(TAU * i / 24), 4.35) for i in range(25)], [0.02] * 25, 6)
    b.cyl("enamel", 0.50, 0.20, (0, 0, 4.05), seg=16, bevel=0.03)
    for i in range(8):
        a = TAU * i / 8
        b.cyl("steel", 0.026, 0.72, (0.48 * math.cos(a), 0.48 * math.sin(a), 4.24), seg=6)
    b.lathe("orange", [(0.60, 0), (0.62, 0.06), (0.40, 0.30), (0.12, 0.48), (0.10, 0.60)], (0, 0, 4.94), seg=20)
    b.cyl("steel", 0.02, 0.70, (0, 0, 5.5), seg=6)
    b.ball("lamp", 0.05, (0, 0, 6.2), seg=8, rings=6)
    for i in range(4):
        a = math.radians(45 + 90 * i)
        x, y = 1.42 * math.cos(a), 1.42 * math.sin(a)
        b.box("enamel", (0.34, 0.34, 0.30), (x, y, 0.50), (0, 0, 45), 0.04)
        b.cyl("steel", 0.02, 0.6, (x, y, 0.62), seg=6)
        b.ball("lamp", 0.05, (x, y, 1.24), seg=8, rings=6)
    l = Part("lamp", (0, 0, 4.58), b)
    l.lathe("lamp", [(0.10, -0.24), (0.22, -0.12), (0.26, 0), (0.22, 0.12), (0.10, 0.24)], (0, 0, 4.58), seg=16)
    for s in (0, 180):
        l.lathe("brass", [(0.10, 0), (0.24, 0.10), (0.26, 0.14), (0.22, 0.12)], (0, 0, 4.58), (90, 0, s), 16)


def burrow():
    b = Part("base")
    rnd = random.Random(5)
    b.cyl("void", 1.35, 0.05, (0, 0, 0.02), seg=24)
    for i in range(22):
        a = TAU * i / 22 + rnd.uniform(-0.1, 0.1)
        front = math.cos(a - math.pi / 2)  # leave the mouth (+Y) low
        h = rnd.uniform(0.7, 1.5) * (1.1 - 0.85 * max(0, front) ** 0.7) * 1.35
        r = rnd.uniform(1.35, 1.65)
        lean = 20 if front < 0.5 else -8
        b.cyl(rnd.choice(["rock_dk", "shell", "shell_lt"]), rnd.uniform(0.18, 0.30), h, (r * math.cos(a), r * math.sin(a), -0.1),
              (-lean * -math.sin(a), lean * -math.cos(a), rnd.uniform(0, 60)), r2=rnd.uniform(0.08, 0.2), seg=6, bevel=0.02)
        if i % 3 == 0:
            b.crystal("x_rose", 0.09, h * 1.15, (r * 0.9 * math.cos(a), r * 0.9 * math.sin(a), -0.05), (lean * math.sin(a), -lean * math.cos(a), 0))
    for i in range(7):
        a = rnd.uniform(0, TAU)
        b.crystal("x_violet", 0.06, rnd.uniform(0.3, 0.6), (2.0 * math.cos(a), 2.0 * math.sin(a), 0), (rnd.uniform(-20, 20), rnd.uniform(-20, 20), 0))


# --------------------------------------------------------------------------- landscape


def prop_rock_a():
    b = Part("base")
    b.rock("rock", 0.7, (0, 0, 0.22), (1.2, 0.9, 0.8), 1)
    b.rock("rock_dk", 0.34, (0.72, 0.32, 0.10), (1, 1, 0.8), 2)
    b.rock("rock", 0.22, (-0.70, -0.42, 0.06), (1, 1, 0.8), 3)


def prop_rock_b():
    b = Part("base")
    b.rock("rock", 0.8, (0, 0, 0.7), (0.72, 0.62, 1.5), 8)
    b.rock("rock", 0.55, (0.48, -0.22, 0.38), (0.8, 0.8, 1.1), 9)
    b.rock("rock_dk", 0.32, (-0.5, 0.32, 0.12), (1, 1, 0.8), 10)


def prop_arch():
    b = Part("base")
    pts = [(-1.5, 0, 0.1), (-1.35, 0.1, 1.1), (-0.8, 0.12, 2.0), (0.1, 0.05, 2.35), (0.95, -0.1, 1.9), (1.4, -0.12, 0.9), (1.5, 0, 0.05)]
    rs = [0.80, 0.62, 0.56, 0.50, 0.52, 0.56, 0.72]
    for i in range(len(pts) - 1):
        for k in range(3):
            t = k / 3
            p = Vector(pts[i]).lerp(Vector(pts[i + 1]), t)
            b.rock("rock" if (i + k) % 3 else "rock_dk", rs[i] * (1 - t) + rs[i + 1] * t, p, (1, 0.9, 0.95), i * 7 + k, sub=2)


def prop_columns():
    b = Part("base")
    rnd = random.Random(21)
    for q in range(-3, 4):
        for s in range(-3, 4):
            x, y = 0.26 * 1.74 * (q + s / 2), 0.26 * 1.52 * s
            d = math.hypot(x, y)
            if d > 1.05:
                continue
            h = max(0.15, 2.3 * (1 - d / 1.3) + rnd.uniform(-0.35, 0.35))
            b.cyl(rnd.choice(["rock_dk", "rock_dk", "rock"]), 0.255, h, (x, y, -0.05), (0, 0, 30), r2=0.245, seg=6, bevel=0.025)


def prop_crystal():
    b = Part("base")
    b.rock("rock_dk", 0.42, (0, 0, 0.04), (1.2, 1.1, 0.55), 31)
    rnd = random.Random(4)
    b.crystal("x_violet", 0.17, 1.35, (0, 0, 0.08), (6, -8, 0))
    for i in range(7):
        a = TAU * i / 7 + rnd.uniform(-0.3, 0.3)
        b.crystal("x_violet", rnd.uniform(0.07, 0.12), rnd.uniform(0.45, 0.95), (0.2 * math.cos(a), 0.2 * math.sin(a), 0.08), (-34 * math.sin(a), 34 * math.cos(a), 0))


def prop_fan():
    """Dry fan-coral shrub."""
    b = Part("base")
    rnd = random.Random(13)
    for i in range(7):
        a = TAU * i / 7 + rnd.uniform(-0.25, 0.25)
        h = rnd.uniform(0.45, 0.85)
        o = Vector((math.cos(a), math.sin(a), 0))
        tip = o * rnd.uniform(0.35, 0.6) + Vector((0, 0, h))
        b.tube("stalk", [(0, 0, 0), o * 0.14 + Vector((0, 0, h * 0.55)), tip], [0.045, 0.03, 0.016], 6)
        side = Vector((-math.sin(a), math.cos(a), 0))
        blade = [tip - side * 0.03, tip + side * 0.19 + Vector((0, 0, 0.12)) + o * 0.05, tip + o * 0.22 + Vector((0, 0, 0.30)), tip - side * 0.19 + Vector((0, 0, 0.12)) + o * 0.05]
        b.sheet("frond", [tuple(v) for v in blade], 0.014)


def prop_bulb():
    b = Part("base")
    rnd = random.Random(17)
    for i in range(5):
        a = TAU * i / 5
        x, y, h = 0.22 * math.cos(a), 0.22 * math.sin(a), rnd.uniform(0.3, 0.8)
        b.tube("stalk", [(x * 0.4, y * 0.4, 0), (x * 1.0, y * 1.0, h * 0.6), (x * 1.3, y * 1.3, h)], [0.04, 0.028, 0.02], 6)
        b.lathe("frond", [(0.03, 0), (0.12, 0.05), (0.13, 0.10), (0.10, 0.09)], (x * 1.3, y * 1.3, h - 0.03), seg=10)
        b.ball("bulb", 0.085, (x * 1.3, y * 1.3, h + 0.07), (1, 1, 1.2), seg=10, rings=8)


def prop_crates():
    b = Part("base")
    b.box("enamel", (0.62, 0.62, 0.52), (0, 0, 0.26), (0, 0, 12), 0.03)
    b.box("orange", (0.64, 0.64, 0.08), (0, 0, 0.26), (0, 0, 12), 0.012)
    b.box("teal", (0.48, 0.48, 0.42), (0.66, 0.12, 0.21), (0, 0, -18), 0.03)
    b.box("enamel_dk", (0.42, 0.42, 0.34), (0.04, 0.02, 0.69), (0, 0, 38), 0.03)
    b.cyl("orange", 0.17, 0.44, (-0.56, 0.28, 0), seg=14, bevel=0.025)
    b.cyl("steel", 0.175, 0.04, (-0.56, 0.28, 0.20), seg=14)


def prop_mast():
    b = Part("base")
    b.cyl("concrete", 0.30, 0.16, (0, 0, 0), seg=8, bevel=0.03)
    b.cyl("steel", 0.05, 2.5, (0, 0, 0.1), r2=0.03, seg=8)
    b.box("enamel", (0.24, 0.18, 0.36), (0, 0.10, 0.75), bevel=0.03)
    for s in (-1, 1):
        b.lathe("enamel", [(0.05, 0), (0.09, 0.10), (0.20, 0.26), (0.18, 0.25), (0.05, 0.08)], (s * 0.06, 0, 2.42), (0, s * 90, 0), 16)
    b.ball("lamp", 0.06, (0, 0, 2.66), seg=10, rings=8)


def prop_lander():
    """A colony lander that arrived somewhat faster than planned."""
    b = Part("base")
    m = (18, 0, 0)
    b.lathe("enamel", [(0.62, 0), (0.98, 0.35), (1.05, 1.0), (1.02, 2.0), (0.82, 2.7), (0.45, 3.1), (0.12, 3.25)], (0, -1.0, 0.25), (-66, 0, 0), 24)
    for t, mat in ((0.9, "orange"), (2.05, "teal")):
        b.lathe(mat, [(1.03, 0), (1.075, 0.03), (1.075, 0.26), (1.03, 0.29)], Vector((0, -1.0, 0.25)) + Euler((math.radians(-66), 0, 0)).to_matrix() @ Vector((0, 0, t)), (-66, 0, 0), 24)
    d = Euler((math.radians(-66), 0, 0)).to_matrix()
    for i in range(5):
        a = math.radians(-60 + i * 30)
        p = Vector((0, -1.0, 0.25)) + d @ Vector((1.03 * math.sin(a), 1.03 * math.cos(a), 1.6))
        b.ball("glass" if i % 2 else "gun", 0.13, p, seg=12, rings=8)
    for i in range(3):
        a = TAU * i / 3 + 0.5
        p = Vector((0, -1.0, 0.25)) + d @ Vector((0.40 * math.cos(a), 0.40 * math.sin(a), -0.30))
        b.lathe("gun", [(0.26, 0), (0.18, 0.22), (0.12, 0.34)], p, (-66, 0, 0), 14)
    for i in range(3):
        a = TAU * i / 3 + 0.2
        b.box("orange", (0.08, 0.9, 0.7), Vector((0, -1.0, 0.25)) + d @ Vector((1.2 * math.cos(a), 1.2 * math.sin(a), 0.35)), (-66, 0, math.degrees(a) - 90), 0.03, 0.5)
    for i in range(6):
        b.rock("rock", 0.32 + 0.06 * (i % 3), (1.0 * (-1) ** i, -0.4 + i * 0.42, 0.0), (1.2, 1.2, 0.6), 40 + i)


def prop_ribs():
    """Something enormous lay down here a long time ago."""
    b = Part("base")
    spine = [Vector((0.10 * math.sin(i * 0.7), -2.6 + i * 0.52, 0.62 + 0.42 * math.sin(math.pi * i / 10))) for i in range(11)]
    b.tube("bone", spine, [0.07 + 0.09 * math.sin(math.pi * (i + 0.6) / 11.2) for i in range(11)], 8)
    for i, p in enumerate(spine[1:-1]):
        b.box("bone", (0.10, 0.16, 0.34), p + Vector((0, 0, 0.20)), (-18, 0, 0), 0.02, 0.4)
        w = 1.25 * math.sin(math.pi * (i + 1.4) / 10.5) + 0.12
        for s in (-1, 1):
            if (i, s) in ((3, 1), (6, -1)):
                continue
            pts = [p, p + Vector((s * w * 0.55, 0.05, 0.16)), p + Vector((s * w, 0.12, -p.z * 0.42)), p + Vector((s * w * 0.86, 0.26, -p.z * 1.05))]
            fine = []
            for k in range(3):
                for t in (0, 0.34, 0.67):
                    q0, q1, q2, q3 = pts[max(k - 1, 0)], pts[k], pts[k + 1], pts[min(k + 2, 3)]
                    fine.append(0.5 * ((2 * q1) + (q2 - q0) * t + (2 * q0 - 5 * q1 + 4 * q2 - q3) * t * t + (3 * q1 - q0 - 3 * q2 + q3) * t ** 3))
            fine.append(pts[3])
            b.tube("bone", fine, [0.085 - 0.004 * k for k in range(len(fine))], 7)
    # The skull, half in the ground.
    h = spine[-1] + Vector((0, 0.52, -0.16))
    b.ball("bone", 0.46, h, (0.82, 1.15, 0.72), (14, 0, 0), 14, 9)
    b.ball("bone", 0.30, h + Vector((0, 0.52, -0.18)), (0.8, 1.2, 0.55), (10, 0, 0), 12, 8)
    for s in (-1, 1):
        b.ball("rock_dk", 0.13, h + Vector((s * 0.27, 0.20, 0.12)), (0.7, 1, 1), seg=10, rings=7)
        b.crystal("bone", 0.09, 0.62, h + Vector((s * 0.26, -0.10, 0.24)), (-46, s * 34, 0), 6, 0.4)
    for i in range(5):
        b.rock("rock", 0.20 + 0.05 * (i % 3), (1.0 * (-1) ** i, -1.8 + i * 0.9, 0.0), (1.3, 1.1, 0.6), 70 + i)


def prop_spire():
    b = Part("base")
    rnd = random.Random(33)
    b.crystal("ice", 0.34, 2.7, (0, 0, -0.1), (4, -5, 0), 5, 0.42)
    for i in range(8):
        a = TAU * i / 8 + rnd.uniform(-0.3, 0.3)
        r, lean = rnd.uniform(0.28, 0.62), rnd.uniform(10, 34)
        b.crystal("ice", rnd.uniform(0.12, 0.24), rnd.uniform(0.7, 1.9), (r * math.cos(a), r * math.sin(a), -0.08), (-lean * math.sin(a), lean * math.cos(a), 0), 5, 0.45)
    b.rock("rock", 0.55, (0, 0, -0.06), (1.5, 1.4, 0.4), 34)


def prop_shroom():
    b = Part("base")
    for x, y, h, r, seed in ((0, 0, 1.75, 0.80, 1), (0.62, 0.30, 0.95, 0.46, 2), (-0.48, 0.46, 0.66, 0.34, 3), (0.12, -0.62, 0.48, 0.26, 4)):
        lean = 0.16 * math.sin(seed * 2.4)
        top = Vector((x + lean, y + lean * 0.6, h))
        b.tube("stalk", [(x, y, -0.05), (x + lean * 0.2, y, h * 0.35), (x + lean * 0.6, y + lean * 0.3, h * 0.7), top], [r * 0.24, r * 0.15, r * 0.12, r * 0.17], 9)
        b.lathe("frond", [(r * 0.10, -0.02), (r * 0.62, -r * 0.06), (r, -r * 0.20), (r * 1.02, -r * 0.12), (r * 0.80, r * 0.20), (r * 0.42, r * 0.38), (r * 0.06, r * 0.44)], top, seg=20)
        b.lathe("bulb", [(r * 0.18, -r * 0.10), (r * 0.60, -r * 0.13), (r * 0.90, -r * 0.215), (r * 0.60, -r * 0.08)], top, seg=20)
        for k in range(7):
            a, q = TAU * k / 7 + seed, 0.30 + 0.42 * ((k * 0.37) % 1)
            b.ball("bulb", r * 0.075, top + Vector((math.cos(a) * r * q, math.sin(a) * r * q, r * (0.44 - 0.42 * q * q) - 0.01)), (1, 1, 0.6), seg=8, rings=6)


def prop_windpump():
    """The farm had water once."""
    b = Part("base")
    H = 3.0
    for sx in (-1, 1):
        for sy in (-1, 1):
            b.tube("timber", [(sx * 0.62, sy * 0.62, -0.1), (sx * 0.14, sy * 0.14, H)], [0.055, 0.04], 6)
    for z in (0.5, 1.15, 1.8, 2.4):
        w, v = 0.62 - 0.48 * z / H, 0.62 - 0.48 * min(z + 0.6, H) / H
        for q in range(4):
            r = Matrix.Rotation(q * math.pi / 2, 3, "Z")
            b.tube("timber", [r @ Vector((-w, -w, z)), r @ Vector((w, -w, z))], [0.028, 0.028], 5)
            b.tube("steel", [r @ Vector((-w, -w, z)), r @ Vector((v, -v, min(z + 0.6, H)))], [0.014, 0.014], 4)
    b.box("enamel_dk", (0.24, 0.62, 0.20), (0, 0, H + 0.06), bevel=0.03)
    for i in range(10):
        if i in (2, 3, 7):
            continue
        a = TAU * i / 10
        c = Vector((math.sin(a) * 0.52, -0.42, H + 0.06 + math.cos(a) * 0.52))
        b.box("enamel" if i % 2 else "orange", (0.20, 0.02, 0.62), c, (0, math.degrees(a), 0), 0.005, 0.55)
    b.cyl("steel", 0.09, 0.14, (0, -0.35, H + 0.06), (90, 0, 0), seg=10)
    b.sheet("orange", [(0, 0.36, H), (0, 1.0, H - 0.14), (0, 1.0, H + 0.34), (0, 0.36, H + 0.14)], 0.0, Matrix.Translation((0.01, 0, 0)))
    b.box("orange", (0.02, 0.62, 0.34), (0, 0.72, H + 0.08), bevel=0.005)
    b.cyl("steel", 0.42, 0.34, (1.10, 0.10, -0.04), seg=18, bevel=0.02)
    b.cyl("enamel_dk", 0.37, 0.02, (1.10, 0.10, 0.27), seg=18)


def prop_fence():
    b = Part("base")
    rnd = random.Random(9)
    for i in range(5):
        x = -1.8 + i * 0.9
        b.box("timber", (0.10, 0.09, 0.86), (x, 0, 0.34), (rnd.uniform(-9, 9), rnd.uniform(-9, 9), rnd.uniform(-9, 9)), 0.015)
        if i < 4:
            for z in (0.30, 0.58):
                if (i, z) in ((1, 0.58), (3, 0.30)):
                    continue
                b.box("timber", (0.94, 0.035, 0.09), (x + 0.45, 0.05, z), (0, rnd.uniform(-5, 5), 0), 0.01)
    b.box("timber", (0.90, 0.04, 0.09), (-0.5, 0.32, 0.02), (0, 0, 28), 0.01)


def militia_solo():
    b = Part("base")
    militia("body", (0, 0, 0), b, scale=1.1)


def missile():
    b = Part("base")
    b.cyl("enamel", 0.05, 0.34, (0, -0.17, 0), (-90, 0, 0), seg=10)
    b.cyl("orange", 0.05, 0.12, (0, 0.17, 0), (-90, 0, 0), r2=0.006, seg=10)
    for a in (0, 90, 180, 270):
        r = math.radians(a)
        b.box("teal", (0.012, 0.11, 0.09), (0.07 * math.sin(r), -0.13, 0.07 * math.cos(r)), (0, a, 0), 0.003)
    b.cyl("lamp", 0.04, 0.05, (0, -0.21, 0), (-90, 0, 0), seg=8)


def shell_round():
    b = Part("base")
    b.lathe("brass", [(0.05, -0.14), (0.085, -0.10), (0.095, 0.04), (0.06, 0.13), (0.01, 0.19)], (0, 0, 0), (-90, 0, 0), 12)
    b.lathe("orange", [(0.096, 0), (0.102, 0.02), (0.096, 0.04)], (0, -0.04, 0), (-90, 0, 0), 12)


MODELS = {
    "nib": nib, "drudge": drudge, "bulwark": bulwark, "veil": veil, "brooder": brooder, "chorister": chorister,
    "cathedral": cathedral, "sexton": sexton,
    "tower_muster": tower_muster, "tower_autocannon": tower_autocannon, "tower_mortar": tower_mortar,
    "tower_cryo": tower_cryo, "tower_arc": tower_arc, "tower_lance": tower_lance, "tower_skyhook": tower_skyhook,
    "tower_mines": tower_mines, "tower_barricade": tower_barricade,
    "beacon": beacon, "burrow": burrow,
    "prop_rock_a": prop_rock_a, "prop_rock_b": prop_rock_b, "prop_arch": prop_arch, "prop_columns": prop_columns,
    "prop_crystal": prop_crystal, "prop_fan": prop_fan, "prop_bulb": prop_bulb, "prop_crates": prop_crates,
    "prop_ribs": prop_ribs, "prop_spire": prop_spire, "prop_shroom": prop_shroom, "prop_windpump": prop_windpump, "prop_fence": prop_fence,
    "prop_mast": prop_mast, "prop_lander": prop_lander, "militia": militia_solo, "missile": missile, "shell": shell_round,
}


def build(name):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    PARTS.clear()
    MODELS[name]()
    for p in PARTS:
        p.finish()


def main():
    argv = sys.argv[sys.argv.index("--") + 1:]
    out = os.path.abspath(argv.pop(0))
    names = argv or list(MODELS)
    os.makedirs(out, exist_ok=True)
    for n in names:
        build(n)
        tris = sum(len(p.vertices) - 2 for o in bpy.data.objects if o.type == "MESH" for p in o.data.polygons)
        bpy.ops.export_scene.gltf(filepath=os.path.join(out, n + ".glb"), export_format="GLB", export_yup=True,
                                  export_animations=False, export_apply=True, export_texcoords=False)
        print(f"MODEL {n:18} {len(PARTS):3} nodes {tris:6} tris")


if __name__ == "__main__":
    main()
