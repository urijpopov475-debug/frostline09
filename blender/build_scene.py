"""Frostline 09 / Winter crossing. Run from the repository with Blender 4.3.
All dimensions are in metres. Railhead = Z zero, forward = +X.
"""
import argparse
from math import sin, cos, pi, tau, radians, exp
from pathlib import Path
from random import Random
import sys

import bpy
from mathutils import Vector

ROOT = Path(__file__).resolve().parents[1]
parser = argparse.ArgumentParser()
parser.add_argument('--out', type=Path, default=ROOT/'blender')
parser.add_argument('--preview', type=int, nargs='*', default=[])
parser.add_argument('--width', type=int, default=960)
parser.add_argument('--samples', type=int, default=3)
parser.add_argument('--save', action='store_true')
args = parser.parse_args(sys.argv[sys.argv.index('--') + 1:] if '--' in sys.argv else [])
args.out.mkdir(parents=True, exist_ok=True)

bpy.ops.wm.read_factory_settings(use_empty=True)
s = bpy.context.scene
s.name = 'FROSTLINE 09  /  Winter crossing'
s.render.engine = 'CYCLES'
s.cycles.samples = 4
s.cycles.max_bounces = 0
s.cycles.transparent_max_bounces = 24
s.cycles.min_transparent_bounces = 24
s.cycles.use_adaptive_sampling = False
s.cycles.use_denoising = False
s.cycles.use_light_tree = False
s.render.use_persistent_data = True
s.render.resolution_x, s.render.resolution_y = 1280, 720
s.render.resolution_percentage = 100
s.render.image_settings.file_format = 'PNG'
s.render.image_settings.color_mode = 'RGB'
s.render.image_settings.compression = 18
s.render.fps = FPS = 24
s.frame_start, s.frame_end = 1, 192
s.render.filepath = '//frames/fl09_'
s.view_settings.view_transform = 'Standard'
s.view_settings.look = 'None'
s.world = bpy.data.worlds.new('Polar air')
s.world.use_nodes = True
s.world.cycles.sampling_method = 'NONE'
s.world.node_tree.nodes['Background'].inputs[0].default_value = (.24,.37,.54,1)
s.unit_settings.system = 'METRIC'
s.render.film_transparent = False
s.render.use_motion_blur = True
s.render.motion_blur_shutter = .27
rng = Random(909)
rnd = rng.uniform
V = Vector
T = s.frame_end
SPEED = 21.25
def train_x(frame):
    return -84 + SPEED * (frame-1)/FPS

def group(label):
    global layer
    layer = bpy.data.collections.new(label)
    s.collection.children.link(layer)
    return layer

def obj(name, data=None, parent=None, at=(0,0,0)):
    ob = bpy.data.objects.new(name,data)
    layer.objects.link(ob)
    ob.parent = parent
    ob.location = at
    if not data:
        ob.empty_display_type = 'PLAIN_AXES'
        ob.empty_display_size = .55
    return ob

def key(ob, frame, attr, val):
    setattr(ob, attr, val)
    ob.keyframe_insert(data_path=attr, frame=frame)

def linear(ob):
    for curve in ob.animation_data.action.fcurves:
        for pt in curve.keyframe_points:
            pt.interpolation = 'LINEAR'

def color(h):
    return tuple(((int(h[i:i+2],16)/255+.055)/1.055)**2.4 for i in (0,2,4))

def base(name, col):
    mat = bpy.data.materials.new(name)
    mat.diffuse_color = (*color(col),1)
    mat.use_nodes = True
    mat.cycles.emission_sampling = 'NONE'
    nodes = mat.node_tree.nodes
    nodes.clear()
    return mat,nodes,mat.node_tree.links.new,nodes.new('ShaderNodeOutputMaterial')

# Coloured skylight fill plus directional shadows. No environment map needed.
def paint(name, hexcode, fill=.47, direct=.68, glow=None):
    mat,n,link,out = base(name,hexcode)
    rgb = color(hexcode)
    sky = n.new('ShaderNodeEmission')
    sky.location = (-400,100)
    sky.inputs[0].default_value = (*[v*fill for v in rgb],1)
    if glow is not None:
        sky.inputs[0].default_value = (*rgb,1)
        sky.inputs[1].default_value = glow
        link(sky.outputs[0],out.inputs[0])
    else:
        sun = n.new('ShaderNodeBsdfDiffuse')
        sun.location = (-400,-80)
        sun.inputs[0].default_value = (*[v*direct for v in rgb],1)
        add = n.new('ShaderNodeAddShader')
        add.location = (-145,0)
        link(sky.outputs[0],add.inputs[0])
        link(sun.outputs[0],add.inputs[1])
        link(add.outputs[0],out.inputs[0])
    return mat

def ink(name,h,energy=1):
    return paint(name,h,glow=energy)

black = paint('01  /  Iron oxide','111C2A')
iron = paint('02  /  Underframe','243547')
rubber = paint('03  /  Rubber','09121C')
steel = paint('04  /  Cast steel','516477')
silver = paint('05  /  Machined rim','9BB2C1')
blue = paint('06  /  Baltic blue','224962')
navy = paint('07  /  Marine enamel','183449')
teal = paint('08  /  Petrol enamel','346076')
cream = paint('09  /  Ivory paint','FFE6AF',.85)
rust = paint('10  /  Oxide primer','8D4132')
red = paint('11  /  Signal orange','EB5726',.86)
ochre = paint('12  /  Marigold','FFAB39',.9)
brass = paint('13  /  Copper tubing','C5834C')
ice = paint('14  /  Blue ice','87B1CB')
snow = paint('15  /  First snow','BCD6EB',.72,.66)
frost = paint('16  /  Frost','D5EAF5',.75,.58)
snowshade = paint('17  /  Snowdrift','86ABCA',.72,.62)
glass = paint('18  /  Polar glass','386378')
window = ink('19  /  Tungsten','FFB462',1.45)
gold = ink('20  /  Compartment lamp','FFD88C',1.8)
dusk = ink('21  /  Sleeping car','BA6135',.84)
lamp = ink('22  /  Headlight','FFE3AD',4.7)
tail = ink('23  /  Marker','FF3D10',2.6)
wood = paint('Sleepers','574945')
rock = [paint('Slate / %02d'%i,h) for i,h in enumerate(['213244','2B4055','384F65','455D70','506D86','667E94'])]
pine = [paint('Spruce / %02d'%i,h,.68,.33) for i,h in enumerate(['122938','173548','24465A','335468'])]

class Mesh:
    """Batch related pieces, keeping separate selectable assemblies in Blender."""
    def __init__(self):
        self.verts, self.faces, self.ids, self.mats = [], [], [], {}
    def face(self,indices,material):
        self.faces.append(indices)
        self.ids.append(self.mats.setdefault(material,len(self.mats)))
    def poly(self,points,material):
        i = len(self.verts)
        self.verts.extend(points)
        self.face(tuple(range(i,len(self.verts))),material)
    def rings(self,loops,mat,top=None,caps=True):
        i = len(self.verts)
        m = len(loops[0])
        for loop in loops:
            self.verts.extend(loop)
        if caps:
            self.face(tuple(range(i+m-1,i-1,-1)),mat)
        for k in range(len(loops)-1):
            for j in range(m):
                a,b = i+j, i+(j+1)%m
                self.face((a,b,b+m,a+m),mat)
            i += m
        if caps:
            self.face(tuple(range(i,i+m)),top or mat)
    def box(self,p,d,mat,cap=None,cut=0):
        x,y,z=p
        a,b,c=(v/2 for v in d)
        t=min(cut,a*.95,b*.95)
        if t>0:
            pts=[(-a+t,-b),(a-t,-b),(a,-b+t),(a,b-t),(a-t,b),(-a+t,b),(-a,b-t),(-a,-b+t)]
        else:
            pts=[(-a,-b),(a,-b),(a,b),(-a,b)]
        self.rings([[(x+i,y+j,z+h) for i,j in pts] for h in (-c,c)], mat,cap)
    def beam(self,p,q,w,d,mat):
        p,q = V(p),V(q)
        axis=(q-p).normalized()
        u = axis.cross(V((0,1,0)) if abs(axis.y)<.96 else V((1,0,0))).normalized()
        v = axis.cross(u)
        self.rings([[pt+u*(a*w/2)+v*(b*d/2) for a,b in [(-1,-1),(1,-1),(1,1),(-1,1)]] for pt in (p,q)],mat)
    def tube(self,p,q,r,mat,n=10,r2=None):
        p,q=V(p),V(q)
        axis=(q-p).normalized()
        u=axis.cross(V((0,0,1)) if abs(axis.z)<.92 else V((0,1,0))).normalized()
        v=axis.cross(u)
        circle=[u*cos(i*tau/n)+v*sin(i*tau/n) for i in range(n)]
        self.rings([[pt+off*radius for off in circle] for pt,radius in [(p,r),(q,r if r2 is None else r2)]],mat)
    def xform(self,x1,x2,section,mat):
        self.rings([[(x,y,z) for y,z in section] for x in (x1,x2)],mat)
    def finish(self,name,parent=None,at=(0,0,0)):
        data = bpy.data.meshes.new(name)
        data.from_pydata(self.verts,[],self.faces)
        for m in self.mats: data.materials.append(m)
        data.polygons.foreach_set('material_index',self.ids)
        data.update()
        return obj(name,data,parent,at)

font = bpy.data.fonts.load(str(ROOT/'assets/fonts/IBMPlexSansCondensed-Bold.ttf'))
font.pack()
def sign(text,p,size,mat,parent=None,front=False):
    data=bpy.data.curves.new(text,type='FONT')
    data.font=font
    data.body=text
    data.size=size
    data.align_x='CENTER'
    data.align_y='CENTER'
    data.extrude=.003
    data.materials.append(mat)
    ob=obj(text,data,parent,p)
    ob.rotation_euler=(pi/2,0,pi/2 if front else 0)
    return ob

group('01  /  Express   •   76.5 km/h')
train=obj('Train 09  /  Drive')
key(train,1,'location',(train_x(1),0,0))
key(train,T+1,'location',(train_x(T+1),0,0))
# A still outside the playback range, away from the foreground bank.
key(train,T+2,'location',(train_x(114),0,0))
linear(train)
WHEEL=.56
def wheelset():
    m=Mesh()
    m.tube((0,-1.17,0),(0,1.17,0),.16,iron)
    for side in [-1,1]:
        for a,b,r,mat in [(.735,.80,.604,black),(.80,1.04,WHEEL,silver),(.92,1.08,.522,black),
                           (1.07,1.11,.435,steel),(1.105,1.12,.369,iron),(1.11,1.16,.173,brass),
                           (1.155,1.215,.117,black)]:
            m.tube((0,side*a,0),(0,side*b,0),r,mat,24)
        for k in range(8):
            t=k*tau/8
            a,b=cos(t),sin(t)
            m.beam((.18*a,side*1.128,.18*b),(.39*a,side*1.128,.39*b),.048,.05,steel)
            m.tube((a*.285,side*1.13,b*.285),(a*.285,side*1.145,b*.285),.037,black,6)
        m.box((0,side*1.128,.465),(.045,.025,.107),cream)
    return m

def undercarriage(root):
    m=Mesh()
    m.box((0,0,1.32),(11.85,3.41,.4),black)
    m.box((0,0,.87),(3.35,2.68,.71),iron,cut=.13)
    for j in range(8):
        m.box((-1.41+.4*j,-1.353,.9),(.06,.075,.61),steel)
    for x in [-3.79,3.79]:
        for dx in [-.98,.98]:
            axle=wheelset().finish('Wheelset  /  Ø1120',root,(x+dx,0,WHEEL))
            for k in (1,T):
                key(axle,k,'rotation_euler',(0,(train_x(k)-train_x(1))/WHEEL,0))
            linear(axle)
        for side in (-1,1):
            y=side*1.225
            m.box((x,y,1.045),(3.43,.17,.214),steel,cut=.08)
            m.box((x,y,.776),(2.62,.13,.14),iron)
            m.box((x,y,.566),(.81,.14,.153),black)
            for dx in (-.98,.98):
                m.box((x+dx,y,.618),(.397,.22,.416),black,cut=.03)
                m.tube((x+dx,y,.57),(x+dx,y+side*.16,.57),.14,steel,10)
                m.tube((x+dx,y+side*.16,.57),(x+dx,y+side*.19,.57),.079,brass,8)
            for j in (-.26,.26):
                for k in range(5):
                    m.box((x+j,y+side*.06,.692+.074*k),(.265,.16,.049),steel)
            m.beam((x-1.65,y,.99),(x-1.2,y,.57),.133,.15,iron)
            m.beam((x+1.65,y,.99),(x+1.2,y,.57),.133,.15,iron)
    for side in (-1,1):
        m.box((0,side*1.675,1.22),(11.72,.12,.19),steel,snowshade)
        m.box((0,side*1.735,1.391),(11.78,.061,.092),ochre)
        for k in range(25):
            m.box((-5.6+k*.465,side*1.748,1.215),(.073,.045,.068),silver)
        m.box((side*6.02,0,1.01),(.54,.55,.32),iron)
        for y in (-.65,.65): m.tube((side*5.84,y,1),(side*6.09,y,1),.16,black)
    m.finish('Bogie frames, springs and couplers',root)

def roof(root,loco):
    m=Mesh()
    m.xform(-5.8,5.81,[(-1.81,4.32),(1.81,4.32),(1.81,4.53),(1.46,4.84),(-1.46,4.84),(-1.81,4.53)],iron)
    m.xform(-5.83,5.86,[(-1.81,4.53),(-1.44,4.81),(1.44,4.81),(1.81,4.53),(1.84,4.64),(1.51,4.94),(.9,5.0),(-1.12,4.99),(-1.53,4.94),(-1.84,4.64)],snow)
    for side in (-1,1):
        m.box((0,side*1.816,4.4),(11.76,.08,.092),brass)
        for k in range(45):
            x=rnd(-5.74,5.74)
            length=rnd(.025,.24)
            m.tube((x,side*1.821,4.59),(x,side*1.828,4.59-length),rnd(.02,.064),ice,5,.007)
    for x in (-4.32,-2.48,-.7):
        m.box((x,0,5.007),(1.18,1.57,.146),steel,cut=.08)
        for i in range(7):
            m.box((x-.48+i*.156,0,5.101),(.088,1.309,.09),iron if loco else snow)
        m.box((x-.566,0,5.12),(.112,1.58,.086),snow)
    if loco:
        m.tube((1.5,0,4.92),(1.5,0,5.64),.384,black,16,.307)
        m.tube((1.5,0,5.39),(1.5,0,5.525),.339,brass,16)
        m.tube((1.5,0,5.59),(1.5,0,5.73),.382,iron,16)
        for side in (-1,1):
            y=side*.58
            m.tube((3.1,y,5.19),(4.0,y,5.19),.066,brass,10,.183)
            m.tube((3.98,y,5.19),(4.04,y,5.19),.19,black,10)
            m.tube((3.28,y,4.96),(3.28,y,5.19),.064,steel)
    m.finish('Roof  /  vents, snow and icicles',root)

def lights(m,x,y,z,r):
    for a,b,rad,mat in [(0,.095,r*1.38,black),(.095,.139,r*1.18,brass),(.139,.179,r,lamp)]:
        m.tube((x+a,y,z),(x+b,y,z),rad,mat,20)

def side_window(m,x,y,z,w,h,lit):
    d=1 if y>0 else -1
    m.box((x,y,z),(w+.16,.087,h+.16),black,cut=.03)
    m.box((x,y+.05*d,z),(w,.044,h),lit)
    m.box((x,y+.09*d,z+.078),(w,.058,.055),iron)
    m.box((x,y+.09*d,z),(.049,.06,h),iron)
    m.box((x,y+.11*d,z+h/2+.074),(w+.24,.22,.055),frost)
    m.box((x,y+.082*d,z-h/2-.07),(w+.19,.133,.074),brass)
    if lit==window:
        m.box((x-w*.398,y+.08*d,z),(.11*w,.034,h),dusk)
        m.box((x+w*.42,y+.08*d,z),(.09*w,.034,h),dusk)

def locomotive(root):
    m=Mesh()
    # Forward sloping cab with inset split windscreens.
    m.box((5.71,0,2.12),(.57,3.4,1.29),teal,cut=.21)
    m.box((5.78,0,2.744),(.67,3.51,.096),snow,cut=.214)
    m.box((5.798,0,3.46),(.17,2.967,1.356),black)
    for side in (-1,1):
        y=side*.744
        m.box((5.899,y,3.542),(.068,1.302,1.049),window)
        m.box((5.95,y,3.793),(.04,1.31,.069),iron)
        m.box((5.958,y,3.137),(.05,1.298,.166),dusk)
        m.beam((6,y-.45,3.038),(6,y+.28,3.41),.042,.044,black)
        m.beam((5.981,y+.05,3.372),(6.008,y+.5,3.576),.038,.035,iron)
        m.box((5.88,side*1.459,3.469),(.112,.123,1.478),teal)
        m.box((5.93,y,4.119),(.507,1.419,.12),navy,snow)
        lights(m,5.99,side*1.212,2.039,.194)
        lights(m,5.986,side*1.24,2.46,.07)
        m.box((6.023,side*.87,1.608),(.09,1.425,.132),ochre)
        for h in (1.75,2.013,2.28):
            m.box((6.032,side*.775,h),(.065,.5,.06),navy)
        for x in (-1.4,1.8,5.39):
            m.tube((x,side*1.859,1.41),(x,side*1.859,2.36),.043,cream,8)
        for z in (2.36,1.82):
            m.tube((-1.4,side*1.859,z),(5.39,side*1.859,z),.039,cream,8)
        for k in range(4):
            m.box((2.44,side*1.69,.48+.236*k),(.92,.346,.085),steel,snow)
        for x in (2.06,2.82):
            m.box((x,side*1.807,.922),(.075,.074,.951),iron)
            m.box((x,side*1.814,2.824),(.045,.055,1.818),ochre)
        m.box((2.452,side*1.754,2.88),(.978,.087,2.771),teal)
        side_window(m,2.452,side*1.836,3.62,.58,.747,glass)
        side_window(m,4.189,side*1.731,3.52,1.847,1.037,window)
        for k in range(2):
            x=-4.208+k*1.969
            m.box((x,side*1.747,3.186),(1.775,.085,1.745),black)
            for i in range(12):
                m.box((x,side*1.806,2.451+i*.133),(1.661,.115,.049),steel)
        for i in range(3):
            x=-5.16+i*.451
            m.poly([(x,side*1.767,1.512),(x+.276,side*1.767,1.512),(x+.649,side*1.767,2.093),(x+.38,side*1.767,2.093)],red)
        m.box((.282,side*1.743,3.138),(3.008,.105,1.981),navy)
    sign('09',(.25,-1.83,3.325),1.851,cream,root)
    sign('F R O S T L I N E',(.26,-1.831,2.498),.356,ochre,root)
    m.box((5.85,0,4.307),(.44,3.315,.303),navy,snow,cut=.095)
    lights(m,6.042,0,4.347,.302)
    m.box((6.036,0,2.103),(.138,.963,.814),ochre,cut=.04)
    m.box((6.108,0,2.103),(.026,.884,.736),navy)
    sign('09',(6.134,0,2.103),.991,cream,root,True)
    m.box((5.984,0,1.432),(.48,3.814,.281),red,snow)
    for y in (-.984,.984):
        m.tube((6.109,y,1.434),(6.44,y,1.434),.193,black,12)
        m.tube((6.386,y,1.434),(6.493,y,1.434),.26,steel,12)
    m.finish('Cab  /  glazing, rails, horn and lights',root)
    m=Mesh()
    for side in (-1,1):
        def wedge(u,v,gap=0):
            return (7.298-u*.97-v*.588+gap,side*(2.087*u-.134*v*u),.125+v*1.116)
        def stripe(u1,u2,v1,v2,c,gap=.0):
            m.poly([wedge(u1,v1,gap),wedge(u2,v1,gap),wedge(u2,v2,gap),wedge(u1,v2,gap)],c)
        stripe(0,1,0,1,rust)
        stripe(0,1,.081,.94,red,.027)
        for i in range(5):
            u=.043+.19*i
            m.poly([wedge(u,.176,.051),wedge(u+.094,.176,.051),wedge(u+.177,.85,.051),wedge(u+.085,.85,.051)],black)
        stripe(0,1,.911,1,snow,.068)
        stripe(0,1,0,.112,steel,.073)
        for i in range(16):
            m.box(wedge(.025+i*.062,.065,.082),(.043,.051,.051),silver)
        m.beam(wedge(0,0,.062),wedge(0,1,.062),.115,.082,silver)
        m.poly([wedge(1,0),wedge(1,1),(5.04,1.868*side,1.244)],black)
    m.finish('V plough  /  replaceable cutting edges',root)

for idx,label in enumerate(('NORTH 09','BOILER','COACH','FREIGHT')):
    group('0%d  /  %s'%(idx+2,label))
    basecar=obj(label+'   •   bogies',parent=train,at=(-12.214*idx,0,0))
    root=obj(label+'   •   suspension',parent=basecar)
    for k in range(1,T+6,5):
        a=(k-idx*13)*.17
        key(root,k,'location',(0,0,.017*sin(a)+.009*sin(a*1.46)))
        key(root,k,'rotation_euler',(.0043*cos(a*.8),.00155*sin(a*.6),0))
    undercarriage(basecar)
    roof(root,idx==0)
    m=Mesh()
    body=[blue,iron,navy,iron][idx]
    m.box((0,0,2.94),(11.529,3.419,2.908),body,cut=.224)
    for side in (-1,1):
        for j in range(12):
            x=-5.405+j*.978
            m.box((x,side*1.719,1.835),(.942,.057,.574),navy if idx!=1 else black)
        m.box((0,side*1.752,2.145),(11.313,.074,.083),ochre if idx!=1 else brass)
        m.box((0,side*1.73,4.236),(11.34,.082,.108),steel)
        for x in (-5.492,5.492):
            m.box((x,side*1.728,2.936),(.16,.099,2.841),steel)
            m.box((x,side*1.783,3.961),(.22,.081,.282),ochre)
        if idx==1:
            for k in range(15):
                x=1.583+k*.229
                m.box((x,side*1.75,3.145),(.172,.158,1.766),brass if k%3==0 else steel)
                m.box((x,side*1.84,3.134),(.089,.052,1.507),dusk)
            for z in (2.476,2.708,3.78):
                m.tube((-5.428,side*1.891,z),(-1.225,side*1.891,z),.076,brass,10)
            for rad,dy,c in ((1.02,.15,steel),(.91,.187,black),(.776,.215,brass),(.636,.249,iron),(.417,.269,gold)):
                m.tube((-.179,side*1.716,3.096),(-.179,side*(1.74+dy),3.096),rad,c,20)
            for k in range(8):
                m.beam((-.179,side*2.044,3.096),(-.179+cos(k*pi/4)*.74,side*2.044,3.096+sin(k*pi/4)*.74),.071,.06,black)
        if idx==2:
            for k in range(7):
                side_window(m,-4.539+k*1.519,side*1.754,3.218,1.202,1.282,[window,gold,dusk,window,window,gold,window][k])
        if idx==3:
            m.box((0,side*1.77,2.94),(7.015,.145,2.734),navy)
            for x in [-5,-4.446,-3.97,3.97,4.446,5]:
                m.box((x,side*1.76,2.91),(.135,.095,2.775),steel)
            for x in (-3.36,3.36):
                m.beam((x,side*1.874,1.678),(-x,side*1.874,4.196),.169,.122,steel)
                m.box((x,side*1.891,2.94),(.185,.084,2.663),steel)
            m.box((0,side*1.974,2.927),(.77,.105,.69),ochre)
            m.tube((-5.792,.989*side,2.272),(-5.915,.989*side,2.272),.129,tail,12)
    m.finish('Armoured panels  /  '+label,root)
    if idx==0: locomotive(root)

group('06  /  The viaduct')
girder = paint('Bridge  /  bottom chord','273E50')
lead = paint('Bridge  /  weathered beams','456077')
oxide = paint('Bridge  /  red lead','893F2D')
sand = paint('Bridge  /  granite','596F80')
concrete = paint('Bridge  /  recessed concrete','354858')
for start in range(-192,192,32):
    m=Mesh()
    for i in range(40):
        x=start+i*.8+.4
        m.box((x,0,-.28),(.315,3.66,.232),wood,snowshade)
        for y in (-.83,.83):
            m.box((x,y,-.155),(.3,.371,.065),steel)
    for y in (-.83,.83):
        m.box((start+16,y,-.078),(32,.109,.138),iron)
        m.box((start+16,y,-.015),(32,.155,.045),silver)
    if -96<=start<96:
        m.box((start+16,0,-.609),(32,4.098,.413),black)
        for side in [-1,1]:
            y=side*2.057
            m.box((start+16,y,-.665),(31.97,.312,.678),girder)
            m.box((start+16,y,-.314),(32,.416,.142),steel,snow)
            m.box((start+16,y,-.229),(32,.442,.091),snow)
            m.box((start+16,y,-.989),(32,.414,.117),oxide)
            m.box((start+16,y,-4.376),(32,.529,.294),girder,lead)
            m.box((start+16,y,-4.546),(32,.596,.129),oxide)
            for j in range(9):
                x=start+j*4
                m.box((x,y,-2.628),(.284,.294,3.399),girder)
                m.box((x,y,-.644),(.481,.447,.768),lead)
                m.box((x,y,-4.32),(.724,.601,.706),lead,ice)
                for z in (-4.166,-4.484,-.517,-.82):
                    for dx in (-.117,.117):
                        m.box((x+dx,y+side*(.31 if z<-3 else .24),z),(.073,.061,.086),silver)
                if j<8:
                    m.beam((x,y,-4.373),(x+4,y,-.884),.26,.297,oxide)
                    m.beam((x,y,-.884),(x+4,y,-4.373),.222,.255,lead)
                    m.box((x+2,y,-2.608),(.52,.384,.456),oxide)
                    m.box((x+2,y+side*.196,-2.609),(.122,.079,.122),steel)
                    m.beam((x,y,-4.374),(x+4,0,-.742),.176,.147,iron)
                    m.box((x,0,-4.383),(.218,4.01,.19),black)
                if side>0:
                    m.box((x,y,.268),(.078,.083,1.15),iron)
                if side<0 and j<8:
                    for _ in range(11):
                        p=(x+rnd(.05,3.975),y-.209,-.26)
                        m.tube(p,(p[0],p[1],p[2]-rnd(.1,.605)),rnd(.02,.084),ice,5,.007)
            if side>0: m.box((start+16,y,.828),(32,.124,.124),steel,snow)
    else:
        m.box((start+16,0,-1.373),(32,5.255,2.02),rock[1],snowshade)
        for side in [-1,1]:
            m.box((start+16,side*1.965,-.29),(32,1.33,.24),snowshade,snow)
    m.finish('Track  /  km %+.3f'%(start/1000))

for x in range(-96,97,32):
    m=Mesh()
    m.rings([[(x+u*a,v*b,z) for u,v in [(-1,-.78),(-.65,-1),(.65,-1),(1,-.78),(1,.78),(.65,1),(-.65,1),(-1,.78)]]
             for z,a,b in [(-34,4.1,5.7),(-12,2.557,4.2)]],concrete)
    for z in (-26,-20,-14,-12):
        w=2.557-(z+12)*.071
        m.box((x,0,z),(w*2+.273,2*w+3.51,.411),sand,snowshade,cut=.5)
    for side in [-1,1]:
        y=side*2.02
        m.box((x,y,-8.293),(1.554,1.178,7.559),girder)
        for d in [-1,1]:
            m.beam((x,y,-11.766),(x+d*6.8,y,-4.655),.628,.657,oxide)
            m.beam((x+d*.69,y,-8.191),(x+d*4.021,y,-4.619),.333,.42,lead)
        m.box((x,y,-4.915),(3.68,1.308,.534),steel)
        for z in (-11,-8,-5.51):
            m.box((x,y,z),(1.884,1.382,.209),lead)
        m.beam((x,-y,-11.905),(x,y,-4.681),.329,.288,steel)
    m.box((x,0,-12.072),(5.441,8.782,.67),rock[4],snow,cut=.42)
    m.finish('Pier  /  %+.0f m'%x)

group('07  /  Winter sky')
# Continuous vertex-coloured gradients avoid texture dependencies in the blend.
def tint_mesh(name, verts, faces, colors):
    mesh=bpy.data.meshes.new(name)
    mesh.from_pydata(verts,[],faces)
    attr=mesh.color_attributes.new(name='Sky',type='FLOAT_COLOR',domain='POINT')
    attr.data.foreach_set('color',[c for rgb in colors for c in (*rgb,1)])
    mat,n,link,out=base(name,'7493B2')
    rgb=n.new('ShaderNodeVertexColor')
    rgb.layer_name='Sky'
    rgb.location=(-470,0)
    light=n.new('ShaderNodeEmission')
    light.location=(-210,0)
    link(rgb.outputs[0],light.inputs[0])
    link(light.outputs[0],out.inputs[0])
    mesh.materials.append(mat)
    sky=obj(name,mesh)
    sky.visible_shadow=False
    return sky

def blend(a,b,f):
    return tuple(x+(y-x)*f for x,y in zip(a,b))

def ramp(values,x):
    for (a,ca),(b,cb) in zip(values,values[1:]):
        if x<=b: return blend(color(ca),color(cb),max(0,(x-a)/(b-a)))
    return color(values[-1][1])

sky_colors=[(-.12,'7596B5'),(.008,'F8B792'),(.082,'FDB78F'),(.115,'D49084'),
            (.145,'987E90'),(.205,'526384'),(.295,'293F66'),(.46,'102039'),(1,'091420')]
verts,faces,colors=[],[],[]
sky_steps=184
for h in range(60):
    z=-.145+h*.012
    for j in range(sky_steps):
        a=tau*j/sky_steps
        x,y=cos(a),sin(a)
        verts.append((900*x,900*y,900*z))
        rgb=ramp(sky_colors,z+.016*sin(3*a+.44))
        t=exp(-((x+.52)**2+(y-.85)**2)*8)
        rgb=blend(tuple(c*k for c,k in zip(rgb,(.48,.79,1.1))),rgb,t)
        colors.append(rgb)
        if h:
            l=j+(h-1)*sky_steps
            r=(j+1)%sky_steps+(h-1)*sky_steps
            faces.append((l,r,r+sky_steps,l+sky_steps))
tint_mesh('Dusk  /  zenith gradient',verts,faces,colors)
disc=ink('Sun disc','FFF3D4',2.8)
sunset=V((-347,601,75))
m=Mesh()
m.tube(sunset,sunset+sunset.normalized(),12.17,disc,72)
m.finish('The last sun').visible_shadow=False
cloudm=[ink('High cloud / '+str(i),h) for i,h in enumerate(['8E768C','716A86','BA8D91','E89B84','FFCE97','A98492'])]
m=Mesh()
for i in range(55):
    a=rnd(.57,3.36)
    z=rnd(54,127)
    w=rnd(12,72)
    n=V((cos(a),sin(a),0))
    v=V((-sin(a),cos(a),0))
    center=n*592+V((0,0,z))
    col=cloudm[1 if z>107 else 0 if z>90 else 5 if z>82 else 2 if z>70 else 3]
    for k in range(rng.randint(2,6)):
        c=center+v*rnd(-w*.51,w*.51)+V((0,0,rnd(-2.4,2.4)))
        b=w*rnd(.35,.94)
        t=rnd(.25,1.85)
        m.poly([c-v*b,c-v*b*.37+V((0,0,t)),c+v*b,c+v*b*.063-V((0,0,t*.44))],col)
m.finish('Distant cirrus').visible_shadow=False

# Jagged radial ranges, with a separate light and snowline on each ridge.
group('08  /  Ice fields and mountains')
for band,(r,base_h,scale,tints) in enumerate([
    (484,13,61,['6F7691','78849F','9598AB','BAAAA8','EBBAA6','FED0AC','A2ADC0']),
    (312,6,39,['435876','506581','667A96','8596AC','AEB9CA','F1BEA8','8E9FB6']),
    (198,1.5,18,['2B435F','385372','465F7A','557491','8BA6BE','CCBFBA','6B869C'])]):
    palette=[ink('Alpine range %d / %s'%(band,t),t) for t in tints]
    m=Mesh()
    rows=[]
    count=296
    segments=10
    ridges=[rnd(.18,1) for _ in range(43)]
    for j in range(count+1):
        a=.03+j*3.63/count
        x=j/8.
        profile=ridges[int(x)]*(1-x%1)+ridges[int(x)+1]*(x%1)
        peak=base_h+scale*(profile*(.89+.14*sin(31*a+band))+.095*sin(64*a)+rnd(-.055,.055))
        if 1.885<a<2.231:
            peak *= .55+.45*min(1,abs(a-2.065)*5.8)
        depth=rnd(-.048,.045)
        line=[]
        for k in range(segments+1):
            f=k/segments
            ang=a+(.009*sin(9*a+band)+rnd(-.003,.003))*(1-f)
            radius=r*(.78+.22*f+depth+rnd(-.009,.009))
            h=(peak+22)*f-22
            line.append((radius*cos(ang),radius*sin(ang),h))
        rows.append(line)
    for j in range(count):
        for k in range(segments):
            a,b=rows[j][k:k+2]
            c,d=rows[j+1][k:k+2]
            for tri in [(a,c,b),(b,c,d)]:
                n=(V(tri[1])-V(tri[0])).cross(V(tri[2])-V(tri[0])).normalized()
                z=sum(pt[2] for pt in tri)/3
                light=n.x*.81+n.y*.26
                snowcap=(z>base_h+scale*(.38+rnd(-.17,.1)) and abs(n.z)>.38) or k>=9 and z>base_h+scale*.69
                if snowcap: idx=5 if light>.42 else 4 if light>.01 else 6
                elif z<-.75: idx=2
                else: idx=3 if light>.51 else 2 if light>.04 else 1 if light>-.34 else 0
                m.poly(tri,palette[idx])
    m.finish('Granite  /  range %02d'%band).visible_shadow=False

# The background forest fades into the low cloud in stepped layers.
for j,(radius,fg,bg) in enumerate([(153,'5B738A','71899E'),(119,'3D5C74','526E88'),(88,'26445F','3C576D')]):
    shades=[ink('Pine haze / '+h,h) for h in [fg,bg]]
    m=Mesh()
    for i in range(354):
        a=.34+i*.0078
        c=V((radius*cos(a),radius*sin(a),-4.9+j*.65))
        v=V((-sin(a),cos(a),0))
        h=7.2+sin(7*a+j)*2+sin(11*a+1.5*j)*1.8+sin(27*a)*.6
        if 1.45<a<1.95: h-=3
        m.poly([c-v,c+v,c+v+V((0,0,h)),c-v+V((0,0,h))],shades[1])
        for _ in range(3):
            q=c+v*rnd(-.61,.61)+V((0,0,h-.68))
            w=rnd(.23,1.17)
            m.poly([q-(c.normalized()*.65)-v*w,q-(c.normalized()*.65)+v*w,q-(c.normalized()*.65)+V((0,0,w*rnd(2.7,5)))],shades[i%2])
    m.finish('Tree line  /  haze %d'%j).visible_shadow=False

group('09  /  Ravine, river and ice')
river=[paint('Glacial river / '+h,h,.75,.33) for h in ['21485D','306078','487C91','51849B','6096AD']]
m=Mesh()
m.box((0,0,-29.5),(273,297,1),river[0])
for i in range(370):
    x,y=rnd(-86,88),rnd(-90,69)
    r=rnd(.33,4.91)
    if abs(x)>69 or rng.random()<.18:
        m.tube((x,y,-29.25),(x,y,-28.78+rnd(-.2,.17)),r,ice,7,r*.91)
        m.tube((x,y,-28.99),(x,y,-28.57+rnd(-.15,.12)),r*.82,snowshade,7,r*.73)
    else:
        m.poly([(x-r,y,-28.97),(x,y+r*.6,-28.97),(x+r*.7,y+3*r,-28.97),(x,y+3*r,-28.97)],rng.choice(river))
m.finish('River  /  open leads through the ice')

def forest(m,x,y,z,h,far=False):
    r=h*rnd(.158,.249)
    m.tube((x,y,z-.2),(x,y,z+h*.69),h*.035,wood,6,h*.016)
    mat=rng.choice(pine[1:] if far else pine[:3])
    for k in range(4):
        rad=r*(1-k*.185)
        a=k*.19+.088
        b=a+.32 if k!=3 else 1
        n=6 if far else 8
        phase=rnd(0,tau)
        low,high=[],[]
        for j in range(n):
            t=tau*j/n+phase
            c,sn=cos(t),sin(t)
            rr=rad*rnd(.79,1.11)
            u=rnd(-.031,.023)
            low.append((x+c*rr,y+sn*rr,z+h*(a+u)))
            high.append((x+c*rr*.847,y+sn*rr*.847,z+h*(a+u+.068)))
        tip=(x,y,z+h*b)
        m.rings([low,[(x+(p[0]-x)*.04,y+(p[1]-y)*.04,tip[2]-.052*h) for p in low]],mat)
        if not far or k>1:
            for j in range(n):
                m.poly([high[j-1],high[j],tip],snowshade if j%4 in (1,2) else ice)

def shore(y,side):
    return 94.6+min(8,abs(y)*.27)*sin(y*.148+side*1.23)+2*sin(y*.47)-max(y-9,0)*.76

def land(x,y):
    return -.394+max(0,min(1,(abs(y)-3)*.136))*(.901*sin(x*.18+y*.142)+.701*cos(y*.43)+.096*max(0,y-9))

for side in (-1,1):
    m=Mesh()
    for j in range(63):
        y=-106+3.25*j
        x=shore(y,side)*side
        h=land(x,y)
        for k in range(3):
            top=h-(2-k)*rnd(4.6,9)
            cx=x+side*((k-2)*3.301+rnd(-.8,.73))
            cy=y+rnd(-.35,.35)
            rad=rnd(2.95,4.26)
            mat=rng.choice(rock[:5])
            loops=[]
            for height,offset,factor in [(-31,-1.5,1.24),(top-1.081,0,1),(top+.023,.052,.82)]:
                loops.append([(cx+side*offset+rad*factor*cos(i*tau/7),cy+rad*factor*sin(i*tau/7),height) for i in range(7)])
            m.rings(loops,mat,snowshade)
            m.tube((cx,cy,top),(cx,cy,top+.21),rad*.816,snow,7,rad*.742)
        for u in range(16):
            a,b=3.2*u-1.72,3.2*(u+1)-1.72
            pts=[]
            for yy,d in ((y,a),(y,b),(y+3.25,b),(y+3.25,a)):
                xx=side*(shore(yy,side)+d)
                pts.append((xx,yy,land(xx,yy)))
            for tri in [(0,1,2),(0,2,3)]:
                ps=[pts[i] for i in tri]
                m.poly(ps if side>0 else ps[::-1],snow)
        for q in range(2):
            d=rnd(.9,3.7)
            xx=x-side*rnd(3,14)
            m.tube((xx,y,-29.31),(xx,y,-28+rnd(.18,2.11)),d,rng.choice(rock),6,d*.66)
    m.finish('Escarpment  /  '+('West' if side<0 else 'East'))
    m=Mesh()
    for j in range(183):
        y=rnd(-34,87)
        x=(shore(y,side)+rnd(3,46))*side
        if abs(y)<6 or (side<0 and y<0 and x>-123): continue
        if side>0 and y<0 and x<111: continue
        if abs(x+107)<10 and abs(y-11)<9: continue
        forest(m,x,y,land(x,y)-.3,rnd(3.1,12.2),abs(y)>56)
    m.finish('Scree and spruce  /  bank %d'%side)

m=Mesh()
for i in range(84):
    x=-124+i*3
    h=land(x,65)+rnd(-3,2.5)
    m.tube((x,67,-31),(x,67,h),7.12,rng.choice(rock),8,4.6)
    m.tube((x,67,h-.3),(x,67,h+.251),4.76,snowshade,8,4.38)
    for j in range(2): forest(m,x+rnd(-1,1),67+rnd(-1,2),h,rnd(2.25,7),True)
m.finish('Bend in the river')

group('10  /  Snow in crosswind')
m=Mesh()
flakes=[ink('Snow crystal / '+str(i),h) for i,h in enumerate(['B9D1EC','E3F2FF','FFFBED'])]
for i in range(8800):
    x,y,z=rnd(-115,128),rnd(-52,45),rnd(-18,43)
    r=rnd(.010,.037)
    if y< -10: r*=.57
    m.poly([(x-r,y,z-r),(x+r,y+.54*r,z-.36*r),(x+r*.8,y,z+2.48*r)],rng.choice(flakes))
drift=m.finish('Light snowfall')
drift.visible_shadow=False
key(drift,1,'location',(0,0,0))
key(drift,T,'location',(-11.6,2,-15.2))
linear(drift)

group('11  /  Exhaust in cold air')
# A continuous feathered edge, even at low sample counts. The two surfaces of
# each wisp both transmit light. Object alpha controls dissipation over time.
steam,n,link,out=base('Steam / backlit','9198AD')
facing=n.new('ShaderNodeLayerWeight')
facing.location=(-1050,130)
info=n.new('ShaderNodeObjectInfo')
info.location=(-1050,-125)
fade=n.new('ShaderNodeMath')
fade.location=(-825,130)
fade.operation='SUBTRACT'
fade.inputs[0].default_value=1
link(facing.outputs['Facing'],fade.inputs[1])
density=n.new('ShaderNodeMath')
density.location=(-620,0)
density.operation='MULTIPLY'
link(info.outputs['Alpha'],density.inputs[0])
link(fade.outputs[0],density.inputs[1])
transmission=n.new('ShaderNodeMath')
transmission.location=(-440,190)
transmission.operation='SUBTRACT'
transmission.inputs[0].default_value=1
link(density.outputs[0],transmission.inputs[1])
clear=n.new('ShaderNodeBsdfTransparent')
clear.location=(-260,195)
link(transmission.outputs[0],clear.inputs[0])
lit=n.new('ShaderNodeEmission')
lit.location=(-260,-35)
link(info.outputs['Color'],lit.inputs[0])
link(density.outputs[0],lit.inputs[1])
add=n.new('ShaderNodeAddShader')
add.location=(-45,50)
link(clear.outputs[0],add.inputs[0])
link(lit.outputs[0],add.inputs[1])
out.location=(170,45)
link(add.outputs[0],out.inputs[0])
lifetime=48
for i in range(24):
    m=Mesh()
    loops=[]
    for j in range(9):
        a=-1.46+j*2.92/8
        loop=[]
        for k in range(14):
            b=k*tau/14
            r=cos(a)*rnd(.865,1.12)
            loop.append((cos(b)*r,sin(b)*r,sin(a)))
        loops.append(loop)
    m.rings(loops,steam)
    puff=m.finish('Exhaust / %02d'%i,train)
    puff.visible_shadow=False
    for p in puff.data.polygons: p.use_smooth=True
    rise=rnd(1.75,2.52)
    wind=rnd(.125,.86)
    for start in range(1+2*i-lifetime,T+1,lifetime):
        for age in [0,1,3,6,10,15,21,28,36,43,47]:
            f=start+age
            t=age/FPS
            r=.249+.952*t**.71
            key(puff,f,'location',(1.5-18.7*t*(1-exp(-4.2*t)),wind*t,5.73+rise*t**.72))
            key(puff,f,'scale',(r*(1+1.44*(1-exp(-7*t))),r,r*.89))
            cold=V(color('515A70')).lerp(V(color('D3CED6')),min(1,t))
            key(puff,f,'color',(*cold,min(1,age)*.435*(1-age/47)**1.79))
    linear(puff)

s.use_nodes=True
comp=s.node_tree
comp.nodes.clear()
passes=comp.nodes.new('CompositorNodeRLayers')
glare=comp.nodes.new('CompositorNodeGlare')
glare.glare_type='FOG_GLOW'
glare.quality='HIGH'
glare.threshold=1.42
glare.size=7
glare.mix=-.57
composite=comp.nodes.new('CompositorNodeComposite')
passes.location=(-380,0)
composite.location=(260,0)
comp.links.new(passes.outputs['Image'],glare.inputs['Image'])
comp.links.new(glare.outputs['Image'],composite.inputs['Image'])

group('12  /  Polar light and cameras')
sun=bpy.data.lights.new('Amber rim','SUN')
sun.energy=3.1
sun.color=(1,.718,.48)
sun.angle=.011
sunobj=obj('Sun  /  late light',sun,at=(0,0,32))
sunobj.rotation_euler=V((-.676,.64,-.49)).to_track_quat('-Z','Y').to_euler()

def camera(name,start,end,a,b,look_a,look_b,mm):
    d=bpy.data.cameras.new(name)
    d.lens=mm
    d.clip_end=1600
    d.display_size=2
    cam=obj(name,d)
    for k,offset,target in [(start,a,look_a),(end,b,look_b)]:
        center=V((train_x(k),0,0))
        key(cam,k,'location',center+V(offset))
        key(cam,k,'rotation_euler',(V(target)-V(offset)).to_track_quat('-Z','Y').to_euler())
    linear(cam)
    return cam

cams=[
    camera('A   /   Across the gorge',1,60,(34,-64,15),(38,-61,11.5),(-15,0,-3.5),(-15,0,-2),33),
    camera('B   /   Cab escort',61,132,(18,-13,3.3),(13,-13,4.65),(1,0,2.53),(.3,0,2.58),36),
    camera('C   /   Eastern bank',133,192,(17,-45,6),(9,-56,9.1),(-14.5,0,.6),(-18,0,-1.6),34),
    camera('D   /   Cover still',113,114,(27,-34,7.4),(27,-34,7.4),(-10,0,.6),(-10,0,.6),37),
]
for k,cam in zip([1,61,133,194],cams):
    marker=s.timeline_markers.new(cam.name,frame=k)
    marker.camera=cam
s.camera=cams[0]
s.frame_set(1)
if args.save:
    sys.path.insert(0,str(ROOT/'blender'))
    from mix import make_mix
    path=(args.out/'crossing.wav').resolve()
    make_mix(path)
    strip=s.sequence_editor_create().sequences.new_sound('Frostline 09 / Crossing',str(path),1,1)
    strip.show_waveform=True
    bpy.ops.file.pack_all()
    assert strip.sound.packed_file and font.packed_file
    strip.sound.filepath='//crossing.wav'
    font.filepath='//IBMPlexSansCondensed-Bold.ttf'
    license_text=bpy.data.texts.new('IBM Plex / SIL Open Font License')
    license_text.write((ROOT/'assets/fonts/OFL-IBMPlexSans.txt').read_text(encoding='utf-8'))
    for area in bpy.context.screen.areas:
        if area.type=='VIEW_3D':
            view=area.spaces.active
            view.region_3d.view_perspective='CAMERA'
            view.region_3d.view_camera_zoom=13
            view.overlay.show_overlays=False
            view.shading.color_type='MATERIAL'
            view.shading.light='STUDIO'
    bpy.context.preferences.filepaths.save_version=0
    scene_path=str((args.out/'Frostline09.blend').absolute())
    bpy.ops.wm.save_as_mainfile(filepath=scene_path,compress=True,relative_remap=False)
    # The sequencer stores a second path besides its packed sound data.
    bpy.ops.file.make_paths_relative()
    bpy.ops.wm.save_as_mainfile(filepath=scene_path,compress=True)
for k in args.preview:
    s.frame_set(k)
    s.render.use_motion_blur=(k<=T)
    s.render.resolution_x=args.width
    s.render.resolution_y=round(args.width*9/16)
    s.cycles.samples=args.samples
    s.render.filepath=str((args.out/('check%03d.png'%k)).absolute())
    bpy.ops.render.render(write_still=True)
