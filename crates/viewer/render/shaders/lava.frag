sample in VSOutputRiver v_river;
in float v_gone;
out vec4 frag;
void main() {
    vec3 place = v_river.PositionWS;
    float ground = UnpackTerrainHeightSample(
        SampleTerrainHeightMapEx(place, cFlowTerrainHeightTex, cClusterFlowRecTerrainSize));
    if (v_gone > 0.0 || place.y < ground) discard;
    VSOutputRiver river = v_river;
    river.Position = gl_FragCoord;
    PSOutRTTDefault made;
    psRiverLava(river, made);
    frag = made.Color;
}
