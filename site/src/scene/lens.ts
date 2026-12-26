// The last pass: depth of field, a little glow, the vignette and grain.
import { shared } from "./screen";

export const finish = `#version 300 es
${shared}
in vec2 uv;
out vec4 colour;
uniform sampler2D frame;
void main(){
  vec4 source=textureLod(frame,uv,0.);
  float radius=abs(source.a-.5)*48.*min(size.x/1600.,size.y/900.);
  float blend=smoothstep(.35,1.42,radius);
  vec3 rgb=source.rgb;
  if(radius>.35){
    // Vogel disc. Each sample represents an area of the blur disc.
    // Avoid bleeding the near edge of a cell onto the distant surface.
    float lod=clamp(log2(radius*.49),0.,4.);
    vec2 v=vec2(1.,0.);
    vec3 sum=vec3(0.);
    float weights=0.;
    for(int i=0;i<16;i++){
      vec2 xy=v*(radius*sqrt((float(i)+.5)/16.))/size;
      vec4 c=textureLod(frame,uv+xy,lod);
      float weight=1.-.84*smoothstep(.028,.16,source.a-c.a);
      sum+=c.rgb*c.rgb*weight; weights+=weight;
      v=mat2(-.73737,.67549,-.67549,-.73737)*v;
    }
    rgb=mix(rgb,sqrt(sum/weights),blend);
  }
  float mip=clamp(log2(size.x/115.),2.,5.);
  vec3 glow=textureLod(frame,uv,mip).rgb;
  vec3 mist=textureLod(frame,uv,mip+1.6).rgb;
  rgb+=(1.-day*.84)*(.05+.18*dive)*(glow*glow+.56*mist*mist)*(1.-rgb);
  float vignette=dot(uv-.5,uv-.5);
  rgb*=1.-vignette*(.298-.21*day)*(1.-land);
  colour=vec4(rgb+grain(gl_FragCoord.xy)/152.,1.);
}`;
