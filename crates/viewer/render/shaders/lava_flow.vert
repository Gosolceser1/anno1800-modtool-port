out VSOutputClusterFlow v_flow;
void main() {
    VSOutputClusterFlow made;
    vsClusterFlow(corner(), made);
    v_flow = made;
    gl_Position = vec4(made.Position.x, -made.Position.y, 0.0, 1.0);
}
