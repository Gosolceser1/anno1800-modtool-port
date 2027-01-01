layout(quads, equal_spacing, ccw) in;
in VSOutputRiver v_patch[];
out VSOutputRiver v_river;
out float v_gone;
void main() {
    HSOutputRiver_PatchConst unused;
    VSOutputRiver corners[4] = VSOutputRiver[4](v_patch[0], v_patch[1], v_patch[2], v_patch[3]);
    VSOutputRiver made;
    dsRiverLava(unused, corners, made, gl_TessCoord.xy);
    v_river = made;
    v_gone = g_gone;
    gl_Position = made.Position;
}
