#version 330 core
// What stands in the scene as the water's own picture has it: ssr.fx SampleSSRData, every so many pixels.
uniform sampler2D u_normals;
uniform sampler2D u_rough;
uniform sampler2D u_depth;
uniform int u_downscale;
out vec4 o_color;
void main() {
    ivec2 at = ivec2(gl_FragCoord.xy) << u_downscale;
    o_color = vec4(texelFetch(u_normals, at, 0).xyz, texelFetch(u_rough, at, 0).r);
    gl_FragDepth = texelFetch(u_depth, at, 0).r;
}
