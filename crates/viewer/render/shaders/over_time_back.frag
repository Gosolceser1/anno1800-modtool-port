#version 330 core
// The smoothed light as the scene has it, the first row below.
uniform sampler2D u_light;
uniform sampler2D u_cover;
uniform sampler2D u_glow;      // a: water
uniform ivec2 u_size;
layout(location = 0) out vec4 scene;
layout(location = 1) out vec4 glow;
void main() {
    ivec2 own = ivec2(gl_FragCoord.xy);
    ivec2 at = ivec2(own.x, u_size.y - 1 - own.y);
    scene = vec4(texelFetch(u_light, at, 0).rgb, texelFetch(u_cover, at, 0).r);
    glow = texelFetch(u_glow, own, 0).aaaa;   // written as red (Target::marked)
}
