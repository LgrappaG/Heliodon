export const PC_ORBIT_YAW_DEG_PER_PX = 0.45;
export const PC_ORBIT_PITCH_DEG_PER_PX = 0.35;

/**
 * Converts pointer pixel deltas into camera orbit yaw/pitch degree deltas.
 * Increasing camera yaw moves the eye toward +X, visually turning the model's front left,
 * so non-mirrored, non-inverted horizontal drag negates dxPx; flipH or invertOrbitX reverses the sign.
 */
export function computeCameraOrbitDeltaDeg(
  dxPx: number,
  dyPx: number,
  flipH: boolean,
  invertOrbitX: boolean
): { deltaYawDeg: number; deltaPitchDeg: number } {
  const yawSign = flipH !== invertOrbitX ? 1 : -1;
  return {
    deltaYawDeg: yawSign * dxPx * PC_ORBIT_YAW_DEG_PER_PX,
    deltaPitchDeg: dyPx * PC_ORBIT_PITCH_DEG_PER_PX,
  };
}
