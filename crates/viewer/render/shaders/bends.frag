#version 330 core
// Particles that bend the picture behind them: app/gl_refraction.py. The corners are those of
// particles.vert.
in vec2 v_uv;
in vec4 v_color;
in float v_width;
in float v_depth;
uniform sampler2D u_tex;
uniform sampler2D u_scene;
uniform vec2 u_direction;      // to the right and up
uniform float u_strength;
uniform float u_far_strength;
uniform float u_far_distance;
uniform float u_alpha_power;
uniform float u_alpha_clip;
uniform sampler2D u_behind;    // the scene's depth
uniform int u_soft;
uniform vec2 u_soft_edge;      // share of the width, most metres
uniform vec4 u_from_depth;     // of the projection: [2][2], [3][2], [2][3], [3][3]
layout(location = 0, index = 0) out vec4 frag;
layout(location = 0, index = 1) out vec4 cover;
float soft_edge() {
    if (u_soft == 0) return 1.0;
    float there = texelFetch(u_behind, ivec2(gl_FragCoord.xy), 0).r * 2.0 - 1.0;
    float scene = (there * u_from_depth.w - u_from_depth.y)
                / (there * u_from_depth.z - u_from_depth.x);
    return clamp((scene - v_depth) / min(u_soft_edge.y, u_soft_edge.x * v_width), 0.0, 1.0);
}
void main() {
    float factor = texture(u_tex, v_uv).a * v_color.a;
    float alpha = pow(abs(factor), u_alpha_power);
    if (alpha < u_alpha_clip) discard;
    alpha *= soft_edge();
    float depth = 1.0 / gl_FragCoord.w;      // metres in front of the camera
    factor *= mix(1.0, u_far_strength, clamp(depth / u_far_distance, 0.0, 1.0));
    vec2 here = gl_FragCoord.xy / vec2(textureSize(u_scene, 0));
    frag = texture(u_scene, here + u_direction * u_strength * factor) * alpha;
    cover = vec4(alpha);
}
