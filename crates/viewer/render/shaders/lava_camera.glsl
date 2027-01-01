struct Camera { vec4 CamPosition; mat4 MtxView, MtxProj; };
uniform Camera cCameraBuffer[1];
#define CAMERA_JITTERED 0
uniform vec4 cTimer;
uniform float cLavaTimer;
uniform sampler2D cInlandWaterClusterFlowTex;
uniform int cIWFlags, cIWShaderFlags;
uniform float cIWWaveSize, cIWWaveSpeed, cIWLavaFlowOffset;
