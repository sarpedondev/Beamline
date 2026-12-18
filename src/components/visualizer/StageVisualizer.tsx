import { useCallback, useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { TransformControls } from "three/examples/jsm/controls/TransformControls.js";
import {
  ArrowDownToLine,
  ArrowUpToLine,
  Box,
  EyeOff,
  Magnet,
  MousePointer2,
  Move,
  RotateCw,
} from "lucide-react";
import type { FixtureProfile, FixtureType, PatchEntry, StageConfig } from "../../types/beamline";
import { decodeFixtureFromDmx } from "../../lib/dmxDecoder";
import { Button } from "../ui/button";
import { Slider } from "../ui/slider";

interface StageVisualizerProps {
  fixtures: FixtureProfile[];
  patch: PatchEntry[];
  stage: StageConfig;
  selectedPatchId: string | null;
  onSelectPatch: (id: string) => void;
  onTransformPatch: (entry: PatchEntry) => void;
  onUpdateStage: (stage: StageConfig) => void;
  dmxRef: React.MutableRefObject<Map<number, Uint8Array>>;
  blackout: boolean;
  fps: number;
  /** Turns the 3D view off (unmounts it) to save GPU/CPU. */
  onDisable?: () => void;
}

interface FixtureRig {
  patchId: string;
  fixtureType: FixtureType;
  root: THREE.Group;
  yoke: THREE.Group;
  head: THREE.Group;
  spinner?: THREE.Group;
  lensMat: THREE.MeshBasicMaterial;
  beamMeshes: THREE.Mesh[];
  beamMats: THREE.ShaderMaterial[];
  spotLight?: THREE.SpotLight;
  selectRing: THREE.Mesh;
  currentPanDeg: number;
  currentTiltDeg: number;
  initialized: boolean;
}

const BEAM_LENGTH = 10.5;
const LENS_RADIUS = 0.065;

const BEAM_VERTEX_SHADER = /* glsl */ `
  uniform float uFarRadius;
  uniform float uNearRadius;
  uniform float uBeamLength;

  varying vec3 vNormalView;
  varying vec3 vViewPos;
  varying vec2 vUv;
  varying vec3 vWorldPos;

  void main() {
    vUv = uv;
    float spread = mix(1.0, uFarRadius / max(uNearRadius, 0.004), uv.y);
    vec3 pos = vec3(position.x * spread, position.y, position.z * spread);

    float slope = (uFarRadius - uNearRadius) / max(uBeamLength, 0.1);
    vec3 coneNormal = normalize(vec3(normal.x, -slope, normal.z));

    vec4 worldPosition = modelMatrix * vec4(pos, 1.0);
    vWorldPos = worldPosition.xyz;
    vec4 mvPosition = viewMatrix * worldPosition;
    vViewPos = -mvPosition.xyz;
    vNormalView = normalize(normalMatrix * coneNormal);
    gl_Position = projectionMatrix * mvPosition;
  }
`;

const BEAM_FRAGMENT_SHADER = /* glsl */ `
  uniform vec3 uColor;
  uniform float uIntensity;
  uniform float uHaze;
  uniform float uTime;
  uniform float uSharpness;

  varying vec3 vNormalView;
  varying vec3 vViewPos;
  varying vec2 vUv;
  varying vec3 vWorldPos;

  float hash(vec3 p) {
    p = fract(p * 0.3183099 + vec3(0.1, 0.2, 0.3));
    p *= 17.0;
    return fract(p.x * p.y * p.z * (p.x + p.y + p.z));
  }

  float noise(vec3 x) {
    vec3 i = floor(x);
    vec3 f = fract(x);
    f = f * f * (3.0 - 2.0 * f);
    return mix(
      mix(mix(hash(i + vec3(0,0,0)), hash(i + vec3(1,0,0)), f.x),
          mix(hash(i + vec3(0,1,0)), hash(i + vec3(1,1,0)), f.x), f.y),
      mix(mix(hash(i + vec3(0,0,1)), hash(i + vec3(1,0,1)), f.x),
          mix(hash(i + vec3(0,1,1)), hash(i + vec3(1,1,1)), f.x), f.y),
      f.z
    );
  }

  void main() {
    if (uIntensity <= 0.001) discard;

    float distAlong = 1.0 - vUv.y;
    float axialFade = pow(clamp(distAlong, 0.0, 1.0), mix(1.75, 0.9, uSharpness));

    vec3 N = normalize(vNormalView);
    vec3 V = normalize(vViewPos);
    float fresnel = pow(abs(dot(N, V)), mix(1.8, 0.85, uSharpness));

    float nearFade = smoothstep(0.0, 0.035, vUv.y);

    float n1 = noise(vWorldPos * 0.65 + vec3(uTime * 0.08, -uTime * 0.05, uTime * 0.04));
    float n2 = noise(vWorldPos * 1.45 - vec3(uTime * 0.05, uTime * 0.06, 0.0));
    float hazeMod = mix(0.75, 1.25, n1 * 0.65 + n2 * 0.35);

    float baseOpacity = mix(0.11 + uHaze * 0.32, 0.26 + uHaze * 0.48, uSharpness);
    float alpha = axialFade * fresnel * nearFade * uIntensity * baseOpacity * hazeMod;
    vec3 col = uColor * (1.1 + axialFade * mix(0.6, 1.1, uSharpness));

    gl_FragColor = vec4(col, clamp(alpha, 0.0, 0.92));
  }
`;

function makeBeamMaterial(nearRadius: number, beamLength: number, sharpness = 0.0) {
  return new THREE.ShaderMaterial({
    vertexShader: BEAM_VERTEX_SHADER,
    fragmentShader: BEAM_FRAGMENT_SHADER,
    uniforms: {
      uColor: { value: new THREE.Color(0x66ccff) },
      uIntensity: { value: 0.0 },
      uHaze: { value: 0.45 },
      uTime: { value: 0.0 },
      uFarRadius: { value: 1.5 },
      uNearRadius: { value: nearRadius },
      uBeamLength: { value: beamLength },
      uSharpness: { value: sharpness },
    },
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    side: THREE.DoubleSide,
  });
}

function createSelectRing(radius = 0.21): THREE.Mesh {
  const ring = new THREE.Mesh(
    new THREE.RingGeometry(radius, radius + 0.025, 32),
    new THREE.MeshBasicMaterial({
      color: 0xf59e0b,
      side: THREE.DoubleSide,
      transparent: true,
      opacity: 0.85,
    }),
  );
  ring.rotation.x = Math.PI / 2;
  ring.position.set(0, 0.01, 0);
  ring.visible = false;
  return ring;
}

function createFixtureRig(patchId: string, fixtureType: FixtureType): FixtureRig {
  const root = new THREE.Group();
  root.userData.patchId = patchId;

  const bodyMat = new THREE.MeshStandardMaterial({
    color: 0x18181c,
    roughness: 0.5,
    metalness: 0.65,
  });
  const accentMat = new THREE.MeshStandardMaterial({
    color: 0x27272e,
    roughness: 0.35,
    metalness: 0.8,
  });

  const selectRing = createSelectRing(fixtureType === "staticLight" ? 0.16 : 0.2);
  root.add(selectRing);

  const yoke = new THREE.Group();
  const head = new THREE.Group();
  root.add(yoke);
  yoke.add(head);

  const lensMat = new THREE.MeshBasicMaterial({ color: 0xffffff });

  if (fixtureType === "staticLight" || fixtureType === "lightBar") {
    // Compact flat LED PAR can pointing along local +Y
    const housing = new THREE.Mesh(
      new THREE.CylinderGeometry(0.11, 0.12, 0.09, 12),
      bodyMat,
    );
    housing.position.set(0, 0.055, 0);
    head.add(housing);

    const bezel = new THREE.Mesh(
      new THREE.CylinderGeometry(0.115, 0.115, 0.015, 12),
      accentMat,
    );
    bezel.position.set(0, 0.105, 0);
    head.add(bezel);

    const lens = new THREE.Mesh(new THREE.CircleGeometry(0.09, 20), lensMat);
    lens.rotation.x = -Math.PI / 2;
    lens.position.set(0, 0.114, 0);
    head.add(lens);

    const parLen = 6.2;
    const coneGeo = new THREE.CylinderGeometry(0.09, 0.09, parLen, 32, 1, true);
    coneGeo.translate(0, parLen * 0.5 + 0.114, 0);
    const beamMat = makeBeamMaterial(0.09, parLen, 0.0);
    const beamMesh = new THREE.Mesh(coneGeo, beamMat);
    head.add(beamMesh);

    const spotLight = new THREE.SpotLight(0xffffff, 0, 11, Math.PI / 6, 0.75, 1.8);
    spotLight.position.set(0, 0.12, 0);
    const spotTarget = new THREE.Object3D();
    spotTarget.position.set(0, 4.0, 0);
    head.add(spotLight);
    head.add(spotTarget);
    spotLight.target = spotTarget;

    return {
      patchId,
      fixtureType,
      root,
      yoke,
      head,
      lensMat,
      beamMeshes: [beamMesh],
      beamMats: [beamMat],
      spotLight,
      selectRing,
      currentPanDeg: 0,
      currentTiltDeg: 0,
      initialized: false,
    };
  }

  if (fixtureType === "beamEffect") {
    // Eurolite LED BC-6 faceted crystal ball effect
    const base = new THREE.Mesh(
      new THREE.CylinderGeometry(0.11, 0.12, 0.07, 8),
      bodyMat,
    );
    base.position.set(0, 0.035, 0);
    head.add(base);

    const dome = new THREE.Mesh(
      new THREE.SphereGeometry(0.1, 10, 6, 0, Math.PI * 2, 0, Math.PI * 0.55),
      new THREE.MeshStandardMaterial({
        color: 0xe4e4e7,
        roughness: 0.15,
        metalness: 0.1,
        transparent: true,
        opacity: 0.42,
      }),
    );
    dome.position.set(0, 0.07, 0);
    head.add(dome);

    const core = new THREE.Mesh(new THREE.SphereGeometry(0.045, 12, 12), lensMat);
    core.position.set(0, 0.09, 0);
    head.add(core);

    // 6 rotating crystal beams fanning out across the 180° dome
    const spinner = new THREE.Group();
    spinner.position.set(0, 0.09, 0);
    head.add(spinner);

    const beamMeshes: THREE.Mesh[] = [];
    const beamMats: THREE.ShaderMaterial[] = [];
    const rayLen = 7.2;
    const rayGeo = new THREE.CylinderGeometry(0.02, 0.02, rayLen, 16, 1, true);
    rayGeo.translate(0, rayLen * 0.5, 0);

    for (let i = 0; i < 6; i++) {
      const azimuth = (i / 6) * Math.PI * 2;
      const elevation = i % 2 === 0 ? 0.58 : 0.92; // fanned out across dome
      const pivot = new THREE.Group();
      pivot.rotation.y = azimuth;
      const mat = makeBeamMaterial(0.02, rayLen, 0.55);
      mat.uniforms.uFarRadius.value = 0.38;
      const mesh = new THREE.Mesh(rayGeo, mat);
      mesh.rotation.z = elevation;
      pivot.add(mesh);
      spinner.add(pivot);
      beamMeshes.push(mesh);
      beamMats.push(mat);
    }

    return {
      patchId,
      fixtureType,
      root,
      yoke,
      head,
      spinner,
      lensMat,
      beamMeshes,
      beamMats,
      selectRing,
      currentPanDeg: 0,
      currentTiltDeg: 0,
      initialized: false,
    };
  }

  if (fixtureType === "laser") {
    // Laserworld EL-230RGB MK2 compact laser projector box
    const box = new THREE.Mesh(new THREE.BoxGeometry(0.22, 0.16, 0.09), bodyMat);
    box.position.set(0, 0.08, 0);
    yoke.add(box);

    const aperture = new THREE.Mesh(new THREE.BoxGeometry(0.07, 0.015, 0.03), lensMat);
    aperture.position.set(0, 0.165, 0);
    head.add(aperture);

    // 7 razor-sharp volumetric laser fan rays
    const beamMeshes: THREE.Mesh[] = [];
    const beamMats: THREE.ShaderMaterial[] = [];
    const laserLen = 11.5;
    const rayGeo = new THREE.CylinderGeometry(0.008, 0.008, laserLen, 10, 1, true);
    rayGeo.translate(0, laserLen * 0.5 + 0.165, 0);

    for (let i = 0; i < 7; i++) {
      const mat = makeBeamMaterial(0.008, laserLen, 0.92);
      mat.uniforms.uFarRadius.value = 0.045;
      const mesh = new THREE.Mesh(rayGeo, mat);
      head.add(mesh);
      beamMeshes.push(mesh);
      beamMats.push(mat);
    }

    return {
      patchId,
      fixtureType,
      root,
      yoke,
      head,
      lensMat,
      beamMeshes,
      beamMats,
      selectRing,
      currentPanDeg: 0,
      currentTiltDeg: 0,
      initialized: false,
    };
  }

  // Default: Articulated Moving Head (Base -> Yoke [Pan] -> Head [Tilt])
  const base = new THREE.Mesh(new THREE.BoxGeometry(0.26, 0.09, 0.22), bodyMat);
  base.position.set(0, 0.045, 0);
  root.add(base);

  const clamp = new THREE.Mesh(new THREE.CylinderGeometry(0.028, 0.028, 0.08, 12), accentMat);
  clamp.position.set(0, -0.02, 0);
  root.add(clamp);

  yoke.position.set(0, 0.09, 0);
  const yokeCross = new THREE.Mesh(new THREE.BoxGeometry(0.24, 0.036, 0.085), accentMat);
  yokeCross.position.set(0, 0.018, 0);
  yoke.add(yokeCross);

  const armGeo = new THREE.BoxGeometry(0.042, 0.22, 0.07);
  const armLeft = new THREE.Mesh(armGeo, bodyMat);
  armLeft.position.set(-0.105, 0.13, 0);
  yoke.add(armLeft);

  const armRight = new THREE.Mesh(armGeo, bodyMat);
  armRight.position.set(0.105, 0.13, 0);
  yoke.add(armRight);

  head.position.set(0, 0.21, 0);
  const headHousing = new THREE.Mesh(
    new THREE.CylinderGeometry(0.078, 0.09, 0.21, 20),
    bodyMat,
  );
  headHousing.position.set(0, 0.01, 0);
  head.add(headHousing);

  const lens = new THREE.Mesh(new THREE.CircleGeometry(LENS_RADIUS, 24), lensMat);
  lens.rotation.x = -Math.PI / 2;
  lens.position.set(0, 0.118, 0);
  head.add(lens);

  const coneGeo = new THREE.CylinderGeometry(LENS_RADIUS, LENS_RADIUS, BEAM_LENGTH, 40, 1, true);
  coneGeo.translate(0, BEAM_LENGTH * 0.5 + 0.118, 0);
  const beamMat = makeBeamMaterial(LENS_RADIUS, BEAM_LENGTH, 0.0);
  const beamMesh = new THREE.Mesh(coneGeo, beamMat);
  head.add(beamMesh);

  const spotLight = new THREE.SpotLight(0xffffff, 0, 16, Math.PI / 10, 0.55, 1.5);
  spotLight.position.set(0, 0.13, 0);
  const spotTarget = new THREE.Object3D();
  spotTarget.position.set(0, 5.0, 0);
  head.add(spotLight);
  head.add(spotTarget);
  spotLight.target = spotTarget;

  return {
    patchId,
    fixtureType,
    root,
    yoke,
    head,
    lensMat,
    beamMeshes: [beamMesh],
    beamMats: [beamMat],
    spotLight,
    selectRing,
    currentPanDeg: 0,
    currentTiltDeg: 0,
    initialized: false,
  };
}

function stepTowards(current: number, target: number, maxStep: number): number {
  const diff = target - current;
  if (Math.abs(diff) <= maxStep) return target;
  return current + Math.sign(diff) * maxStep;
}

type CameraPreset = "foh" | "top" | "side" | "stage";
type GizmoMode = "select" | "translate" | "rotate";

const CAMERA_PRESETS: Record<
  CameraPreset,
  { pos: [number, number, number]; target: [number, number, number] }
> = {
  foh: { pos: [0, 3.2, 8.2], target: [0, 1.5, -0.8] },
  top: { pos: [0, 12.0, 0.01], target: [0, 0, -0.8] },
  side: { pos: [8.8, 2.8, 1.0], target: [0, 1.6, -1.0] },
  stage: { pos: [-4.6, 2.2, 5.0], target: [0, 1.5, -1.2] },
};

function getStageTrussMetrics(stage: StageConfig) {
  const width = Math.max(4, stage.widthM);
  const depth = Math.max(4, stage.depthM);
  const height = Math.max(2.5, stage.heightM);
  const trussWidth = Math.max(2.4, Math.min(width - 1.2, width * 0.84));
  const trussY = Math.max(2.0, height - 1.18);
  const trussZ = -Math.max(1.0, depth * 0.225);
  return { width, depth, height, trussWidth, trussY, trussZ };
}

function disposeGroup(group: THREE.Group) {
  while (group.children.length > 0) {
    const child = group.children[0];
    group.remove(child);
    child.traverse((obj) => {
      if ((obj as THREE.Mesh).geometry) {
        (obj as THREE.Mesh).geometry.dispose();
      }
      const mat = (obj as THREE.Mesh).material;
      if (Array.isArray(mat)) {
        mat.forEach((m) => m.dispose());
      } else if (mat) {
        mat.dispose();
      }
    });
  }
}

function rebuildStageGeometry(stageGroup: THREE.Group, stage: StageConfig) {
  disposeGroup(stageGroup);

  const { width, depth, trussWidth, trussY, trussZ } = getStageTrussMetrics(stage);

  // Stage floor
  const floor = new THREE.Mesh(
    new THREE.PlaneGeometry(width, depth),
    new THREE.MeshStandardMaterial({
      color: 0x0e0e12,
      roughness: 0.62,
      metalness: 0.28,
    }),
  );
  floor.rotation.x = -Math.PI / 2;
  stageGroup.add(floor);

  // Crisp perimeter outline
  const hw = width / 2;
  const hd = depth / 2;
  const borderPts = [
    new THREE.Vector3(-hw, 0.005, -hd),
    new THREE.Vector3(hw, 0.005, -hd),
    new THREE.Vector3(hw, 0.005, hd),
    new THREE.Vector3(-hw, 0.005, hd),
  ];
  const border = new THREE.LineLoop(
    new THREE.BufferGeometry().setFromPoints(borderPts),
    new THREE.LineBasicMaterial({ color: 0x3f3f46 }),
  );
  stageGroup.add(border);

  // Adaptive 1m venue grid
  const gridVerts: number[] = [];
  const axisVerts: number[] = [];
  const maxX = Math.floor(hw);
  const maxZ = Math.floor(hd);

  for (let x = -maxX; x <= maxX; x++) {
    const target = x === 0 ? axisVerts : gridVerts;
    target.push(x, 0.003, -hd, x, 0.003, hd);
  }
  for (let z = -maxZ; z <= maxZ; z++) {
    const target = z === 0 ? axisVerts : gridVerts;
    target.push(-hw, 0.003, z, hw, 0.003, z);
  }

  if (gridVerts.length > 0) {
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.Float32BufferAttribute(gridVerts, 3));
    stageGroup.add(new THREE.LineSegments(geo, new THREE.LineBasicMaterial({ color: 0x18181b })));
  }
  if (axisVerts.length > 0) {
    const geo = new THREE.BufferGeometry();
    geo.setAttribute("position", new THREE.Float32BufferAttribute(axisVerts, 3));
    stageGroup.add(new THREE.LineSegments(geo, new THREE.LineBasicMaterial({ color: 0x27272a })));
  }

  // Adaptive Back Truss + Towers
  const trussMat = new THREE.MeshStandardMaterial({
    color: 0x3f3f46,
    roughness: 0.35,
    metalness: 0.85,
  });
  for (const dy of [-0.09, 0.09]) {
    for (const dz of [-0.09, 0.09]) {
      const bar = new THREE.Mesh(
        new THREE.CylinderGeometry(0.018, 0.018, trussWidth, 8),
        trussMat,
      );
      bar.rotation.z = Math.PI / 2;
      bar.position.set(0, trussY + dy, trussZ + dz);
      stageGroup.add(bar);
    }
  }
  const towerMat = new THREE.MeshStandardMaterial({
    color: 0x222228,
    roughness: 0.45,
    metalness: 0.75,
  });
  for (const sx of [-trussWidth / 2, trussWidth / 2]) {
    const tower = new THREE.Mesh(new THREE.BoxGeometry(0.18, trussY, 0.18), towerMat);
    tower.position.set(sx, trussY / 2, trussZ);
    stageGroup.add(tower);
  }
}

function round2(n: number): number {
  return Math.round(n * 100) / 100;
}

function round1(n: number): number {
  return Math.round(n * 10) / 10;
}

function normalizeDeg(deg: number): number {
  let d = ((deg + 180) % 360 + 360) % 360 - 180;
  if (Object.is(d, -0)) d = 0;
  return round1(d);
}

export function StageVisualizer({
  fixtures,
  patch,
  stage,
  selectedPatchId,
  onSelectPatch,
  onTransformPatch,
  onUpdateStage,
  dmxRef,
  blackout,
  fps,
  onDisable,
}: StageVisualizerProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const rigsRef = useRef<Map<string, FixtureRig>>(new Map());
  const sceneRef = useRef<THREE.Scene | null>(null);
  const stageGroupRef = useRef<THREE.Group | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const transformControlsRef = useRef<TransformControls | null>(null);
  const fogRef = useRef<THREE.FogExp2 | null>(null);
  const isDraggingRef = useRef(false);
  const justDraggedRef = useRef(false);

  const [activePreset, setActivePreset] = useState<CameraPreset>("foh");
  const [gizmoMode, setGizmoMode] = useState<GizmoMode>("select");
  const [snapEnabled, setSnapEnabled] = useState(true);
  const [stageEditorOpen, setStageEditorOpen] = useState(false);
  const [liveTransform, setLiveTransform] = useState<{
    position: [number, number, number];
    rotation: [number, number, number];
  } | null>(null);

  const latestProps = useRef({
    fixtures,
    patch,
    stage,
    selectedPatchId,
    gizmoMode,
    onSelectPatch,
    onTransformPatch,
  });
  latestProps.current = {
    fixtures,
    patch,
    stage,
    selectedPatchId,
    gizmoMode,
    onSelectPatch,
    onTransformPatch,
  };

  const selectedEntry = patch.find((p) => p.id === selectedPatchId) ?? null;

  const applyCameraPreset = (preset: CameraPreset) => {
    setActivePreset(preset);
    const cam = cameraRef.current;
    const ctrl = controlsRef.current;
    if (!cam || !ctrl) return;
    const p = CAMERA_PRESETS[preset];
    cam.position.set(...p.pos);
    ctrl.target.set(...p.target);
    ctrl.update();
  };

  const syncTransformAttachment = useCallback(() => {
    const tc = transformControlsRef.current;
    if (!tc) return;
    const { selectedPatchId: selId, gizmoMode: mode } = latestProps.current;
    if (mode === "select" || !selId) {
      tc.detach();
      return;
    }
    const rig = rigsRef.current.get(selId);
    if (!rig) {
      tc.detach();
      return;
    }
    tc.setMode(mode);
    if (tc.object !== rig.root) {
      tc.attach(rig.root);
    }
  }, []);

  // Keyboard shortcuts for 3D Stage Editor (Q/Esc = Select, W/G = Move, R = Rotate)
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.metaKey || e.ctrlKey || e.altKey) return;
      const tag = (e.target as HTMLElement | null)?.tagName;
      if (tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT") return;

      const key = e.key.toLowerCase();
      if (key === "q" || e.code === "Escape") {
        setGizmoMode("select");
      } else if (key === "w" || key === "g") {
        setGizmoMode("translate");
      } else if (key === "r") {
        setGizmoMode("rotate");
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  // Sync TransformControls mode, snap & attached fixture
  useEffect(() => {
    const tc = transformControlsRef.current;
    if (!tc) return;
    tc.setTranslationSnap(snapEnabled ? 0.25 : null);
    tc.setRotationSnap(snapEnabled ? THREE.MathUtils.degToRad(15) : null);
    syncTransformAttachment();
  }, [selectedPatchId, gizmoMode, snapEnabled, patch, syncTransformAttachment]);

  // Rebuild stage floor, grid & back truss when stage dimensions change
  useEffect(() => {
    if (!stageGroupRef.current) return;
    rebuildStageGeometry(stageGroupRef.current, stage);
  }, [stage.widthM, stage.depthM, stage.heightM]);

  // Initialize Three.js WebGL scene once
  useEffect(() => {
    const container = containerRef.current;
    if (!container) return;

    const scene = new THREE.Scene();
    scene.background = new THREE.Color(0x070709);
    const fog = new THREE.FogExp2(0x070709, 0.032);
    scene.fog = fog;
    sceneRef.current = scene;
    fogRef.current = fog;

    const camera = new THREE.PerspectiveCamera(
      46,
      Math.max(container.clientWidth, 1) / Math.max(container.clientHeight, 1),
      0.1,
      80,
    );
    camera.position.set(...CAMERA_PRESETS.foh.pos);
    cameraRef.current = camera;

    const renderer = new THREE.WebGLRenderer({
      antialias: true,
      powerPreference: "high-performance",
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.setSize(container.clientWidth, container.clientHeight);
    renderer.toneMapping = THREE.ACESFilmicToneMapping;
    renderer.toneMappingExposure = 1.1;
    container.appendChild(renderer.domElement);

    const controls = new OrbitControls(camera, renderer.domElement);
    controls.enableDamping = true;
    controls.dampingFactor = 0.07;
    controls.maxPolarAngle = Math.PI * 0.495;
    controls.minDistance = 1.8;
    controls.maxDistance = 32.0;
    controls.target.set(...CAMERA_PRESETS.foh.target);
    controls.update();
    controlsRef.current = controls;

    // 3D TransformControls Gizmo for interactive fixture placement
    const transformControls = new TransformControls(camera, renderer.domElement);
    transformControls.setSize(0.75);
    transformControls.setTranslationSnap(0.25);
    transformControls.setRotationSnap(THREE.MathUtils.degToRad(15));
    scene.add(transformControls.getHelper());
    transformControlsRef.current = transformControls;

    const handleDraggingChanged = (event: { value: unknown }) => {
      const dragging = Boolean(event.value);
      isDraggingRef.current = dragging;
      controls.enabled = !dragging;

      if (!dragging) {
        justDraggedRef.current = true;
        window.setTimeout(() => {
          justDraggedRef.current = false;
        }, 60);

        const obj = transformControls.object;
        const { selectedPatchId: selId, patch: curPatch, onTransformPatch: commit } =
          latestProps.current;
        if (obj && selId) {
          const entry = curPatch.find((p) => p.id === selId);
          if (entry) {
            obj.position.y = Math.max(0, obj.position.y);
            const nextPos: [number, number, number] = [
              round2(obj.position.x),
              round2(obj.position.y),
              round2(obj.position.z),
            ];
            const nextRot: [number, number, number] = [
              normalizeDeg(THREE.MathUtils.radToDeg(obj.rotation.x)),
              normalizeDeg(THREE.MathUtils.radToDeg(obj.rotation.y)),
              normalizeDeg(THREE.MathUtils.radToDeg(obj.rotation.z)),
            ];
            commit({
              ...entry,
              position: nextPos,
              rotation: nextRot,
            });
          }
        }
        setLiveTransform(null);
      }
    };

    const handleObjectChange = () => {
      if (!isDraggingRef.current) return;
      const obj = transformControls.object;
      if (!obj) return;
      if (obj.position.y < 0) obj.position.y = 0;
      setLiveTransform({
        position: [round2(obj.position.x), round2(obj.position.y), round2(obj.position.z)],
        rotation: [
          normalizeDeg(THREE.MathUtils.radToDeg(obj.rotation.x)),
          normalizeDeg(THREE.MathUtils.radToDeg(obj.rotation.y)),
          normalizeDeg(THREE.MathUtils.radToDeg(obj.rotation.z)),
        ],
      });
    };

    transformControls.addEventListener("dragging-changed", handleDraggingChanged);
    transformControls.addEventListener("objectChange", handleObjectChange);

    // Subtle venue lighting
    scene.add(new THREE.AmbientLight(0x9ca3af, 0.24));
    const keyRim = new THREE.DirectionalLight(0xcbd5e1, 0.35);
    keyRim.position.set(4, 8, 6);
    scene.add(keyRim);

    // Dynamic Stage Group (floor, grid, perimeter, back truss)
    const stageGroup = new THREE.Group();
    scene.add(stageGroup);
    stageGroupRef.current = stageGroup;
    rebuildStageGeometry(stageGroup, latestProps.current.stage);

    // Click-to-select fixture (ignored when interacting with gizmo handles)
    const raycaster = new THREE.Raycaster();
    const pointer = new THREE.Vector2();
    let pointerDownPos = { x: 0, y: 0 };

    const handlePointerDown = (e: PointerEvent) => {
      pointerDownPos = { x: e.clientX, y: e.clientY };
    };
    const handlePointerUp = (e: PointerEvent) => {
      if (isDraggingRef.current || justDraggedRef.current || transformControls.axis !== null) {
        return;
      }
      if (Math.hypot(e.clientX - pointerDownPos.x, e.clientY - pointerDownPos.y) > 6) return;
      const rect = renderer.domElement.getBoundingClientRect();
      pointer.x = ((e.clientX - rect.left) / rect.width) * 2 - 1;
      pointer.y = -((e.clientY - rect.top) / rect.height) * 2 + 1;
      raycaster.setFromCamera(pointer, camera);
      const targets = Array.from(rigsRef.current.values()).map((r) => r.root);
      const hits = raycaster.intersectObjects(targets, true);
      if (hits.length > 0) {
        let obj: THREE.Object3D | null = hits[0].object;
        while (obj) {
          if (obj.userData.patchId) {
            latestProps.current.onSelectPatch(obj.userData.patchId as string);
            break;
          }
          obj = obj.parent;
        }
      }
    };
    renderer.domElement.addEventListener("pointerdown", handlePointerDown);
    renderer.domElement.addEventListener("pointerup", handlePointerUp);

    const resizeObserver = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const w = Math.max(entry.contentRect.width, 1);
        const h = Math.max(entry.contentRect.height, 1);
        camera.aspect = w / h;
        camera.updateProjectionMatrix();
        renderer.setSize(w, h, false);
        renderer.domElement.style.width = "100%";
        renderer.domElement.style.height = "100%";
      }
    });
    resizeObserver.observe(container);

    let rafId = 0;
    let lastTime = performance.now();

    const animate = (now: number) => {
      rafId = requestAnimationFrame(animate);
      const dt = Math.min(Math.max((now - lastTime) / 1000, 0.001), 0.1);
      lastTime = now;
      const timeSec = now * 0.001;

      const {
        fixtures: curFixtures,
        patch: curPatch,
        stage: curStage,
        selectedPatchId: curSel,
        gizmoMode: curMode,
      } = latestProps.current;

      if (fogRef.current) {
        fogRef.current.density = 0.015 + curStage.hazeDensity * 0.045;
      }

      const activeIds = new Set(curPatch.map((p) => p.id));
      let rigsChanged = false;
      for (const [id, rig] of rigsRef.current.entries()) {
        if (!activeIds.has(id)) {
          if (transformControls.object === rig.root) {
            transformControls.detach();
          }
          scene.remove(rig.root);
          rigsRef.current.delete(id);
          rigsChanged = true;
        }
      }

      for (const entry of curPatch) {
        const profile = curFixtures.find((f) => f.id === entry.fixtureId);
        if (!profile) continue;

        let rig = rigsRef.current.get(entry.id);
        if (!rig || rig.fixtureType !== profile.fixtureType) {
          if (rig) {
            if (transformControls.object === rig.root) {
              transformControls.detach();
            }
            scene.remove(rig.root);
          }
          rig = createFixtureRig(entry.id, profile.fixtureType);
          rigsRef.current.set(entry.id, rig);
          scene.add(rig.root);
          rigsChanged = true;
        }

        // Preserve live gizmo ownership while user is actively dragging this fixture
        if (!(isDraggingRef.current && entry.id === curSel)) {
          rig.root.position.set(entry.position[0], entry.position[1], entry.position[2]);
          rig.root.rotation.set(
            THREE.MathUtils.degToRad(entry.rotation[0]),
            THREE.MathUtils.degToRad(entry.rotation[1]),
            THREE.MathUtils.degToRad(entry.rotation[2]),
          );
        }
        rig.selectRing.visible = entry.id === curSel;

        // Decode actual DMX universe bytes for this fixture
        const universeBuf = dmxRef.current.get(entry.universe);
        const decoded = decodeFixtureFromDmx(universeBuf, entry, profile);

        // Strobe & Shutter evaluation
        let strobeGate = 1.0;
        if (!decoded.shutterOpen) {
          strobeGate = 0.0;
        } else if (decoded.strobeHz > 0.05) {
          const cycle = (timeSec * decoded.strobeHz) % 1.0;
          strobeGate = cycle < 0.28 ? 1.0 : 0.0;
        }
        const effectiveDimmer = decoded.dimmer * strobeGate;
        const [r, g, b] = decoded.color;

        if (rig.fixtureType === "movingHead") {
          if (!rig.initialized) {
            rig.currentPanDeg = decoded.panDeg;
            rig.currentTiltDeg = decoded.tiltDeg;
            rig.initialized = true;
          } else {
            rig.currentPanDeg = stepTowards(
              rig.currentPanDeg,
              decoded.panDeg,
              Math.max(profile.physical.panSpeedDegPerSec, 1) * dt,
            );
            rig.currentTiltDeg = stepTowards(
              rig.currentTiltDeg,
              decoded.tiltDeg,
              Math.max(profile.physical.tiltSpeedDegPerSec, 1) * dt,
            );
          }
          rig.yoke.rotation.y = -THREE.MathUtils.degToRad(rig.currentPanDeg);
          rig.head.rotation.x = THREE.MathUtils.degToRad(rig.currentTiltDeg);

          const halfRad = THREE.MathUtils.degToRad(Math.max(decoded.beamAngleDeg, 2) * 0.5);
          const farRadius = LENS_RADIUS + Math.tan(halfRad) * BEAM_LENGTH;
          const mat = rig.beamMats[0];
          mat.uniforms.uFarRadius.value = farRadius;
          mat.uniforms.uColor.value.setRGB(r, g, b);
          mat.uniforms.uIntensity.value = effectiveDimmer;
          mat.uniforms.uHaze.value = curStage.hazeDensity;
          mat.uniforms.uTime.value = timeSec;
          rig.beamMeshes[0].visible = effectiveDimmer > 0.002;

          if (rig.spotLight) {
            rig.spotLight.color.setRGB(r, g, b);
            rig.spotLight.intensity = effectiveDimmer * (profile.physical.maxLumens / 220.0);
            rig.spotLight.angle = Math.min(halfRad * 1.15, Math.PI * 0.45);
          }
        } else if (rig.fixtureType === "staticLight" || rig.fixtureType === "lightBar") {
          const halfRad = THREE.MathUtils.degToRad(Math.max(decoded.beamAngleDeg, 5) * 0.5);
          const farRadius = 0.09 + Math.tan(halfRad) * 6.2;
          const mat = rig.beamMats[0];
          mat.uniforms.uFarRadius.value = farRadius;
          mat.uniforms.uColor.value.setRGB(r, g, b);
          mat.uniforms.uIntensity.value = effectiveDimmer * 0.72;
          mat.uniforms.uHaze.value = curStage.hazeDensity;
          mat.uniforms.uTime.value = timeSec;
          rig.beamMeshes[0].visible = effectiveDimmer > 0.002;

          if (rig.spotLight) {
            rig.spotLight.color.setRGB(r, g, b);
            rig.spotLight.intensity = effectiveDimmer * (profile.physical.maxLumens / 180.0);
            rig.spotLight.angle = Math.min(halfRad * 1.15, Math.PI * 0.45);
          }
        } else if (rig.fixtureType === "beamEffect") {
          if (rig.spinner && decoded.motorSpeedNorm > 0 && effectiveDimmer > 0.002) {
            rig.spinner.rotation.y += decoded.motorSpeedNorm * 3.8 * dt;
          }
          for (let i = 0; i < rig.beamMats.length; i++) {
            const mat = rig.beamMats[i];
            const tint = i % 3 === 0 ? 1.0 : i % 3 === 1 ? 0.92 : 0.85;
            mat.uniforms.uColor.value.setRGB(r * tint, g * tint, b * tint);
            mat.uniforms.uIntensity.value = effectiveDimmer * 0.85;
            mat.uniforms.uHaze.value = curStage.hazeDensity;
            mat.uniforms.uTime.value = timeSec;
            rig.beamMeshes[i].visible = effectiveDimmer > 0.002;
          }
        } else if (rig.fixtureType === "laser") {
          const halfSpreadRad = THREE.MathUtils.degToRad(
            Math.min(30, Math.max(4, decoded.beamAngleDeg)) * 0.5,
          );
          const xOffsetRad = THREE.MathUtils.degToRad(decoded.panDeg * 0.5);
          const yOffsetRad = THREE.MathUtils.degToRad(decoded.tiltDeg * 0.5);
          const count = rig.beamMeshes.length;

          for (let i = 0; i < count; i++) {
            const frac = count > 1 ? (i / (count - 1)) * 2 - 1 : 0;
            const wave = decoded.laserDynamic ? Math.sin(timeSec * 2.6 + i * 0.7) * 0.055 : 0;
            rig.beamMeshes[i].rotation.z = frac * halfSpreadRad - xOffsetRad;
            rig.beamMeshes[i].rotation.x = yOffsetRad + wave;

            const mat = rig.beamMats[i];
            mat.uniforms.uColor.value.setRGB(r, g, b);
            mat.uniforms.uIntensity.value = effectiveDimmer * 1.15;
            mat.uniforms.uHaze.value = curStage.hazeDensity;
            mat.uniforms.uTime.value = timeSec;
            rig.beamMeshes[i].visible = effectiveDimmer > 0.002;
          }
        }

        const lensBoost = 0.06 + effectiveDimmer * 0.94;
        rig.lensMat.color.setRGB(r * lensBoost, g * lensBoost, b * lensBoost);
      }

      if (rigsChanged && curMode !== "select" && curSel) {
        const selRig = rigsRef.current.get(curSel);
        if (selRig) {
          transformControls.setMode(curMode);
          transformControls.attach(selRig.root);
        }
      }

      controls.update();
      renderer.render(scene, camera);
    };

    rafId = requestAnimationFrame(animate);

    return () => {
      cancelAnimationFrame(rafId);
      resizeObserver.disconnect();
      renderer.domElement.removeEventListener("pointerdown", handlePointerDown);
      renderer.domElement.removeEventListener("pointerup", handlePointerUp);
      transformControls.removeEventListener("dragging-changed", handleDraggingChanged);
      transformControls.removeEventListener("objectChange", handleObjectChange);
      transformControls.detach();
      transformControls.dispose();
      transformControlsRef.current = null;
      disposeGroup(stageGroup);
      stageGroupRef.current = null;
      controls.dispose();
      // Free GPU memory of every fixture rig (geometries/materials are per rig).
      const rigGroup = new THREE.Group();
      for (const rig of rigsRef.current.values()) {
        rigGroup.add(rig.root);
      }
      disposeGroup(rigGroup);
      rigsRef.current.clear();
      renderer.dispose();
      // Release the WebGL context right away so toggling the view off really frees the GPU.
      renderer.forceContextLoss();
      if (renderer.domElement.parentNode === container) {
        container.removeChild(renderer.domElement);
      }
    };
  }, []);

  const handleSnapToTruss = () => {
    if (!selectedEntry) return;
    const { trussY, trussZ } = getStageTrussMetrics(stage);
    onTransformPatch({
      ...selectedEntry,
      position: [selectedEntry.position[0], round2(trussY - 0.12), round2(trussZ)],
      rotation: [180, 0, 0],
    });
  };

  const handleSnapToFloor = () => {
    if (!selectedEntry) return;
    onTransformPatch({
      ...selectedEntry,
      position: [selectedEntry.position[0], 0.14, selectedEntry.position[2]],
      rotation: [0, 0, 0],
    });
  };

  const displayedPos = liveTransform?.position ?? selectedEntry?.position ?? null;
  const displayedRot = liveTransform?.rotation ?? selectedEntry?.rotation ?? null;

  return (
    <div className="relative h-full w-full overflow-hidden bg-[#070709]">
      <div ref={containerRef} className="h-full w-full" />

      {/* Top-Left Status Pills */}
      <div className="pointer-events-none absolute left-3 top-3 flex items-center gap-2">
        <span className="rounded bg-zinc-950/75 px-2 py-0.5 text-[10px] font-medium uppercase tracking-wider text-zinc-400 border border-zinc-800/70 backdrop-blur-xs">
          3D Previz · DMX Loopback
        </span>
        <span className="rounded bg-zinc-950/75 px-2 py-0.5 font-mono text-[10px] text-zinc-500 border border-zinc-800/70 backdrop-blur-xs">
          {Math.round(fps)} Hz
        </span>
        {blackout && (
          <span className="rounded bg-red-500/20 px-2 py-0.5 text-[10px] font-semibold uppercase tracking-wider text-red-400 border border-red-500/40">
            Blackout
          </span>
        )}
      </div>

      {/* Top-Right Camera Presets */}
      <div className="absolute right-3 top-3 flex items-center gap-1 rounded-md bg-zinc-950/75 p-0.5 border border-zinc-800/80 backdrop-blur-xs">
        {onDisable && (
          <Button
            size="xs"
            variant="ghost"
            className="text-[10px]"
            onClick={onDisable}
            title="3D-Ansicht ausschalten (spart GPU/CPU, DMX läuft weiter)"
          >
            <EyeOff className="h-3 w-3" />
            3D aus
          </Button>
        )}
        {(["foh", "stage", "side", "top"] as CameraPreset[]).map((preset) => (
          <Button
            key={preset}
            size="xs"
            variant={activePreset === preset ? "secondary" : "ghost"}
            className="uppercase tracking-wider text-[10px]"
            onClick={() => applyCameraPreset(preset)}
          >
            {preset}
          </Button>
        ))}
      </div>

      {/* Stage Dimensions Popover */}
      {stageEditorOpen && (
        <div className="absolute bottom-14 left-3 z-20 w-60 space-y-2.5 rounded-lg border border-zinc-800 bg-zinc-950/95 p-3 shadow-xl backdrop-blur-sm">
          <div className="flex items-center justify-between">
            <span className="text-[10px] font-semibold uppercase tracking-wider text-zinc-300">
              Bühnenmaße
            </span>
            <span className="font-mono text-[10px] text-zinc-500">
              {stage.widthM.toFixed(1)}×{stage.depthM.toFixed(1)}×{stage.heightM.toFixed(1)}m
            </span>
          </div>

          <div className="space-y-1">
            <div className="flex justify-between text-[11px] text-zinc-400">
              <span>Breite (X)</span>
              <span className="font-mono text-zinc-300">{stage.widthM.toFixed(1)} m</span>
            </div>
            <Slider
              min={4}
              max={24}
              step={0.5}
              value={[stage.widthM]}
              onValueChange={([widthM]) => onUpdateStage({ ...stage, widthM })}
            />
          </div>

          <div className="space-y-1">
            <div className="flex justify-between text-[11px] text-zinc-400">
              <span>Tiefe (Z)</span>
              <span className="font-mono text-zinc-300">{stage.depthM.toFixed(1)} m</span>
            </div>
            <Slider
              min={4}
              max={20}
              step={0.5}
              value={[stage.depthM]}
              onValueChange={([depthM]) => onUpdateStage({ ...stage, depthM })}
            />
          </div>

          <div className="space-y-1">
            <div className="flex justify-between text-[11px] text-zinc-400">
              <span>Höhe / Truss (Y)</span>
              <span className="font-mono text-zinc-300">{stage.heightM.toFixed(1)} m</span>
            </div>
            <Slider
              min={2.5}
              max={10}
              step={0.1}
              value={[stage.heightM]}
              onValueChange={([heightM]) => onUpdateStage({ ...stage, heightM })}
            />
          </div>

          <div className="space-y-1">
            <div className="flex justify-between text-[11px] text-zinc-400">
              <span>Haze / Nebel</span>
              <span className="font-mono text-zinc-300">
                {Math.round(stage.hazeDensity * 100)}%
              </span>
            </div>
            <Slider
              accent="amber"
              min={0}
              max={1}
              step={0.02}
              value={[stage.hazeDensity]}
              onValueChange={([hazeDensity]) => onUpdateStage({ ...stage, hazeDensity })}
            />
          </div>
        </div>
      )}

      {/* Bottom-Left 3D Stage Editor Toolbar */}
      <div className="absolute bottom-3 left-3 flex flex-wrap items-center gap-1.5">
        <div className="flex items-center gap-0.5 rounded-md border border-zinc-800/80 bg-zinc-950/85 p-0.5 backdrop-blur-xs">
          <Button
            size="xs"
            variant={gizmoMode === "select" ? "active" : "ghost"}
            onClick={() => setGizmoMode("select")}
            title="Auswahl-Modus (Q / Esc)"
          >
            <MousePointer2 className="h-3 w-3" />
            <span className="hidden sm:inline">Auswahl</span>
          </Button>
          <Button
            size="xs"
            variant={gizmoMode === "translate" ? "active" : "ghost"}
            onClick={() => setGizmoMode("translate")}
            title="Fixture verschieben (W / G)"
          >
            <Move className="h-3 w-3" />
            <span className="hidden sm:inline">Bewegen</span>
          </Button>
          <Button
            size="xs"
            variant={gizmoMode === "rotate" ? "active" : "ghost"}
            onClick={() => setGizmoMode("rotate")}
            title="Fixture drehen (R)"
          >
            <RotateCw className="h-3 w-3" />
            <span className="hidden sm:inline">Drehen</span>
          </Button>

          <div className="mx-0.5 h-4 w-px bg-zinc-800" />

          <Button
            size="xs"
            variant={snapEnabled ? "secondary" : "ghost"}
            onClick={() => setSnapEnabled((v) => !v)}
            title={
              snapEnabled
                ? "Raster aktiv (0,25 m / 15°) – klicken zum Deaktivieren"
                : "Raster aus (frei bewegen)"
            }
          >
            <Magnet className={`h-3 w-3 ${snapEnabled ? "text-amber-400" : ""}`} />
            <span className="hidden md:inline">Snap</span>
          </Button>

          <Button
            size="xs"
            variant={stageEditorOpen ? "active" : "ghost"}
            onClick={() => setStageEditorOpen((v) => !v)}
            title="Bühnenmaße & Nebel anpassen"
          >
            <Box className="h-3 w-3" />
            <span className="hidden md:inline">Bühne</span>
          </Button>
        </div>

        {/* Selected Fixture Transform Readout & Quick Truss/Floor Snap */}
        {selectedEntry && gizmoMode !== "select" && displayedPos && displayedRot && (
          <div className="flex items-center gap-2 rounded-md border border-zinc-800/80 bg-zinc-950/85 px-2 py-0.5 text-[10px] text-zinc-300 backdrop-blur-xs">
            <span className="max-w-[110px] truncate font-medium text-amber-300">
              {selectedEntry.name}
            </span>
            <span className="font-mono text-zinc-400 tabular-nums">
              {gizmoMode === "translate"
                ? `X ${displayedPos[0].toFixed(2)} · Y ${displayedPos[1].toFixed(2)} · Z ${displayedPos[2].toFixed(2)}m${
                    Math.abs(displayedRot[1]) >= 0.5 ? ` · Ry ${displayedRot[1].toFixed(0)}°` : ""
                  }`
                : `Rx ${displayedRot[0].toFixed(0)}° · Ry ${displayedRot[1].toFixed(0)}° · Rz ${displayedRot[2].toFixed(0)}°`}
            </span>
            <div className="flex items-center gap-0.5 border-l border-zinc-800 pl-1.5">
              <Button
                size="xs"
                variant="ghost"
                onClick={handleSnapToTruss}
                title="Fixture hängend an Back-Truss ausrichten"
                className="h-5 px-1.5 text-[10px]"
              >
                <ArrowUpToLine className="h-3 w-3" />
                Truss
              </Button>
              <Button
                size="xs"
                variant="ghost"
                onClick={handleSnapToFloor}
                title="Fixture stehend auf Boden absetzen"
                className="h-5 px-1.5 text-[10px]"
              >
                <ArrowDownToLine className="h-3 w-3" />
                Boden
              </Button>
            </div>
          </div>
        )}
      </div>
    </div>
  );
}
