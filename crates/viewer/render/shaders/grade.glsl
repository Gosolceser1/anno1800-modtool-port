uniform int u_graded;            // 1: u_grade_table holds the ambient's table
uniform sampler3D u_grade_table;
uniform float u_white_point;     // Anno 117
uniform float u_grade_weight;    // Anno 1800: cLUTWeights[0]

@COLOR@
vec3 color_grade(vec3 color) {
    if (u_graded == 0) return color;
    vec3 coords = pq_curve(to_normalized_2020(color))
                + 0.5 / float(textureSize(u_grade_table, 0).x);
    return texture(u_grade_table, coords).rgb;
}
// Anno 1800: the colour itself is the coordinate, without a half texel.
vec3 color_grade_1800(vec3 shown) {
    return (1.0 - u_grade_weight) * shown
         + texture(u_grade_table, shown).rgb * u_grade_weight;
}
