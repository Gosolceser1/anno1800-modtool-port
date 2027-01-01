#version 330 core
// The build grid of a game: psBuildGrid of its misc.fx.
flat in vec4 v_color;
in vec2 v_from_middle;
in float v_bare;
uniform vec2 u_fade;                      // FadeStart and FadeEnd; 0: it does not fade
uniform float u_there;                    // the viewer's: how much of the ground is there while a show runs
layout(location = 0) out vec4 frag;
layout(location = 1) out vec4 marks;      // the second picture of the scene stays as it is: this covers nothing

void main() {
    marks = vec4(0.0);
    frag = v_color;
    if (u_fade.y > 0.0) {                 // LinearStep(FadeEnd, FadeStart, distance)
        float far = length(v_from_middle);
        frag.a *= u_fade.x == u_fade.y ? float(far <= u_fade.x)
                                       : clamp((far - u_fade.y) / (u_fade.x - u_fade.y), 0.0, 1.0);
    }
    frag.a *= u_there * v_bare;
}
