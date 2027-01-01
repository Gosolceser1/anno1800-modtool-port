layout(vertices = 4) out;
in VSOutputRiver v_corner[];
out VSOutputRiver v_patch[];
void main() {
    v_patch[gl_InvocationID] = v_corner[gl_InvocationID];
    if (gl_InvocationID == 0) {
        VSOutputRiver corners[4] = VSOutputRiver[4](v_corner[0], v_corner[1], v_corner[2],
                                                    v_corner[3]);
        HSOutputRiver_PatchConst made = hsRiverConstant(corners);
        for (int n = 0; n < 4; ++n) gl_TessLevelOuter[n] = made.Edges[n];
        gl_TessLevelInner[0] = made.Inside[0];
        gl_TessLevelInner[1] = made.Inside[1];
    }
}
