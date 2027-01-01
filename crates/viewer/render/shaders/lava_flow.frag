in VSOutputClusterFlow v_flow;
layout(location = 0, index = 0) out vec4 frag;
layout(location = 0, index = 1) out vec4 share;
void main() {
    PSOutputClusterFlow made;
    psClusterFlow(v_flow, made);
    frag = made.Color;
    share = made.BlendFactor;
}
