#version 330 core
// psGhostLines(true, false, 6.0, 0.0, 0.25) of ghost.fx, the same in both games; for what is held in
// Anno 1800 psGhostLines(false, false, 2.0, 1.0, 1.0).
in vec3 v_world;
flat in float v_sparkles;
in float v_phase;
uniform vec4 u_plan;            // as in scene.vert
uniform vec4 u_plan_color;
uniform vec4 u_plan_more;       // y: the clock, z: how bright what has no light is
uniform int u_linear_out;

out vec4 frag;

void main() {
    vec3 at = vec3(-v_world.x, v_world.yz);         // the package root mirrors x
    bool is_held = u_plan.x > 4.5;
    float covers = u_plan_color.a * (is_held ? 1.0 : 0.25);
    if (covers < 0.01) discard;
    float clock = u_plan_more.y;
    float flash = pow(sin((at.x + at.y + at.z) * 0.1 + clock * 0.8) * 0.5 + 0.5, 200.0);
    vec3 color = u_plan_color.rgb * 6.0 + flash * u_plan_color.rgb * 8.0;
    if (is_held) {
        float sparkle = pow(abs(fract(0.1 * clock + v_phase) * 2.0 - 1.0), 32.0) * v_sparkles;
        color = u_plan_color.rgb * 2.0 * (1.0 + sparkle * 128.0);
    }
    float cloud = (sin(clock + at.x * 2.0) * 0.5 + 0.5) * (sin(clock + at.y * 1.17) * 0.5 + 0.5);
    color *= cloud * 0.5 + 0.5;
    color *= u_plan_more.z;
    if (u_linear_out != 1) color = pow(clamp(color, 0.0, 1.0), vec3(1.0 / 2.2));
    frag = vec4(color * covers, covers);
}
