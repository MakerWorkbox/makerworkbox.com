"""Run blender -b -t 6 -P src/home/render.py from desktop after launcher_meshes."""
import json
import math
from pathlib import Path
import bpy
from mathutils import Vector

bpy.ops.wm.read_factory_settings(use_empty=True)
scene = bpy.context.scene
scene.render.engine = 'CYCLES'
scene.cycles.samples = 12
scene.cycles.use_denoising = True
scene.render.film_transparent = True
scene.render.image_settings.file_format = 'WEBP'
scene.render.image_settings.color_mode = 'RGBA'
scene.render.image_settings.quality = 96
scene.view_settings.view_transform = 'AgX'
scene.view_settings.look = 'AgX - Medium High Contrast'
scene.world = bpy.data.worlds.new("Studio")
scene.world.color = (.42, .45, .5)
for pos, energy in [((-3,-4,6),950), ((3,4,5),850), ((5,-1,2),270)]:
    bpy.ops.object.light_add(type='AREA', location=pos)
    light = bpy.context.object
    light.data.energy = energy
    light.data.size = 4
    light.rotation_euler = (-light.location).to_track_quat('-Z','Y').to_euler()
bpy.ops.object.camera_add()
cam = scene.camera = bpy.context.object
cam.data.type = 'ORTHO'

def material(hexcode):
    m = bpy.data.materials.new(hexcode)
    m.diffuse_color = [float(v/255)**2.2 for v in bytes.fromhex(hexcode)] + [1]
    m.use_nodes = True
    shader = m.node_tree.nodes.get("Principled BSDF")
    shader.inputs["Base Color"].default_value = m.diffuse_color
    shader.inputs["Roughness"].default_value = .48
    return m

def sheet(plan):
    verts, tris, colors = [], [], []
    for item in plan['placements']:
        r = item['rect']
        off = len(verts)
        verts += [(r['x'] + i*r['w'],r['y'] + j*r['h'],k*18)
                  for k in (0,1) for i,j in [(0,0),(1,0),(1,1),(0,1)]]
        tris += [[off+i for i in face] for face in [(3,2,1,0),(4,5,6,7),(0,1,5,4),
                                                       (1,2,6,5),(2,3,7,6),(3,0,4,7)]]
        colors += [item['part'] % 4]*6
    return verts,tris,colors

for name, az, el, palette in [
    ('sbc',-54,30,['3879ac','83c2df','314c67','182b42']),
    ('hf',-61,38,['e49423']), ('bins',-61,36,['30879b']),
    ('case',-62,32,['258782','284858','e28c23']),
    ('labels',-104,57,['fff5df','432617']),
    ('planner',-69,50,['7352a7','48aaa1','5074a9','d39956','87b9c3']),
    ('plates',-61,33,['388964']), ('bracket',63,31,['429aba']),
    ('cuts',-88,75,['6497c5','a1c9dd','e3ad68','47868c'])]:
    data = json.loads(Path('target/launcher',name+'.json').read_text())
    vs,fs,colors = sheet(data) if name=='cuts' else data
    mesh = bpy.data.meshes.new(name)
    mesh.from_pydata(vs,[],fs)
    obj = bpy.data.objects.new(name,mesh)
    scene.collection.objects.link(obj)
    for color in palette:
        mesh.materials.append(material(color))
    keys = list(dict.fromkeys(colors))
    if name == 'labels':
        keys = [4294967295,858993663]
    if colors:
        mesh.polygons.foreach_set('material_index',[keys.index(v)%len(palette) for v in colors])
    factor = 2/max(obj.dimensions)
    obj.scale = (factor,)*3
    a,e = math.radians(az),math.radians(el)
    cam.location = Vector((math.cos(a)*math.cos(e),math.sin(a)*math.cos(e),math.sin(e)))*6
    cam.rotation_euler = (-cam.location).to_track_quat('-Z','Y').to_euler()
    rot = cam.rotation_euler.to_matrix()
    points = [rot.transposed() @ (v.co*factor) for v in mesh.vertices]
    lo,hi = (Vector(tuple(map(f,zip(*points)))) for f in (min,max))
    obj.location = -(rot @ ((lo+hi)/2))
    size = hi-lo
    scene.render.resolution_x = 640
    scene.render.resolution_y = round(640*size.y/size.x)
    cam.data.ortho_scale = max(size.x,size.y)*1.14
    scene.render.filepath = str(Path(__file__).with_name(name+'.webp').resolve())
    bpy.ops.render.render(write_still=True)
    bpy.data.objects.remove(obj,do_unlink=True)
