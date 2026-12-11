import type { FixtureMode, FixtureProfile, PatchEntry } from "../types/beamline";

export interface DecodedDmxFixture {
  dimmer: number;
  shutterOpen: boolean;
  strobeHz: number;
  panDeg: number;
  tiltDeg: number;
  color: [number, number, number];
  beamAngleDeg: number;
}

export function findMode(profile: FixtureProfile, modeName: string): FixtureMode | undefined {
  return profile.modes.find((m) => m.name === modeName) ?? profile.modes[0];
}

function readChannelNorm(dmx: Uint8Array, coarseIdx: number, fineIdx?: number): number {
  if (fineIdx !== undefined && fineIdx < 512) {
    const v16 = (dmx[coarseIdx] << 8) | dmx[fineIdx];
    return v16 / 65535;
  }
  return dmx[coarseIdx] / 255;
}

/**
 * Decodes raw 512-byte DMX universe data back into physical fixture outputs.
 * The 3D visualizer strictly reads from this decoded DMX stream so patching or
 * channel-mapping mistakes become visible immediately.
 */
export function decodeFixtureFromDmx(
  dmx: Uint8Array | undefined,
  patch: PatchEntry,
  profile: FixtureProfile,
): DecodedDmxFixture {
  const result: DecodedDmxFixture = {
    dimmer: 0,
    shutterOpen: true,
    strobeHz: 0,
    panDeg: 0,
    tiltDeg: 0,
    color: [1, 1, 1],
    beamAngleDeg:
      (profile.physical.beamAngleMinDeg + profile.physical.beamAngleMaxDeg) * 0.5,
  };

  if (!dmx || dmx.length < 512) return result;
  const mode = findMode(profile, patch.modeName);
  if (!mode) return result;

  const base = patch.address - 1;
  if (base < 0 || base >= 512) return result;

  let hasDimmer = false;
  let hasRgb = false;
  let r = 0;
  let g = 0;
  let b = 0;
  let w = 0;

  for (const ch of mode.channels) {
    const coarseIdx = base + ch.offset;
    if (coarseIdx >= 512) continue;
    const fineIdx = ch.fineOffset !== undefined ? base + ch.fineOffset : undefined;

    switch (ch.role) {
      case "pan": {
        const norm = readChannelNorm(dmx, coarseIdx, fineIdx);
        const half = Math.max(profile.physical.panRangeDeg * 0.5, 1);
        let deg = (norm * 2 - 1) * half;
        if (patch.panInvert) deg = -deg;
        result.panDeg = deg - patch.panOffsetDeg;
        break;
      }
      case "tilt": {
        const norm = readChannelNorm(dmx, coarseIdx, fineIdx);
        const half = Math.max(profile.physical.tiltRangeDeg * 0.5, 1);
        let deg = (norm * 2 - 1) * half;
        if (patch.tiltInvert) deg = -deg;
        result.tiltDeg = deg - patch.tiltOffsetDeg;
        break;
      }
      case "dimmer": {
        hasDimmer = true;
        result.dimmer = readChannelNorm(dmx, coarseIdx, fineIdx);
        break;
      }
      case "shutterStrobe": {
        const sr = ch.shutterRange ?? {
          closedValue: 0,
          openValue: 255,
          strobeStart: 16,
          strobeEnd: 239,
          strobeMinHz: 1,
          strobeMaxHz: 20,
        };
        const val = dmx[coarseIdx];
        if (val === sr.closedValue || (val < sr.strobeStart && val !== sr.openValue)) {
          result.shutterOpen = false;
          result.strobeHz = 0;
        } else if (val >= sr.strobeStart && val <= sr.strobeEnd) {
          result.shutterOpen = true;
          const span = Math.max(sr.strobeEnd - sr.strobeStart, 1);
          const t = (val - sr.strobeStart) / span;
          result.strobeHz = sr.strobeMinHz + t * (sr.strobeMaxHz - sr.strobeMinHz);
        } else {
          result.shutterOpen = true;
          result.strobeHz = 0;
        }
        break;
      }
      case "red":
        hasRgb = true;
        r = readChannelNorm(dmx, coarseIdx, fineIdx);
        break;
      case "green":
        hasRgb = true;
        g = readChannelNorm(dmx, coarseIdx, fineIdx);
        break;
      case "blue":
        hasRgb = true;
        b = readChannelNorm(dmx, coarseIdx, fineIdx);
        break;
      case "white":
        w = readChannelNorm(dmx, coarseIdx, fineIdx);
        break;
      case "colorWheel": {
        const val = dmx[coarseIdx];
        const slot = ch.colorWheelSlots?.find(
          (s) => val >= s.dmxStart && val <= s.dmxEnd,
        );
        if (slot) {
          result.color = [slot.rgb[0] / 255, slot.rgb[1] / 255, slot.rgb[2] / 255];
        }
        break;
      }
      case "zoom": {
        const z = readChannelNorm(dmx, coarseIdx, fineIdx);
        result.beamAngleDeg =
          profile.physical.beamAngleMinDeg +
          z * (profile.physical.beamAngleMaxDeg - profile.physical.beamAngleMinDeg);
        break;
      }
      default:
        break;
    }
  }

  if (hasRgb) {
    result.color = [
      Math.min(1, r + w),
      Math.min(1, g + w),
      Math.min(1, b + w),
    ];
    if (!hasDimmer) {
      result.dimmer = Math.max(result.color[0], result.color[1], result.color[2]);
    }
  }

  return result;
}
