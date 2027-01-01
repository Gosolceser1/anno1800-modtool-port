#version 330 core
// The lines of a planned building: gsGhostLines2 of ghost.fx (both games), four corners for a line.
layout(location = 0) in vec3 a_from;
layout(location = 1) in vec3 a_to;
uniform mat4 u_proj;
uniform mat4 u_view;
uniform vec4 u_plan;        // as in scene.vert
uniform vec4 u_plan_more;
uniform vec4 u_plan_at;     // where it stands besides, and how far it is turned (planned.rs)
uniform float u_tall;       // for a picture of how many pixels in height they are sized: Anno 1800 this one, Anno 117 always 1080
uniform vec4 u_thick;       // gsGhostLines2 and vsGhost: lineWidth, both numbers of camDistanceWS, zBias
out vec3 v_world;
flat out float v_sparkles;  // gsGhostLines (Anno 1800): how strong, and where on the line
out float v_phase;

float wobble(float t) { return abs(fract(t - 0.5) * 2.0 - 1.0); }
vec3 as_planned(vec3 at) {
    if (u_plan.x < 1.5 || u_plan.x > 3.5 || at.y <= u_plan.z) return at;
    float up = clamp((at.y - u_plan.z) / (u_plan.w * 1.8), 0.0, 1.0);
    float strength = 0.25 + u_plan_more.x * 0.25, swing = wobble(clamp(u_plan.y * 2.0, 0.0, 1.0));
    return at - vec3(0.0, swing * swing * 0.4 * strength * up, 0.0);
}

vec3 stands(vec3 at) {
    float own = sin(u_plan_at.w), along = cos(u_plan_at.w);
    return vec3(at.x * along + at.z * own, at.y, at.z * along - at.x * own) + u_plan_at.xyz;
}

void main() {
    vec3 from = stands(as_planned(a_from)), to = stands(as_planned(a_to));
    vec3 eye = -transpose(mat3(u_view)) * u_view[3].xyz;
    vec3 along = to - from, way = normalize(along);
    bool is_end = gl_VertexID > 1;
    vec3 own = is_end ? to : from;
    // An orthographic picture has no place of the camera, only its way.
    vec3 to_eye = u_proj[3][3] > 0.5 ? transpose(mat3(u_view))[2] : eye - own;
    vec3 aside = normalize(cross(to_eye, along)) * (gl_VertexID % 2 == 0 ? 1.0 : -1.0);
    float far = u_proj[3][3] > 0.5 ? 0.0 : u_thick.y + pow(length(from - eye), u_thick.z);
    float pixel = 1.0 / (u_proj[1][1] * u_tall);            // tan(half the angle) / height
    float thick = u_thick.x * (u_proj[3][3] > 0.5 ? pixel : far * pixel);
    float longer = is_end ? 0.5 : -0.5;
    v_sparkles = v_phase = 0.0;
    if (u_plan.x > 4.5) {
        // What is held has the card's own lines, one pixel wide whatever the distance.
        thick = pixel * (u_proj[3][3] > 0.5 ? 1.0 : dot(eye - own, transpose(mat3(u_view))[2]));
        longer = 0.0;
        // The numbers of its corners are not known here: that of the line stands for them.
        float strong = pow(sin(u_plan_more.y + float(gl_InstanceID)) * 0.5 + 0.5, 16.0);
        v_sparkles = clamp(strong * pow(length(along) * 0.5, 8.0), 0.0, 1.0);
        float begins = float(gl_InstanceID % 2);
        v_phase = is_end ? 1.0 - begins : begins;
    }
    v_world = own + (aside + longer * way) * thick;
    gl_Position = u_proj * u_view * vec4(v_world, 1.0);
    gl_Position.z -= 2.0 * u_thick.w;                       // depth from -1 to 1 here, 0 to 1 there
}
