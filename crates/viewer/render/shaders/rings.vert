#version 330 core
uniform mat4 u_proj, u_view;
uniform vec3 u_head, u_way;     // where the shot is, and where it goes
uniform float u_flown, u_thick;
out vec3 v_world, v_normal;
out float v_there, v_bends, v_mist;
const vec2 CORNERS[6] = vec2[6](vec2(0, 0), vec2(1, 0), vec2(1, 1), vec2(0, 0), vec2(1, 1),
                                vec2(0, 1));
void main() {
    int cell = gl_VertexID / 6;
    vec2 at = vec2(cell % 40, cell / 40) + CORNERS[gl_VertexID % 6];
    vec2 turn = at * 6.2831853 / vec2(40.0, 8.0);
    // The rings stand where the shot was: they do not fly with it.
    float apart = 6.5 * u_thick;
    float behind = mod(u_flown, apart) + float(gl_InstanceID) * apart + 4.0 * u_thick;
    float old = behind / (6.0 * apart);
    float wide = u_thick * (1.1 + 2.0 * sqrt(old)), tube = u_thick * (0.2 + 0.25 * old);
    v_there = smoothstep(0.0, 0.06, old) * pow(max(1.0 - old, 0.0), 1.4)
            * step(behind, u_flown);
    v_mist = 0.0;
    vec3 side = normalize(cross(u_way, abs(u_way.y) < 0.9 ? vec3(0, 1, 0) : vec3(1, 0, 0)));
    vec3 up = cross(side, u_way);
    vec3 out_way = side * cos(turn.x) + up * sin(turn.x);
    v_normal = out_way * cos(turn.y) + u_way * sin(turn.y);
    v_world = u_head - u_way * behind + out_way * wide + v_normal * tube;
    if (gl_InstanceID == 6) {         // the vapour, along the way
        float far = at.x / 40.0;
        v_normal = side * cos(turn.y) + up * sin(turn.y);
        v_world = u_head - u_way * min(u_thick * (4.0 + 60.0 * far), u_flown)
                + v_normal * u_thick * (0.3 + 0.5 * far);
        v_there = 1.0;
        v_mist = 0.35 * smoothstep(0.0, 0.04, far) * pow(1.0 - far, 1.6);
    }
    gl_Position = u_proj * u_view * vec4(v_world, 1.0);
    v_bends = tube * u_proj[1][1] / gl_Position.w;      // of half of the picture's height
    // What is so near that it would fill the picture is not there.
    float large = wide * u_proj[1][1] / max(gl_Position.w, 1e-6);
    float leaves = 1.0 - smoothstep(0.08, 0.2, large);
    v_there *= leaves;
    v_mist *= leaves;
}
