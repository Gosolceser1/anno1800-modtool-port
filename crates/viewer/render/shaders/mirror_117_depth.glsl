
float near_first(float ahead) {
    if (flat_camera())
        return 0.5 - 0.5 * (u_proj[2][2] * -ahead + u_proj[3][2]);
    return 1.0 / max(ahead, 1e-6);
}
float ahead_of(float z) {
    if (flat_camera())
        return -((1.0 - 2.0 * z) - u_proj[3][2]) / u_proj[2][2];
    return 1.0 / max(z, 1e-6);
}
