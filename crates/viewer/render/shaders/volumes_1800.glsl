#define SAMPLEDEPTH(name, sampler_, uv) copied_depth(uv)
uniform vec4 cCamPosition, cCamDirection, cProjDesc;
uniform mat4 cMtxViewProj, cMtxViewProjInv, cMtxViewProjTex;
void ComputeScattering(vec3 at, out vec3 kept, out vec3 added) { kept = vec3(1.0); added = vec3(0.0); }
vec4 on_screen(vec4 p) { return vec4(p.xy, 2.0 * p.z - p.w, p.w); }
