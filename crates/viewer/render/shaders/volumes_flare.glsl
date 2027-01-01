GSOutLensFlare g_strip[4];
int g_sent = 0;
#define APPEND_VERTEX(stream, corner) g_strip[g_sent++] = corner
#define END_PRIMITIVE(stream) stream = g_strip[gl_VertexID]
//MAIN
out GSOutLensFlare v_lamp;
void main() {
    VSOutLensFlare lamp[1];
    vsLensFlare(gl_InstanceID, lamp[0]);
    GSOutLensFlare corner;
    gsLensFlare(lamp, corner);
    v_lamp = corner;
    gl_Position = on_screen(corner.Position);
}
