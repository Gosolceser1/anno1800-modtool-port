#version 330 core
// Anno 1800 reads one sample of its first depth, and of the ways of the faces beside it
// (shadow.fx:80, ambient_ssao.fx:16 and :153).
uniform sampler2DMS u_faces;
uniform sampler2DMS u_depth;
layout(location = 0) out vec3 normal;
void main() {
    ivec2 at = ivec2(gl_FragCoord.xy);
    normal = texelFetch(u_faces, at, 0).rgb;
    gl_FragDepth = texelFetch(u_depth, at, 0).r;
}
