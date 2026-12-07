# A song's concert stage, rendered in Blender and shown on the TV.
#
# blender -b --factory-startup --python stage.py -- job.json
#
# The server (`render.ts`) writes the job: the song's analysis, its cover,
# and its music video (or, without one, its montage's pictures), and where
# the frames go. Each frame is the song at that moment: a curved LED wall
# with the cover, or the music video in time with the song in the big
# parts; LED blades either side, a slice of the picture each; moving heads
# throwing beams through haze, programmed from the analysis as a lighting
# designer would (kicks on half the rig, snares on the other, a build pulls
# every beam to one point and goes dark the half beat before it lands, the
# landing fans out in white); lasers for the biggest moments; a crowd of
# silhouettes that bounces, raises its hands, and jumps; a black mirror
# floor. The song's id seeds the stage's design and each part's lighting
# and camera, so a song looks the same every time and unlike the next.
#
# Frames are written as JPEGs, numbered from 0. A frame already on disk is
# kept, so a render that was stopped goes on where it left off (the last
# one is drawn again, in case it was cut off). Progress lines start with
# FRAME.

import bpy, json, math, sys, os, hashlib, colorsys, time
import bmesh
import numpy as np
from mathutils import Vector, Euler, Matrix

job = json.load(open(sys.argv[sys.argv.index('--') + 1]))
FPS = job['fps']
W, H = job['width'], job['height']
OUT = job['out']
os.makedirs(OUT, exist_ok=True)

# ====================================================================
# The song
# ====================================================================
a = json.load(open(job['analysis']))
seed = int(hashlib.sha256(a['videoId'].encode()).hexdigest()[:8], 16)
R = np.random.default_rng(seed)
tempo = a['tempo'] or 120.0
beat = 60.0 / tempo
bar = beat * 4
DURATION = a['durationSeconds']
estep = a['energyStepSeconds']
_e = np.array(a['energy'] or [0.5], float)
_k = max(1, int(round(beat / estep)))
_e = np.convolve(_e, np.ones(_k) / _k, mode='same')
_e /= max(1e-6, _e.max())
_et = np.arange(len(_e)) * estep


def energy(t):
    return float(np.interp(t, _et, _e))


kicks = np.array(a['kicks'], float)
snares = np.array(a['snares'], float)
hats = np.array(a['hats'], float)
beats_ = np.array(a['beats'], float)
downbeats = np.array(a['downbeats'], float)
sections = a['sections'] or [{'startSeconds': 0, 'endSeconds': DURATION, 'kind': 'Verse', 'group': 0, 'energy': 0.5}]
chords = a['chords']
cho = a['choreography']
lands = sorted(set([round(d, 3) for d in a['drops']] + [round(b['landSeconds'], 3) for b in cho['builds']]))
climax = cho.get('climax')
anchor = float(downbeats[0]) if len(downbeats) else 0.0


def env(times, t, decay):
    m = (times <= t) & (times > t - decay * 6)
    d = t - times[m]
    return float(np.exp(-d / decay).sum()) if len(d) else 0.0


def section_at(t):
    for i, s in enumerate(sections):
        if s['startSeconds'] <= t < s['endSeconds']:
            return i, s
    return len(sections) - 1, sections[-1]


def build_at(t):
    for b in cho['builds']:
        if b['startSeconds'] <= t < b['landSeconds']:
            span = max(1e-3, b['landSeconds'] - b['startSeconds'])
            return (t - b['startSeconds']) / span, b['strength'], b['landSeconds']
    return 0.0, 0.0, None


def since_land(t):
    past = [t - d for d in lands if d <= t]
    return min(past) if past else 1e9


def chord_at(t):
    found = None
    for ch in chords:
        if ch['startSeconds'] <= t:
            found = ch
        else:
            break
    return found


def in_strobe(t):
    return any(s['startSeconds'] <= t < s['endSeconds'] for s in cho['strobes'])


def in_climax(t):
    return bool(climax) and climax['startSeconds'] <= t < climax['endSeconds']


def beat_phase(t):
    i = int(np.searchsorted(beats_, t, side='right')) - 1
    if i < 0 or i + 1 >= len(beats_):
        return (t / beat) % 1.0
    return (t - beats_[i]) / max(1e-3, beats_[i + 1] - beats_[i])


def smooth(x):
    x = min(1.0, max(0.0, x))
    return x * x * (3 - 2 * x)


def wob(t, f, s=0.0):
    return math.sin(t * f + s) * 0.6 + math.sin(t * f * 2.17 + s * 1.3) * 0.4


# ====================================================================
# The cover's colors: its strongest hue, and a second one; a cover of one
# family of hues is paired with warm light.
# ====================================================================
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
cover = bpy.data.images.load(job['cover'])


def cover_palette(img):
    px = np.array(img.pixels[:], np.float32).reshape(img.size[1], img.size[0], 4)[::-1, :, :3]
    flat = px[::4, ::4].reshape(-1, 3)
    hsv = np.array([colorsys.rgb_to_hsv(*p) for p in flat])
    weight = hsv[:, 1] * hsv[:, 2]
    buckets = (hsv[:, 0] * 24).astype(int) % 24
    hist = np.bincount(buckets, weights=weight, minlength=24)
    h1 = int(hist.argmax())
    far = [(hist[b], b) for b in range(24)
           if min(abs(b - h1), 24 - abs(b - h1)) >= 6 and hist[b] > hist[h1] * 0.12]
    first = np.array(colorsys.hsv_to_rgb((h1 + 0.5) / 24, 0.85, 1.0))
    if hist[h1] < 1e-3:   # a cover without color: cool white and warm white
        return np.array([0.75, 0.85, 1.0]), np.array([1.0, 0.72, 0.42])
    second = np.array(colorsys.hsv_to_rgb((max(far)[1] + 0.5) / 24, 0.85, 1.0)) if far else np.array([1.0, 0.72, 0.42])
    return first, second


COL_A, COL_B = cover_palette(cover)
WHITE = np.array([1.0, 0.96, 0.9])

# ====================================================================
# The render
# ====================================================================
sc.render.engine = 'BLENDER_EEVEE_NEXT'
ee = sc.eevee
ee.taa_render_samples = job.get('samples', 16)
ee.use_raytracing = True
try:
    ee.ray_tracing_options.resolution_scale = '2'
    ee.ray_tracing_options.use_denoise = True
except Exception as ex:
    print('ray tracing options', ex)
ee.use_volumetric_shadows = False
ee.volumetric_tile_size = '4'
ee.volumetric_samples = 48
ee.volumetric_start = 0.5
ee.volumetric_end = 90
sc.render.resolution_x, sc.render.resolution_y = W, H
sc.render.image_settings.file_format = 'JPEG'
sc.render.image_settings.quality = 94
sc.view_settings.view_transform = 'AgX'
try:
    sc.view_settings.look = 'AgX - Medium High Contrast'
except Exception as ex:
    print('look', ex)

# ---- the stage's design, from the song's id ----
WALL_W = float(R.choice([30, 34, 38]))
WALL_H = WALL_W * 9 / 16
WALL_CURVE = float(R.uniform(0.0, 0.5))        # radians of arc each side
WALL_Z = float(R.uniform(1.5, 3.0))
WALL_Y = 18.0
BLADES = int(R.integers(5, 9))                   # per side
BLADE_H = float(R.uniform(8, 12))
BLADE_W = float(R.uniform(1.1, 1.8))
BLADE_ANGLE = float(R.uniform(35, 60))
BLADE_X0 = WALL_W / 2 * 0.75 + 2
RIG = int(R.integers(8, 15))
RIG_SHAPE = str(R.choice(['line', 'arc', 'double']))
BEAM_DEG = float(R.uniform(4, 8))
HAZE = float(R.uniform(0.012, 0.03))
LZ = int(R.integers(8, 15))
print('design', dict(wall=WALL_W, curve=round(WALL_CURVE, 2), blades=BLADES, rig=RIG,
                     shape=RIG_SHAPE, beam=round(BEAM_DEG, 1), haze=round(HAZE, 3)), flush=True)


def new_mat(name):
    m = bpy.data.materials.new(name)
    m.use_nodes = True
    ns = m.node_tree.nodes
    for n in list(ns):
        if n.type != 'OUTPUT_MATERIAL':
            ns.remove(n)
    return m, ns, m.node_tree.links


def link(ob):
    sc.collection.objects.link(ob)
    return ob


def dark_material(name, color, roughness):
    m, ns, ls = new_mat(name)
    b = ns.new('ShaderNodeBsdfPrincipled')
    b.inputs['Base Color'].default_value = (*color, 1)
    b.inputs['Roughness'].default_value = roughness
    ls.new(b.outputs[0], ns['Material Output'].inputs['Surface'])
    return m


def object_attribute(ns, name):
    n = ns.new('ShaderNodeAttribute')
    n.attribute_type = 'OBJECT'
    n.attribute_name = name
    return n


# world: black, filled with haze
world = bpy.data.worlds.new('world')
sc.world = world
world.use_nodes = True
wn, wl = world.node_tree.nodes, world.node_tree.links
wn['Background'].inputs['Color'].default_value = (0.002, 0.002, 0.003, 1)
haze = wn.new('ShaderNodeVolumeScatter')
haze.inputs['Density'].default_value = HAZE
haze.inputs['Anisotropy'].default_value = 0.55
wl.new(haze.outputs[0], wn['World Output'].inputs['Volume'])

# floor: black and wet, its gloss a little uneven
floor_me = bpy.data.meshes.new('floor')
floor_me.from_pydata([(-200, -200, 0), (200, -200, 0), (200, 200, 0), (-200, 200, 0)], [], [(0, 1, 2, 3)])
link(bpy.data.objects.new('floor', floor_me))
fm, fn, fl = new_mat('floor')
fb = fn.new('ShaderNodeBsdfPrincipled')
fb.inputs['Base Color'].default_value = (0.006, 0.006, 0.007, 1)
fb.inputs['Specular IOR Level'].default_value = 0.6
fnoise = fn.new('ShaderNodeTexNoise')
fnoise.inputs['Scale'].default_value = 0.35
fnoise.inputs['Detail'].default_value = 6
frange = fn.new('ShaderNodeMapRange')
frange.inputs['From Min'].default_value = 0.4
frange.inputs['From Max'].default_value = 0.65
frange.inputs['To Min'].default_value = 0.03
frange.inputs['To Max'].default_value = 0.22
fl.new(fnoise.outputs['Fac'], frange.inputs['Value'])
fl.new(frange.outputs[0], fb.inputs['Roughness'])
fl.new(fb.outputs[0], fn['Material Output'].inputs['Surface'])
floor_me.materials.append(fm)
body_mat = dark_material('body', (0.01, 0.01, 0.012), 0.5)

# ====================================================================
# Pictures: the music video, or the montage's pictures, or the cover
# ====================================================================
VIDEO = job.get('video')            # {path, fps, synced, offset, picks}
ATLAS = job.get('atlas')            # {path, columns, rows, count}
atlas_img = bpy.data.images.load(ATLAS['path']) if ATLAS else None


MOVIES = []


def movie():
    im = bpy.data.images.load(VIDEO['path'], check_existing=False)
    im.source = 'MOVIE'
    MOVIES.append(im)
    return im


def tex_node(ns, image):
    tn = ns.new('ShaderNodeTexImage')
    tn.image = image
    tn.extension = 'EXTEND'
    if image.source == 'MOVIE':
        iu = tn.image_user
        iu.frame_duration = image.frame_duration
        iu.frame_start = 1
        iu.use_auto_refresh = True
    return tn


def set_video(tn, F, seconds):
    n = tn.image.frame_duration
    target = max(1, min(n, int(round(seconds * VIDEO['fps'])) + 1))
    tn.image_user.frame_offset = target - F


def led_mask(ns, ls, uv_socket, cols, rows, fill, floor):
    # LED pixels: bright on each pixel, dimmer in the gaps
    sep = ns.new('ShaderNodeSeparateXYZ')
    ls.new(uv_socket, sep.inputs[0])
    out = None
    for axis, n in (('X', cols), ('Y', rows)):
        m = ns.new('ShaderNodeMath')
        m.operation = 'MULTIPLY'
        m.inputs[1].default_value = n
        ls.new(sep.outputs[axis], m.inputs[0])
        fr = ns.new('ShaderNodeMath')
        fr.operation = 'FRACT'
        ls.new(m.outputs[0], fr.inputs[0])
        d = ns.new('ShaderNodeMath')
        d.operation = 'SUBTRACT'
        d.inputs[1].default_value = 0.5
        ls.new(fr.outputs[0], d.inputs[0])
        ab = ns.new('ShaderNodeMath')
        ab.operation = 'ABSOLUTE'
        ls.new(d.outputs[0], ab.inputs[0])
        st = ns.new('ShaderNodeMapRange')
        st.inputs['From Min'].default_value = fill / 2
        st.inputs['From Max'].default_value = fill / 2 - 0.12
        ls.new(ab.outputs[0], st.inputs['Value'])
        if out is None:
            out = st.outputs[0]
        else:
            mul = ns.new('ShaderNodeMath')
            mul.operation = 'MULTIPLY'
            ls.new(out, mul.inputs[0])
            ls.new(st.outputs[0], mul.inputs[1])
            out = mul.outputs[0]
    lift = ns.new('ShaderNodeMapRange')
    lift.inputs['To Min'].default_value = floor
    ls.new(out, lift.inputs['Value'])
    return lift.outputs[0]


# ---- the LED wall: the cover, or the music video, or a montage picture ----
seg = 96
radius = (WALL_W / 2) / math.sin(WALL_CURVE) if WALL_CURVE > 0.01 else None
wall_verts = []
for i in range(seg + 1):
    u = i / seg
    if radius:
        phi = (u - 0.5) * 2 * WALL_CURVE
        x, y = radius * math.sin(phi), WALL_Y - radius * (1 - math.cos(phi))
    else:
        x, y = (u - 0.5) * WALL_W, WALL_Y
    wall_verts += [(x, y, WALL_Z), (x, y, WALL_Z + WALL_H)]
wall_me = bpy.data.meshes.new('wall')
wall_me.from_pydata(wall_verts, [], [(i * 2, i * 2 + 2, i * 2 + 3, i * 2 + 1) for i in range(seg)])
wall_uv = wall_me.uv_layers.new()
for poly in wall_me.polygons:
    for li in poly.loop_indices:
        vi = wall_me.loops[li].vertex_index
        wall_uv.data[li].uv = ((vi // 2) / seg, vi % 2)
link(bpy.data.objects.new('wall', wall_me))
wm, wns, wls = new_mat('wall')
w_uv = wns.new('ShaderNodeTexCoord')
w_pan = wns.new('ShaderNodeMapping')          # the slow zoom across a still
wls.new(w_uv.outputs['UV'], w_pan.inputs['Vector'])
# the square cover, filling the wall's width
w_cmap = wns.new('ShaderNodeMapping')
w_cmap.inputs['Scale'].default_value = (1, 9 / 16, 1)
w_cmap.inputs['Location'].default_value = (0, (1 - 9 / 16) / 2, 0)
wls.new(w_pan.outputs[0], w_cmap.inputs['Vector'])
w_cover = tex_node(wns, cover)
wls.new(w_cmap.outputs[0], w_cover.inputs['Vector'])
w_mix = wns.new('ShaderNodeMix')
w_mix.data_type = 'RGBA'
wls.new(w_cover.outputs['Color'], w_mix.inputs[7])
w_video = None
w_cell = None
if VIDEO:
    w_video = tex_node(wns, movie())
    wls.new(w_pan.outputs[0], w_video.inputs['Vector'])
    wls.new(w_video.outputs['Color'], w_mix.inputs[6])
elif atlas_img:
    w_cell = wns.new('ShaderNodeMapping')     # one cell of the atlas
    wls.new(w_pan.outputs[0], w_cell.inputs['Vector'])
    w_atlas = tex_node(wns, atlas_img)
    wls.new(w_cell.outputs[0], w_atlas.inputs['Vector'])
    wls.new(w_atlas.outputs['Color'], w_mix.inputs[6])
# The picture's tone: full color in the big parts, a duotone in the song's
# palette in the rest (dark, the first color, a pale tint of it), so the
# video plays all through and the parts still look apart.
w_tone = None
pic_links = [l for l in wm.node_tree.links if l.to_socket == w_mix.inputs[6]]
if pic_links:
    picture = pic_links[0].from_socket
    wls.remove(pic_links[0])
    w_bw = wns.new('ShaderNodeRGBToBW')
    wls.new(picture, w_bw.inputs[0])
    w_ramp = wns.new('ShaderNodeValToRGB')
    stops = w_ramp.color_ramp.elements
    stops[0].position, stops[0].color = 0.04, (0.0, 0.0, 0.0, 1.0)
    stops[1].position, stops[1].color = 0.95, (*[float(0.55 * c + 0.45) for c in COL_A], 1.0)
    middle = stops.new(0.45)
    middle.color = (*[float(c) * 0.8 for c in COL_A], 1.0)
    wls.new(w_bw.outputs[0], w_ramp.inputs['Fac'])
    w_tone = wns.new('ShaderNodeMix')
    w_tone.data_type = 'RGBA'
    wls.new(picture, w_tone.inputs[6])
    wls.new(w_ramp.outputs['Color'], w_tone.inputs[7])
    wls.new(w_tone.outputs[2], w_mix.inputs[6])
# Contrast, so a pale cover or a bright sky doesn't wash the wall out.
w_gamma = wns.new('ShaderNodeGamma')
w_gamma.inputs['Gamma'].default_value = 1.35
wls.new(w_mix.outputs[2], w_gamma.inputs['Color'])
w_grid = led_mask(wns, wls, w_uv.outputs['UV'], 320, 180, 0.88, 0.45)
w_led = wns.new('ShaderNodeVectorMath')
w_led.operation = 'SCALE'
wls.new(w_gamma.outputs[0], w_led.inputs[0])
wls.new(w_grid, w_led.inputs['Scale'])
w_emit = wns.new('ShaderNodeEmission')
wls.new(w_led.outputs[0], w_emit.inputs['Color'])
wls.new(w_emit.outputs[0], wns['Material Output'].inputs['Surface'])
wall_me.materials.append(wm)
bpy.ops.mesh.primitive_cube_add(size=1)
wall_back = bpy.context.object
wall_back.scale = (WALL_W + 1.2, 0.6, WALL_H + 1.2)
wall_back.location = (0, WALL_Y + 0.8, WALL_Z + WALL_H / 2)
wall_back.data.materials.append(body_mat)


def show_cell(mapping, index):
    # the atlas cell `index`, mapped onto 0..1; a square photo shows its
    # middle band, so it fills the 16:9 wall without stretching
    cols, rows = ATLAS['columns'], ATLAS['rows']
    c, r = index % cols, index // cols
    used = min(1.0, ATLAS.get('aspect', 16 / 9) / (16 / 9))
    mapping.inputs['Scale'].default_value = (1 / cols, used / rows, 1)
    mapping.inputs['Location'].default_value = (c / cols, 1 - (r + 1) / rows + (1 - used) / rows / 2, 0)


# ---- LED blades: standing panels either side, each a slice of one picture ----
bm_, bns, bls = new_mat('blade')
b_uv = bns.new('ShaderNodeTexCoord')
b_sep = bns.new('ShaderNodeSeparateXYZ')
bls.new(b_uv.outputs['UV'], b_sep.inputs[0])
b_slice = object_attribute(bns, 'slice')      # (u offset, u scale, -)
b_wash = object_attribute(bns, 'wash')        # rgb
b_level = object_attribute(bns, 'mix')        # (picture share, gain, -)
b_ssep = bns.new('ShaderNodeSeparateXYZ')
bls.new(b_slice.outputs['Vector'], b_ssep.inputs[0])
b_u = bns.new('ShaderNodeMath')
b_u.operation = 'MULTIPLY_ADD'
bls.new(b_sep.outputs['X'], b_u.inputs[0])
bls.new(b_ssep.outputs['Y'], b_u.inputs[1])
bls.new(b_ssep.outputs['X'], b_u.inputs[2])
b_xy = bns.new('ShaderNodeCombineXYZ')
bls.new(b_u.outputs[0], b_xy.inputs['X'])
bls.new(b_sep.outputs['Y'], b_xy.inputs['Y'])
b_image = movie() if VIDEO else (atlas_img or cover)
b_cell = None
if not VIDEO and atlas_img:
    b_cell = bns.new('ShaderNodeMapping')
    bls.new(b_xy.outputs[0], b_cell.inputs['Vector'])
b_tex = tex_node(bns, b_image)
bls.new((b_cell or b_xy).outputs[0], b_tex.inputs['Vector'])
b_msep = bns.new('ShaderNodeSeparateXYZ')
bls.new(b_level.outputs['Vector'], b_msep.inputs[0])
b_mix = bns.new('ShaderNodeMix')
b_mix.data_type = 'RGBA'
bls.new(b_msep.outputs['X'], b_mix.inputs[0])
bls.new(b_wash.outputs['Color'], b_mix.inputs[6])
bls.new(b_tex.outputs['Color'], b_mix.inputs[7])
b_grid = led_mask(bns, bls, b_uv.outputs['UV'], 12, 96, 0.8, 0.45)
b_gain = bns.new('ShaderNodeMath')
b_gain.operation = 'MULTIPLY'
bls.new(b_grid, b_gain.inputs[0])
bls.new(b_msep.outputs['Y'], b_gain.inputs[1])
b_emit = bns.new('ShaderNodeEmission')
bls.new(b_mix.outputs[2], b_emit.inputs['Color'])
bls.new(b_gain.outputs[0], b_emit.inputs['Strength'])
bls.new(b_emit.outputs[0], bns['Material Output'].inputs['Surface'])


def quad(name, w, h):
    qm = bpy.data.meshes.new(name)
    qm.from_pydata([(-w / 2, 0, 0), (w / 2, 0, 0), (w / 2, 0, h), (-w / 2, 0, h)], [], [(0, 1, 2, 3)])
    uv = qm.uv_layers.new()
    for li, c in enumerate([(0, 0), (1, 0), (1, 1), (0, 1)]):
        uv.data[li].uv = c
    return link(bpy.data.objects.new(name, qm))


blades = []
for side in (-1, 1):
    for k in range(BLADES):
        f = k / max(1, BLADES - 1)
        x = side * (BLADE_X0 + f * 9)
        y = WALL_Y - 3 - f * 26
        ob = quad(f'blade{side}{k}', BLADE_W, BLADE_H)
        ob.location = (x, y, 0.4)
        ob.rotation_euler = (0, 0, -math.radians(BLADE_ANGLE) * side)
        ob.data.materials.append(bm_)
        bpy.ops.mesh.primitive_cube_add(size=1)
        body = bpy.context.object
        body.scale = (BLADE_W + 0.12, 0.12, BLADE_H + 0.12)
        body.rotation_euler = ob.rotation_euler
        body.location = Vector((x, y, 0.4 + BLADE_H / 2)) + Euler(ob.rotation_euler).to_matrix() @ Vector((0, 0.07, 0))
        body.data.materials.append(body_mat)
        order = k if side < 0 else (BLADES - 1 - k)
        blades.append(dict(ob=ob, side=side, i=(0 if side < 0 else BLADES) + order))
NBL = len(blades)
for b in blades:
    b['ob']['slice'] = (b['i'] / NBL, 1 / NBL, 0.0)
    b['ob']['wash'] = (1.0, 1.0, 1.0)
    b['ob']['mix'] = (1.0, 1.0, 0.0)

# ---- the rig: moving heads over the wall (and, in a double rig, on the floor) ----
lens_m, lns, lls = new_mat('lens')
l_emit = lns.new('ShaderNodeEmission')
l_attr = object_attribute(lns, 'beam')
lls.new(l_attr.outputs['Color'], l_emit.inputs['Color'])
lls.new(l_emit.outputs[0], lns['Material Output'].inputs['Surface'])
TOP_Z = WALL_Z + WALL_H + 1.5
lights = []
for i in range(RIG):
    f = i / max(1, RIG - 1)
    on_floor = False
    if RIG_SHAPE == 'line':
        pos = Vector(((f - 0.5) * WALL_W * 1.05, WALL_Y - 1.5, TOP_Z))
    elif RIG_SHAPE == 'arc':
        ang = (f - 0.5) * math.radians(150)
        pos = Vector((math.sin(ang) * WALL_W * 0.62, WALL_Y - 2 - math.cos(ang) * 7, TOP_Z - abs(f - 0.5) * 7))
    else:
        on_floor = i % 2 == 1
        pos = (Vector(((f - 0.5) * WALL_W, WALL_Y - 2.5, 0.35)) if on_floor
               else Vector(((f - 0.5) * WALL_W * 1.05, WALL_Y - 1.5, TOP_Z)))
    ld = bpy.data.lights.new(f'head{i}', 'SPOT')
    ld.spot_size = math.radians(BEAM_DEG)
    ld.spot_blend = 0.2
    ld.use_shadow = False
    ld.volume_factor = 100.0      # the beam through the haze, without flooding the floor
    lo = link(bpy.data.objects.new(f'head{i}', ld))
    lo.location = pos
    bpy.ops.mesh.primitive_uv_sphere_add(radius=0.28, segments=16, ring_count=8, location=pos)
    lens_ob = bpy.context.object
    lens_ob.data.materials.append(lens_m)
    lights.append(dict(ob=lo, lens=lens_ob, i=i, f=f, pos=pos, floor=on_floor))

# ---- the crowd: silhouettes between us and the stage, one mesh ----
def person(arms_up):
    bm = bmesh.new()
    bmesh.ops.create_uvsphere(bm, u_segments=10, v_segments=7, radius=0.115,
                              matrix=Matrix.Translation((0, 0, 1.64)))
    bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=False, segments=10, radius1=0.16, radius2=0.21,
                          depth=0.62, matrix=Matrix.Translation((0, 0, 1.17)))
    bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=False, segments=8, radius1=0.15, radius2=0.16,
                          depth=0.86, matrix=Matrix.Translation((0, 0, 0.43)))
    for sg in (-1, 1):
        shoulder = Vector((sg * 0.19, 0, 1.42))
        hand = Vector((sg * 0.33, 0.06, 2.12)) if arms_up else Vector((sg * 0.25, 0.02, 0.8))
        d = hand - shoulder
        mtx = Matrix.Translation((shoulder + hand) / 2) @ d.to_track_quat('Z', 'Y').to_matrix().to_4x4()
        bmesh.ops.create_cone(bm, cap_ends=True, cap_tris=False, segments=6, radius1=0.05, radius2=0.045,
                              depth=d.length, matrix=mtx)
    verts = np.array([v.co[:] for v in bm.verts], np.float32)
    faces = [[v.index for v in face.verts] for face in bm.faces]
    bm.free()
    return verts, faces


P_DOWN, FACES = person(False)
P_UP, _ = person(True)
CR = np.random.default_rng(seed + 5)
spots = []
for yy in np.arange(-38, -11, 0.95):
    for xx in np.arange(-15, 15, 0.85):
        if CR.random() < 0.86:
            spots.append((xx + CR.uniform(-0.3, 0.3), yy + CR.uniform(-0.3, 0.3),
                          CR.uniform(-0.35, 0.35), CR.uniform(0.9, 1.08)))
spots = np.array(spots, np.float32)
NP_ = len(spots)
NV = len(P_DOWN)
cos_, sin_ = np.cos(spots[:, 2]), np.sin(spots[:, 2])


def place(template):
    t = template[None, :, :] * spots[:, 3, None, None]
    x = t[:, :, 0] * cos_[:, None] - t[:, :, 1] * sin_[:, None] + spots[:, 0, None]
    y = t[:, :, 0] * sin_[:, None] + t[:, :, 1] * cos_[:, None] + spots[:, 1, None]
    return np.stack([x, y, t[:, :, 2]], -1)


CROWD_DOWN, CROWD_UP = place(P_DOWN), place(P_UP)
crowd_me = bpy.data.meshes.new('crowd')
crowd_me.from_pydata(CROWD_DOWN.reshape(-1, 3).tolist(), [],
                     [[v + p * NV for v in face] for p in range(NP_) for face in FACES])
crowd_me.materials.append(dark_material('crowd', (0.012, 0.012, 0.014), 0.55))
link(bpy.data.objects.new('crowd', crowd_me))
crowd_off = CR.uniform(-0.12, 0.12, NP_).astype(np.float32)
crowd_amp = CR.uniform(0.6, 1.3, NP_).astype(np.float32)
crowd_r = CR.random(NP_).astype(np.float32)

# ---- lasers: a fan from over the wall, for the biggest moments ----
laser_origin = Vector((0, WALL_Y - 1.0, WALL_Z + WALL_H + 0.9))
lzm, lzn, lzl = new_mat('laser')
lz_emit = lzn.new('ShaderNodeEmission')
lz_attr = object_attribute(lzn, 'laser')
lzl.new(lz_attr.outputs['Color'], lz_emit.inputs['Color'])
lzl.new(lz_emit.outputs[0], lzn['Material Output'].inputs['Surface'])
lasers = []
for i in range(LZ):
    bpy.ops.mesh.primitive_cylinder_add(vertices=6, radius=0.022, depth=1)
    ob = bpy.context.object
    ob.data.transform(Matrix.Translation((0, 0, 0.5)))
    ob.location = laser_origin
    ob.scale = (1, 1, 140)
    ob.data.materials.append(lzm)
    lasers.append(ob)

# ---- the camera ----
bpy.ops.object.camera_add()
cam = bpy.context.object
sc.camera = cam
cam.data.clip_end = 300
cam.data.dof.use_dof = True
cam.data.dof.aperture_fstop = 2.2
cam.data.sensor_width = 36

# ---- the lens: bloom, a little fringing, a vignette ----
sc.use_nodes = True
ct = sc.node_tree
cn, cl = ct.nodes, ct.links
for n in list(cn):
    cn.remove(n)
rl = cn.new('CompositorNodeRLayers')
glare = cn.new('CompositorNodeGlare')
for kind in ('BLOOM', 'FOG_GLOW'):
    try:
        glare.glare_type = kind
        break
    except Exception:
        pass
glare.quality = 'HIGH'
glare.threshold = 0.9
for attr, value in (('size', 7), ('mix', -0.55)):
    try:
        setattr(glare, attr, value)
    except Exception:
        pass
lensd = cn.new('CompositorNodeLensdist')
lensd.use_fit = True
# the vignette, drawn once: a blur in the compositor costs a third of each frame
vy, vx = np.mgrid[0:H, 0:W].astype(np.float32)
vd = np.sqrt(((vx + 0.5) / W - 0.5) ** 2 / 0.575 ** 2 + ((vy + 0.5) / H - 0.5) ** 2 / 0.525 ** 2)
vv = 1.0 - 0.65 * np.clip((vd - 0.45) / 0.75, 0, 1) ** 1.6
vimg = bpy.data.images.new('vignette', W, H, float_buffer=True)
vimg.pixels.foreach_set(np.repeat(vv.reshape(-1, 1), 4, 1).astype(np.float32).reshape(-1))
vnode = cn.new('CompositorNodeImage')
vnode.image = vimg
vig = cn.new('CompositorNodeMixRGB')
vig.blend_type = 'MULTIPLY'
vig.inputs[0].default_value = 1
comp = cn.new('CompositorNodeComposite')
cl.new(rl.outputs['Image'], glare.inputs['Image'])
cl.new(glare.outputs['Image'], lensd.inputs['Image'])
cl.new(lensd.outputs['Image'], vig.inputs[1])
cl.new(vnode.outputs['Image'], vig.inputs[2])
cl.new(vig.outputs['Image'], comp.inputs['Image'])

# ====================================================================
# The show: each part of the song gets a light pattern and a camera shot,
# the same each time that part comes back.
# ====================================================================
LOOKS = {
    'Intro': (['still', 'sweep'], ['wide_dolly', 'low_glide']),
    'Verse': (['sweep', 'chase', 'cross'], ['low_glide', 'blade_track', 'close_up']),
    'PreChorus': (['converge', 'chase'], ['wide_dolly', 'crane']),
    'Chorus': (['fan', 'ballyhoo', 'cross'], ['orbit', 'crane', 'wide_push']),
    'Bridge': (['still', 'sweep', 'cross'], ['close_up', 'orbit']),
    'Outro': (['still', 'sweep'], ['wide_pull', 'crane']),
}
# Shots each part may also cut to, beyond its own.
EXTRA_SHOTS = {
    'Intro': ['crane'],
    'Verse': ['wide_dolly', 'orbit'],
    'PreChorus': ['blade_track', 'low_glide'],
    'Chorus': ['low_glide', 'blade_track'],
    'Bridge': ['wide_pull', 'low_glide'],
    'Outro': ['orbit'],
}
plan = []
for s in sections:
    r = np.random.default_rng(seed * 7 + s['group'] * 131)
    patterns, shots = LOOKS.get(s['kind'], LOOKS['Verse'])
    if s['energy'] > 0.72 and s['kind'] != 'Chorus':
        patterns = patterns + ['fan', 'ballyhoo']
    # A shot every few bars, in an order of its own each time the part
    # comes back the same way.
    order = [str(x) for x in r.permutation(shots + EXTRA_SHOTS.get(s['kind'], []))]
    plan.append(dict(pattern=str(r.choice(patterns)), shot=order[0], shots=order,
                     flip=bool(r.random() < 0.5), side=float(r.choice([-1, 1]))))
print('plan', [(round(s['startSeconds'], 1), s['kind'], p['pattern'], p['shot']) for s, p in zip(sections, plan)], flush=True)


def aim(pattern, L, t, build):
    i, f = L['i'], L['f']
    bt = t / beat
    if build > 0:   # every beam to one point, rising toward the landing
        spread = (1 - build) * 10
        return Vector((0, 2, 1.5 + 12 * build)) + Vector(((f - 0.5) * spread, math.sin(bt * math.pi * (1 + 3 * build) + i) * spread * 0.3, 0))
    if pattern == 'still':
        return L['pos'] + Vector(((f - 0.5) * 14, -18, -L['pos'].z + 0.2 * wob(t, 0.3, i)))
    if pattern == 'sweep':
        return Vector((math.sin(bt * math.pi / 4 + f * 0.8) * 22, -6 + 4 * math.cos(bt * math.pi / 8), 0))
    if pattern == 'chase':
        down = math.exp(-((bt - f * 4) % 4) * 2.2)
        return L['pos'] + Vector(((f - 0.5) * 10, -20 + 12 * down, -L['pos'].z * (0.4 + 0.6 * down)))
    if pattern == 'cross':
        sign = 1 if i % 2 == 0 else -1
        sw = math.sin(bt * math.pi / 2) * 0.5 + 0.5
        return Vector((sign * (-16 + 32 * sw) * (0.5 + f), -10, 0))
    if pattern == 'fan':
        breathe = 0.7 + 0.3 * math.sin(bt * math.pi / 4)
        return L['pos'] + Vector(((f - 0.5) * 70 * breathe, -30, -L['pos'].z - 4))
    if pattern == 'ballyhoo':
        return Vector((math.sin(bt * math.pi / 2 + i * 1.7) * 24, -12 + math.sin(bt * math.pi + i) * 12, 0))
    # converge: on the wall's middle, swaying
    return Vector((math.sin(bt * math.pi / 2) * 3, WALL_Y - 12, WALL_Z + WALL_H * 0.4 - 6))


def light_color(L, t, p):
    c = chord_at(t)
    flip = (((c['root'] * 7) % 12) % 2 == 1) if c else False
    if p['flip']:
        flip = not flip
    return COL_A if (L['i'] % 2 == 0) != flip else COL_B


def shot(name, u, side):
    # (where the camera is, what it looks at, lens in mm); u runs 0..1 through the part
    hold = Vector((0, WALL_Y, WALL_Z + WALL_H * 0.45))
    if name == 'wide_dolly':
        return Vector((side * 3 * (1 - u), -44 + 12 * u, 2.25 + 0.9 * u)), hold + Vector((0, 0, 2)), 28
    if name == 'wide_push':
        return Vector((0, -40 + 10 * u, 2.7 - 0.4 * u)), hold, 22 + 6 * u
    if name == 'wide_pull':
        return Vector((0, -30 - 22 * u, 3.6 + 8 * u)), hold, 28
    if name == 'low_glide':
        return Vector((side * (10 - 14 * u), -7, 0.45)), hold + Vector((0, 0, 1)), 20
    if name == 'blade_track':
        x = side * (BLADE_X0 + 2)
        return Vector((x, -16 + 22 * u, 2.2)), Vector((x * 0.2, WALL_Y, 4.5)), 26
    if name == 'close_up':
        return Vector((side * (6 - 4 * u), -6 + 4 * u, 1.2)), Vector((0, WALL_Y, WALL_Z + WALL_H * 0.7)), 24
    if name == 'orbit':
        ang = side * (-0.6 + 1.2 * u)
        return Vector((math.sin(ang) * 44, WALL_Y - math.cos(ang) * 58, 4 + 3 * math.sin(u * math.pi))), hold, 24
    # crane: rising from behind the crowd
    return Vector((side * 5, -36 + 6 * u, 1.9 + 16 * smooth(u))), hold + Vector((0, 0, -2 + 3 * u)), 22


picks = (VIDEO or {}).get('picks') or []
cells = ATLAS['count'] if ATLAS else 0


def frame(t):
    F = int(round(t * FPS)) + 1
    sc.frame_set(F)
    e = energy(t)
    si, sec = section_at(t)
    p = plan[si]
    bp, bs, land = build_at(t)
    build = bp * bs if land is not None else 0.0
    sl = since_land(t)
    hit = math.exp(-sl / (beat * 0.9)) if sl < bar * 4 else 0.0
    after_land = sl < bar * 2
    blackout = land is not None and 0 < land - t < beat * 0.5
    ke = min(1.5, env(kicks, t, 0.12))
    se = min(1.5, env(snares, t, 0.16))
    he = min(1.5, env(hats, t, 0.05))
    strobe = in_strobe(t)
    strobe_on = strobe and int((t - anchor) / (beat / 2)) % 2 == 0
    climaxing = in_climax(t)
    big = sec['kind'] == 'Chorus' or climaxing or after_land
    pattern = 'fan' if (after_land and sl < bar) else p['pattern']
    if climaxing and pattern not in ('fan', 'ballyhoo'):
        pattern = 'ballyhoo'
    bt = t / beat
    cut = beat * (2 if e > 0.72 else 4)
    ci = math.floor((t - anchor) / cut)
    cut_start = anchor + ci * cut

    # lights
    for L in lights:
        target = aim(pattern, L, t, build)
        if L['floor']:
            target = Vector((target.x * 0.8, L['pos'].y + (target.y - L['pos'].y) * 0.35,
                             34 + 6 * math.sin(bt * math.pi / 4 + L['i'])))
        L['ob'].rotation_euler = (target - L['pos']).normalized().to_track_quat('-Z', 'Y').to_euler()
        col = WHITE if (after_land and sl < beat * 2) else light_color(L, t, p)
        level = 0.25 + 0.75 * e
        level *= 0.55 + 0.9 * (ke if L['i'] % 2 == 0 else se)
        level += 0.25 * he * (hash((L['i'], int(bt * 4))) % 3 == 0)
        if build > 0:
            level *= 0.5 + 1.2 * bp
        if strobe:
            level *= 1.4 if strobe_on else 0.05
        level += 2.5 * hit
        if blackout:
            level = 0.0
        L['ob'].data.energy = 4000 * level
        L['ob'].data.color = tuple(float(c) for c in col)
        L['lens']['beam'] = tuple(float(c) * min(40.0, 30 * level) for c in col)
        L['lens'].update_tag()

    # the wall: the cover opens the song, as a title; then the pictures play
    # all through, in full color in the big parts and toned in the rest
    u = (t - sec['startSeconds']) / max(1.0, sec['endSeconds'] - sec['startSeconds'])
    title = t < min(bar * 4, sections[0]['endSeconds'])
    show_picture = bool(VIDEO or ATLAS) and not title
    if w_tone is not None:
        w_tone.inputs[0].default_value = 0.0 if big else 0.85
    w_mix.inputs[0].default_value = 0.0 if show_picture else 1.0   # 0: the picture, 1: the cover
    if show_picture and VIDEO:
        w_pan.inputs['Scale'].default_value = (1, 1, 1)
        w_pan.inputs['Location'].default_value = (0, 0, 0)
    else:
        zoom = 1.0 - 0.18 * (u if not show_picture else (t - cut_start) / cut)
        w_pan.inputs['Scale'].default_value = (zoom, zoom, 1)
        w_pan.inputs['Location'].default_value = ((1 - zoom) / 2 + p['side'] * 0.03 * u, (1 - zoom) / 2, 0)
    if w_video:
        if VIDEO['synced'] or not picks:
            set_video(w_video, F, t + VIDEO['offset'])
        elif not big:
            # a picked moment drifting for two bars at a time
            r = np.random.default_rng(seed + 19 + math.floor((t - anchor) / (bar * 2)))
            set_video(w_video, F, picks[int(r.integers(len(picks)))] + ((t - anchor) % (bar * 2)) * 0.5)
        else:
            r = np.random.default_rng(seed + 17 + ci)
            set_video(w_video, F, picks[int(r.integers(len(picks)))] - 0.2 + (t - cut_start))
    if w_cell is not None and cells:
        show_cell(w_cell, int(np.random.default_rng(seed + 17 + ci).integers(cells)))
    gain = (0.95 + 0.5 * ke * e) * (0.35 if blackout else 1.0) + 1.2 * hit
    if strobe:
        gain *= 1.3 if strobe_on else 0.3
    w_emit.inputs['Strength'].default_value = gain

    # the blades: slices of the picture in the big parts, a chase of light in the rest
    if VIDEO:
        r = np.random.default_rng(seed + ci)
        if big and VIDEO['synced']:
            vt = t + VIDEO['offset']
        elif picks:
            vt = picks[int(r.integers(len(picks)))] - 0.2 + (t - cut_start)
        else:
            vt = t + VIDEO['offset']
        set_video(b_tex, F, vt)
    elif b_cell is not None and cells:
        show_cell(b_cell, int(np.random.default_rng(seed + 29 + ci).integers(cells)))
    has_picture = VIDEO is not None or ATLAS is not None
    for b in blades:
        ob = b['ob']
        if big or not has_picture:
            g = 1.2 + 0.8 * ke + 2.0 * hit
            ob['mix'] = (1.0 if has_picture else 0.0, g * (0.2 if blackout else 1.0), 0.0)
            if not has_picture:
                ob['wash'] = tuple(float(c) for c in (COL_A if b['side'] < 0 else COL_B))
        else:
            chase = math.exp(-((bt * 2 - b['i'] * 0.5) % NBL) * 1.5)
            ob['wash'] = tuple(float(c) for c in (COL_A if b['side'] < 0 else COL_B))
            ob['mix'] = (0.15, (0.25 + 2.2 * chase * (0.4 + he)) * (0.2 if blackout else 1.0) + 0.6 * se, 0.0)
        ob.update_tag()

    # the crowd: bounce on the beat, more hands as the song grows, a jump on the landing
    ph = beat_phase(t)
    amp = 0.025 + 0.09 * e + 0.32 * hit * (sl < bar)
    raised = 0.05 + 0.55 * max(0.0, e - 0.35) + 0.6 * build + (0.8 if after_land else 0) + (0.3 if big else 0)
    up = crowd_r < raised
    z = amp * crowd_amp * np.sin(np.pi * ((ph + crowd_off) % 1.0)) ** 2
    verts = np.where(up[:, None, None], CROWD_UP, CROWD_DOWN).copy()
    verts[:, :, 2] += z[:, None]
    crowd_me.vertices.foreach_set('co', verts.reshape(-1))
    crowd_me.update()

    # lasers
    lz_on = (after_land and sl < bar * 2) or climaxing or (strobe and strobe_on)
    for i, ob in enumerate(lasers):
        ob.hide_render = not lz_on
        if not lz_on:
            continue
        f = i / max(1, LZ - 1)
        az = (f - 0.5) * math.radians(95) + math.sin(bt * math.pi / 2) * math.radians(18)
        el = -0.10 + 0.06 * math.sin(bt * math.pi + f * 3)
        ob.rotation_euler = Vector((math.sin(az), -math.cos(az), el)).normalized().to_track_quat('Z', 'Y').to_euler()
        ob['laser'] = tuple(float(c) * 18.0 for c in (COL_A if i % 2 == 0 else COL_B))
        ob.update_tag()

    # the camera
    if build > 0:
        # one shot through a build, pushing in to the landing
        loc, look, lens_mm = shot('wide_push', smooth(bp), p['side'])
    else:
        span = bar * (2 if e > 0.72 else 4)
        k = max(0, math.floor((t - sec['startSeconds']) / span))
        name = p['shots'][k % len(p['shots'])]
        su = (t - sec['startSeconds'] - k * span) / span
        side = p['side'] if k % 2 == 0 else -p['side']
        loc, look, lens_mm = shot(name, smooth(min(1.0, max(0.0, su))), side)
    loc = loc + Vector((wob(t, 0.7) * 0.12, wob(t, 0.5, 2) * 0.1, wob(t, 0.9, 4) * 0.08)) * (0.5 + e)
    if hit > 0:
        loc += Vector((math.sin(t * 61) * 0.06, 0, math.sin(t * 47) * 0.05)) * hit
    cam.location = loc
    cam.rotation_euler = (look - loc).to_track_quat('-Z', 'Y').to_euler()
    cam.data.lens = lens_mm * (1 + 0.03 * ke * e + 0.12 * hit) * (1 - 0.1 * build)
    cam.data.dof.focus_distance = (look - loc).length

    # the air and the lens
    haze.inputs['Density'].default_value = HAZE * (0.8 + 0.6 * (1 - e) + 0.8 * build)
    sc.view_settings.exposure = 0.1 + 0.5 * hit - (1.5 if blackout else 0) + 0.15 * ke * e
    lensd.inputs['Dispersion'].default_value = 0.01 + 0.05 * hit + 0.015 * ke
    lensd.inputs['Distortion'].default_value = -0.015 - 0.05 * hit


def frame_path(n):
    return os.path.join(OUT, f'{n:06d}.jpg')


stills = job.get('stills')
if stills:
    for t in stills:
        frame(t)
        sc.render.filepath = os.path.join(OUT, f'still_{t:07.2f}.jpg')
        bpy.ops.render.render(write_still=True)
    sys.exit(0)

# Blender keeps every movie frame it decodes, about 1.4 MB a frame drawn:
# a whole song took 8.5 GB and was killed for it. Each frame frees them.
# Something else still grows about 2.8 MB a frame from a song's first
# landing on (not the lasers' visibility; not found yet), so past the
# limit this run stops with RESTART_CODE and the server starts another,
# which resumes: a restart about every ten minutes, at about 3 GB.
RESTART_CODE = 75
MAX_RSS = job.get('maxRssMegabytes', 3000) * 1024 * 1024


def rss():
    with open('/proc/self/statm') as f:
        return int(f.read().split()[1]) * os.sysconf('SC_PAGE_SIZE')


total = int(math.floor(DURATION * FPS))
start = 0
while start < total and os.path.exists(frame_path(start)):
    start += 1
start = max(0, start - 1)          # the last one may have been cut off
began = time.time()
for n in range(start, total):
    frame(n / FPS)
    sc.render.filepath = frame_path(n)
    bpy.ops.render.render(write_still=True)
    for im in MOVIES:
        im.buffers_free()
    if n % 30 == 0 or n == total - 1:
        done = n - start + 1
        print(f'FRAME {n + 1}/{total} {(time.time() - began) / done:.3f} {rss() >> 20}MB', flush=True)
    if n < total - 1 and rss() > MAX_RSS:
        print(f'RESTART at frame {n + 1}: {rss() >> 20} MB', flush=True)
        sys.exit(RESTART_CODE)
print('DONE', flush=True)
