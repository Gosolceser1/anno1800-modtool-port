#version 330 core
in vec3 v_world;
uniform sampler2D u_mask;
uniform vec3 u_field;       // its middle on x and z, half its width
uniform float u_soft, u_shown;
uniform vec3 u_sh[9], u_sun_dir, u_sun_col;
out vec4 frag;

void main() {
    vec2 at = (v_world.xz - u_field.xy) / (2.0 * u_field.z) + 0.5;
    float dark = 0.0;
    for (int i = 0; i < 16; ++i) {
        float turn = float(i) * 2.39996323, away = sqrt((float(i) + 0.5) / 16.0) * u_soft;
        dark += texture(u_mask, at + away * vec2(cos(turn), sin(turn))).a;
    }
    if (dark <= 0.0) discard;
    // It takes away the sun's share of the light on the level ground.
    vec3 sun = u_sun_col * max(normalize(u_sun_dir).y, 0.0);
    vec3 sky = max(u_sh[0] + u_sh[1] + 2.0 * u_sh[6], vec3(0.0));
    float share = dot(sun, vec3(1.0)) / max(dot(sun + sky, vec3(1.0)), 1e-5);
    frag = vec4(0.0, 0.0, 0.0, dark / 16.0 * share * u_shown);
}
