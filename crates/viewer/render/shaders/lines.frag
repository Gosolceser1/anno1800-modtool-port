#version 330 core
uniform vec3 u_color;
uniform int u_hides;       // 1: what is in front hides it
uniform sampler2D u_depth; // of the scene, one sample a pixel
out vec4 frag;
void main() {
    if (u_hides == 1) {
        // The viewer's own: a line on a wall is as deep as the wall, so the farthest of the
        // pixels around decides. The picture has several samples a pixel, its depth here one.
        float far = 0.0;
        ivec2 last = textureSize(u_depth, 0) - 1;
        for (int at = 0; at < 9; at++) {
            ivec2 own = ivec2(gl_FragCoord.xy) + ivec2(at % 3 - 1, at / 3 - 1);
            far = max(far, texelFetch(u_depth, clamp(own, ivec2(0), last), 0).r);
        }
        if (gl_FragCoord.z > far) discard;
    }
    frag = vec4(u_color, 1.0);
}
