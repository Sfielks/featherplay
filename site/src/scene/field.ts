// The pixels of the icon: 750 bevelled columns, one instanced mesh, that rise out of the screen
// and settle into the floor around the player.
import { shared } from "./screen";

export const columnVertex = `#version 300 es
${shared}
layout(location=0) in vec3 point;
layout(location=1) in vec3 normal;
layout(location=2) in vec4 cell;
uniform float energy[9];
out vec3 world,N;
flat out vec4 info;
out float relative,growth;
void main(){
  info=cell;
  vec3 p;
  N=normal;
  relative=point.z;
  // A ridge travels up the screen, with a second wave along the vanes.
  float delay=.081*cell.y+.057*sin(cell.x*2.7+cell.y);
  growth=smoothstep(.323-delay,.936-delay,dive);
  float h=mix(.002,cell.z,growth);
  // The tongue of the play triangle opens out under the player.
  // The two edges of the clearing echo the same nine samples as its meter.
  float settle=smoothstep(.22,.975,inside);
  float x=cell.x+mix(.83,.31,phone);
  int band=int(mod(floor(cell.x/.112+18.5),9.));
  float edge=smoothstep(.48,1.66,abs(x)*(1.+phone));
  float echo=(.025+.11*edge)*energy[band];
  float seat=.372+.024*cos(cell.y*6.)+.065*sin(cell.x*5.+cell.y*3.)+echo;
  h=mix(h,seat+.08*edge+.043*cell.z,settle);
  p=vec3(cell.xy+point.xy*mix(.055,.051,growth),h*point.z);
  p.z-=land*.95;
  p.x-=settle*mix(.48,.16,phone);
  world=p;
  vec3 delta=p-eye;
  float depth=-dot(delta,back);
  vec2 sizeFactor=vec2(1.,size.x/size.y);
  vec2 xy=origin*depth+vec2(dot(delta,right),dot(delta,up))*sizeFactor*lens/36.;
  gl_Position=vec4(2.*xy-depth,depth-1.,depth);
}`;

export const columnFragment = `#version 300 es
${shared}
in vec3 world,N;
flat in vec4 info;
in float relative,growth;
out vec4 colour;
vec3 resin(vec3 n,vec3 refl,vec3 v){
  float id=info.w;
  float white=step(2.5,id);
  float flatMix=smoothstep(.03,.61,growth+.22*smoothstep(.38,.82,dive));
  float width=mix(.055,.051,growth);
  vec2 q=abs(world.xy+vec2(smoothstep(.22,.975,inside)*mix(.48,.16,phone),0.)-info.xy)/width;
  float edge=rounded(q,vec2(.765),.234);
  float aa=clamp(.65*fwidth(edge),.015,.42);
  if(flatMix<=0.){
    vec3 fc=id<.5?vec3(1.,.62,.685):id<1.5?vec3(1.,.47,.49):vec3(1.,.406,.432);
    return mix(fc,vec3(.917,.887,.902),white);
  }
  vec2 p=world.xy;
  float hash=fract(73.281*info.x+31.835*info.y);
  float rim=pow(1.-saturate(dot(n,v)),4.);
  float key=gauss((refl.x-.64)*4.7)*gauss((refl.z-.52)*4.);
  float strip=gauss((refl.x+.18)*17.)*gauss((refl.z-.51)*6.8);
  float high=gauss((refl.y-.69)*7.2)*gauss((refl.x+.25)*5.2);
  float glint=gauss((p.x-1.42)*2.65)*gauss((p.y+.06)*2.)*(.44+.56*hash);
  float glint2=gauss((p.x+.73-.63*p.y+.62*inside)*11.)*gauss((p.y-.39)*2.1);
  float occlusion=.42+.57*smoothstep(.08,.98,relative);
  float die=1.-smoothstep(-aa,aa,edge);
  float topBlend=smoothstep(.12,.98,n.z);
  float bevelGlow=gauss((n.z-.66)*5.);
  float takeover=smoothstep(.55,.925,dive+.048*info.y-.026*info.x);
  vec3 rgb=vec3(0.);
  if(takeover<1.){
    vec3 base=id<.5?vec3(.84,.024,.195):id<1.5?vec3(.997,.064,.091):vec3(.646,.006,.089);
    base=mix(base,vec3(.869,.831,.799),white);
    float sunset=.91+.105*sin(info.y*2.+info.x*1.6)+.112*hash;
    vec3 wall=mix(vec3(.338,.006,.039),vec3(.59,.143,.097),white);
    wall*=occlusion*(.35+.63*max(0.,n.x)+.31*max(0.,-n.y)+.17*hash);
    wall+=vec3(.158,.008,.027)*gauss((relative-.32)*61.);
    wall+=vec3(.207,.04,.034)*gauss((relative-.955)*86.);
    wall+=vec3(.91,.437,.37)*(.47*key+.25*strip+.3*rim)*(.26+.74*occlusion);
    wall+=day*vec3(.187,.145,.143)*(.61+max(n.z,0.));
    vec3 coat=wall*.735+vec3(.069,0.,.012);
    coat+=vec3(.32,.142,.133)*(key+.52*glint+.26*high)*(.5+hash);
    vec3 lit=base*mix(sunset,.91+.063*hash,white);
    lit+=vec3(.24,.48,.39)*glint+vec3(.16,.104,.123)*(high*.29+key+.31*strip);
    lit+=(1.-white)*day*vec3(.092,.213,.178);
    lit+=vec3(.31,.17,.215)*glint2*hash;
    lit+=vec3(.23,.18,.139)*gauss((p.y+.467-.29*p.x-.52*inside)*34.)*smoothstep(.55,1.3,p.x);
    vec3 topFace=mix(coat,lit,die);
    topFace+=vec3(.26,.17,.159)*(1.-smoothstep(.01,.08+aa,abs(edge)))*(.23+.65*glint+.24*high);
    rgb=mix(wall,topFace,topBlend);
    rgb+=vec3(.55,.202,.164)*bevelGlow*(.37+key+glint+strip+.28*high);
    rgb*=1.-inside*.127;
    rgb+=vec3(.43,.328,.295)*gauss((relative-.916)*165.)*glint;
    rgb+=vec3(.287,.185,.199)*strip*gauss((relative-.75)*3.2);
  }
  // As the last red pixels lift, their tops collectively print the
  // sleeve. Its image is quantized by the actual columns, not a decal.
  if(takeover>0.){
    vec2 printUV=mat2(.96,-.28,.28,.96)*info.xy;
    vec3 ink=artwork(vec2(.5,.498)+printUV*vec2(.296,-.293));
    vec3 pigment=mix(ink,dye,.115);
    pigment*=id<.5?1.13:id<1.5?.96:.77;
    vec3 printColour=pow(pigment,vec3(1.46))*(.79+.24*hash+.14*day)+.103*dye+.082*glaze*day;
    vec3 side=(.38*pigment+.11*dye)*occlusion*(.46+.47*max(0.,n.x)+.31*max(0.,-n.y)+.08*hash);
    side+=.008+day*.089+(.063+.15*key)*gauss((relative-.947)*63.);
    side+=glaze*(.27*key+.126*rim+.17*strip);
    vec3 top=mix(side*.65,printColour,die);
    vec3 marked=mix(side,top,topBlend);
    marked+=.15*vec3(.81,.92,1.)*bevelGlow*(.46+key+glint+strip+.28*high);
    marked+=glaze*(.35*glint+.15*glint2*hash)+.088*key;
    marked+=(.067+.34*glint)*gauss((edge-.016)*24.)*smoothstep(.88,.96,n.z);
    marked*=1.-inside*.195;
    float sheen=gauss((p.x-.32*p.y+.953-.34*inside)*7.)*(.72+.28*hash);
    marked+=glaze*(.41*sheen+.23*high)*(.17+.84*key+.56*strip+.34*rim);
    marked+=dye*(.53*glint2+.65*glint)*(.17+.77*key+.96*rim);
    marked+=glaze*.31*gauss((relative-.895)*92.)*(.2+.67*hash)*gauss((p.x-.94)*2.5);
    marked*=.79+.21*smoothstep(-1.6,-.65,p.y)+.07*hash;
    marked+=dye*(.16+.2*beat)*die*smoothstep(.84,.988,n.z)*(.9+.1*hash)*(1.-.4*inside);
    marked+=glaze*(.038+.14*beat)*gauss((relative-.89)*39.)*(.46+.47*hash);
    // Light from the display grazes the keys beneath it.
    vec3 ivory=mix(vec3(1.,.977,.93),glaze,.31)*(.93+.19*hash);
    marked=mix(marked,mix(side,ivory,smoothstep(.4,.96,n.z)*die),white);
    if(inside>0.){
      float pool=gauss((p.x+mix(.81,.31,phone))*.75)*gauss((p.y+.37)*2.1);
      marked*=1.-inside*.29;
      float reflectedLight=gauss((p.x+mix(1.21,.31,phone))*2.2)*gauss((p.y+.55)*2.);
      marked+=inside*(pool*.26+reflectedLight*.52)*(dye+.22*glaze)*(.24+.76*relative);
      marked+=glaze*inside*reflectedLight*hash*die*.31;
      marked+=dye*inside*hash*.43*gauss((relative-.96)*64.);
      marked+=inside*glaze*(.44*hash+.16)*gauss((relative-.945)*39.)*pool;
      marked*=1.-.35*inside*pool*(1.-relative);
    }
    rgb=takeover>=1.?marked:mix(rgb,marked,takeover);
  }
  if(flatMix>=1.)return rgb;
  vec3 flatColor=id<.5?vec3(1.,.62,.685):id<1.5?vec3(1.,.47,.49):vec3(1.,.406,.432);
  flatColor=mix(flatColor,vec3(.917,.887,.902),white);
  return mix(flatColor,rgb,flatMix);
}
void main(){
  vec3 v=normalize(eye-world);
  vec3 n=normalize(N);
  vec3 reflected=reflect(-v,n);
  float depth=dot(eye-world,back);
  vec3 rgb=resin(n,reflected,v);
  float landMix=smoothstep(.08,.82,land);
  if(landMix>0.)rgb=mix(rgb,sky(gl_FragCoord.xy/size),landMix);
  colour=vec4(rgb,coc(depth));
}`;

/** The distance between two neighbouring cells of the icon. */
const PITCH = 0.112;

/** The packed cells (public/scene/) as four numbers each: x, y, height, and which of the icon's
 *  four inks it has. A cell is a column and a row (a signed byte each), then a 16-bit word with
 *  the ink above a 12-bit height. */
export function readCells(packed: ArrayBuffer): Float32Array<ArrayBuffer> {
  const data = new DataView(packed);
  const cells = new Float32Array(packed.byteLength);
  for (let i = 0; i < packed.byteLength; i += 4) {
    const word = data.getUint16(i + 2, true);
    cells.set([PITCH * data.getInt8(i), PITCH * data.getInt8(i + 1), (word & 4095) / 4096, word >> 12], i);
  }
  return cells;
}

/** One column, unit size: rounded corners of two arcs each, a bevel, then a smaller top. A
 *  vertex is its place and its normal. */
export function column() {
  const vertices: number[] = [];
  const indices: number[] = [];
  const steps = 2;
  const n = 4 * (steps + 1);
  const rings = [[1, 0, 0], [1, 0.965, 0], [0.97, 0.99, 0.69], [0.915, 1, 1]];
  for (const [w, z, nz] of rings) {
    const first = vertices.length / 6;
    for (let i = 0; i < 4; i++) {
      for (let j = 0; j <= steps; j++) {
        const a = ((i + j / steps) * Math.PI) / 2;
        const x = Math.cos(a), y = Math.sin(a), s = Math.sqrt(1 - nz * nz);
        const r = w - 0.735;
        vertices.push((i === 0 || i === 3 ? 0.735 : -0.735) + r * x, (i < 2 ? 0.735 : -0.735) + r * y, z, x * s, y * s, nz);
      }
    }
    if (first) {
      for (let i = 0; i < n; i++) {
        const a = first + i;
        const b = first + ((i + 1) % n);
        indices.push(a - n, b - n, b, a - n, b, a);
      }
    }
  }
  const last = vertices.length / 6 - n;
  for (let i = 1; i < n - 1; i++) indices.push(last, last + i, last + i + 1);
  return { vertices: new Float32Array(vertices), indices: new Uint16Array(indices) };
}
