#version 330 core
// How far a surface moved since the picture before (functions_reprojection.fxh,
// GeneratePixelShaderVelocity): where it was minus where it is, both without the shift.
in vec3 v_world;
in vec3 v_then;
uniform sampler2D u_seen_depth;
uniform mat4 u_to_now;
uniform mat4 u_to_then;
uniform vec2 u_seen_range;     // of the projection: [2][2] and [3][2]
uniform float u_seen_through;  // 1: what is behind it shows through
layout(location = 0) out vec4 frag;
float away(float depth) { return u_seen_range.y / (depth * 2.0 - 1.0 + u_seen_range.x); }
void main() {
    // Only what is in the picture; its shader leaves out more than this one knows of.
    float seen = away(texelFetch(u_seen_depth, ivec2(gl_FragCoord.xy), 0).r);
    float own = away(gl_FragCoord.z);
    float near = own - seen;
    float slack = 0.002 * own;
    if (near > slack || (u_seen_through < 0.5 && near < -slack)) discard;
    vec4 now = u_to_now * vec4(v_world, 1.0);
    vec4 then = u_to_then * vec4(v_then, 1.0);
    frag = vec4(then.xy / then.w - now.xy / now.w, u_seen_through, now.w);
}
