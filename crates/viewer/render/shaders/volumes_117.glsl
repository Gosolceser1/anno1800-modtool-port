struct Camera { vec4 CamPosition, CamDirection, ProjDesc; mat4 MtxView, MtxProj, MtxProjInv, MtxViewProjTex; };
uniform Camera cCameraBuffer[1];
#define CAMERA_JITTERED 0
#define RTMatrixInverse(m) inverse(m)
// near / distance: 1 near and 0 endlessly far.
float SampleDepthBufferCopy(vec2 uv) {
    return 1.0 - copied_depth(uv) * (1.0 - u_planes.x / u_planes.y);
}
vec4 on_screen(vec4 p) {
    return vec4(p.xy, 2.0 * (p.w - p.z) / (1.0 - u_planes.x / u_planes.y) - p.w, p.w);
}
