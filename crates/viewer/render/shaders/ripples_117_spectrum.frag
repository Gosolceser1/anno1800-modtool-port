out vec4 o_wave;                // H0, the angular speed (cOmega), unused

// functions.fxh:1046
uint tea_rand(uint v0, uint v1) {
    v0 += ((v1 << tea_left) + tea_key0) ^ (v1 + tea_delta) ^ ((v1 >> tea_right) + tea_key1);
    v1 += ((v0 << tea_left) + tea_key2) ^ (v0 + tea_delta) ^ ((v0 >> tea_right) + tea_key3);
    return v1;
}

// functions_water.fxh:1026
float gauss(uint x, uint y) {
    float u1 = float(tea_rand(x, y) % SEED) / float(SEED);
    float u2 = float(tea_rand(y, x) % SEED) / float(SEED);
    return sqrt(gauss_scale * log(max(u1, gauss_floor))) * cos(TWOPI * u2);
}

// :65 and :94
float jonswap(float alpha, float omega_p, float omega) {
    float frac = omega_p / omega;
    float diff = omega - omega_p;
    float sigma = omega <= omega_p ? sigma_below : sigma_above;
    float r = exp(-diff * diff / (2.0 * sigma * sigma * omega_p * omega_p));
    return alpha * gravity * gravity / (omega * omega * omega * omega * omega)
         * exp(peak_falloff * frac * frac * frac * frac) * pow(gamma, r);
}
float tma(float alpha, float omega_p, float omega) {
    float omega_h = omega * sqrt(OCEAN_DEPTH / gravity);
    float phi = 1.0;
    if (omega_h <= shallow_end) phi = omega_h * omega_h / shallow_divisor;
    else if (omega_h < deep_start)
        phi = 1.0 - deep_curve * (deep_centre - omega_h) * (deep_centre - omega_h);
    return phi * jonswap(alpha, omega_p, omega);
}

// :123
float directional_spread(float theta, float omega_p, float omega) {
    float frac = omega / omega_p;
    float beta;
    if (frac < spread_low_end) beta = spread_low_scale * pow(frac, spread_low_power);
    else if (frac < spread_mid_end) beta = spread_mid_scale * pow(frac, spread_mid_power);
    else beta = pow(spread_high_base, spread_high_offset
                    + spread_high_scale * exp(spread_high_decay * log(frac * frac)));
    float sech = 1.0 / cosh(beta * theta);
    float donelan_banner = spread_share * beta * sech * sech / tanh(beta * PI);
    return mix(1.0 / TWOPI, donelan_banner, DIRECTIONALITY);
}

void main() {
    uvec2 texel = uvec2(gl_FragCoord.xy);
    float delta_k = TWOPI / PATCH;
    vec2 k = (vec2(texel) - float(SIZE) / 2.0) * delta_k;
    float k_length = length(k);
    float omega = sqrt(gravity * k_length);
    o_wave = vec4(0.0, 0.0, omega, 0.0);
    if (omega == 0.0 || MIN_K > k_length || MAX_K < k_length) return;
    float alpha = alpha_scale * pow(WIND_SPEED * WIND_SPEED / (FETCH * gravity), alpha_power);
    float omega_p = peak_scale * pow(gravity * gravity / (WIND_SPEED * FETCH), peak_power);
    // :214 hands the wind's x to atan2 as y; :263 reads the result transposed.
    float theta = atan(k.y, k.x) - atan(u_wind_to.x, u_wind_to.y);
    if (theta < -PI) theta += TWOPI;
    if (theta > PI) theta -= TWOPI;
    float phase = TWOPI * gauss(BAND, texel.y);
    float d_omega = gravity / (2.0 * omega);
    float energy = energy_scale * tma(alpha, omega_p, omega) * d_omega / k_length
                 * directional_spread(theta, omega_p, omega) * delta_k * delta_k;
    o_wave.xy = gauss(texel.x, texel.y) * vec2(cos(phase), sin(phase)) * sqrt(energy);
}
