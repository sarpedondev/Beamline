import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { FixtureProfile, FixtureType, PatchEntry, StageConfig } from "../../types/beamline";
import { decodeFixtureFromDmx } from "../../lib/dmxDecoder";
import { Button } from "../ui/button";

interface StageVisualizerProps {
  fixtures: FixtureProfile[];
  patch: PatchEntry[];
  stage: StageConfig;
  selectedPatchId: string | null;
  onSelectPatch: (id: string) => void;
  dmxRef: React.MutableRefObject<Map<number, Uint8Array>>;
  blackout: boolean;
  fps: number;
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

const CAMERA_PRESETS: Record<
  CameraPreset,
  { pos: [number, number, number]; target: [number, number, number] }
> = {
  foh: { pos: [0, 3.2, 8.2], target: [0, 1.5, -0.8] },
  top: { pos: [0, 12.0, 0.01], target: [0, 0, -0.8] },
  side: { pos: [8.8, 2.8, 1.0], target: [0, 1.6, -1.0] },
  stage: { pos: [-4.6, 2.2, 5.0], target: [0, 1.5, -1.2] },
};

export function StageVisualizer({
  fixtures,
  patch,
  stage,
  selectedPatchId,
  onSelectPatch,
  dmxRef,
  blackout,
  fps,
}: StageVisualizerProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);
  const rigsRef = useRef<Map<string, FixtureRig>>(new Map());
  const sceneRef = useRef<THREE.Scene | null>(null);
  const cameraRef = useRef<THREE.PerspectiveCamera | null>(null);
  const controlsRef = useRef<OrbitControls | null>(null);
  const fogRef = useRef<THREE.FogExp2 | null>(null);

  const latestProps = useRef({ fixtures, patch, stage, selectedPatchId });
  latestProps.current = { fixtures, patch, stage, selectedPatchId };

  const [activePreset, setActivePreset] = useState<CameraPreset>("foh");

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
      60,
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
    controls.minDistance = 2.0;
    controls.maxDistance = 24.0;
    controls.target.set(...CAMERA_PRESETS.foh.target);
    controls.update();
    controlsRef.current = controls;

    // Subtle venue lighting
    scene.add(new THREE.AmbientLight(0x9ca3af, 0.24));
    const keyRim = new THREE.DirectionalLight(0xcbd5e1, 0.35);
    keyRim.position.set(4, 8, 6);
    scene.add(keyRim);

    // Stage floor
    const floor = new THREE.Mesh(
      new THREE.PlaneGeometry(14, 10),
      new THREE.MeshStandardMaterial({
        color: 0x0e0e12,
        roughness: 0.62,
        metalness: 0.28,
      }),
    );
    floor.rotation.x = -Math.PI / 2;
    scene.add(floor);

    const grid = new THREE.GridHelper(14, 28, 0x27272a, 0x18181b);
    grid.position.y = 0.002;
    scene.add(grid);

    // Back truss rig
    const trussMat = new THREE.MeshStandardMaterial({
      color: 0x3f3f46,
      roughness: 0.35,
      metalness: 0.85,
    });
    const trussGroup = new THREE.Group();
    const trussWidth = 8.4;
    const trussY = 4.32;
    const trussZ = -1.8;

    for (const dy of [-0.09, 0.09]) {
      for (const dz of [-0.09, 0.09]) {
        const bar = new THREE.Mesh(
          new THREE.CylinderGeometry(0.018, 0.018, trussWidth, 8),
          trussMat,
        );
        bar.rotation.z = Math.PI / 2;
        bar.position.set(0, trussY + dy, trussZ + dz);
        trussGroup.add(bar);
      }
    }
    for (const sx of [-trussWidth / 2, trussWidth / 2]) {
      const tower = new THREE.Mesh(
        new THREE.BoxGeometry(0.18, trussY, 0.18),
        new THREE.MeshStandardMaterial({
          color: 0x222228,
          roughness: 0.45,
          metalness: 0.75,
        }),
      );
      tower.position.set(sx, trussY / 2, trussZ);
      trussGroup.add(tower);
    }
    scene.add(trussGroup);

    // Click-to-select fixture
    const raycaster = new THREE.Raycaster();
    const pointer = new THREE.Vector2();
    let pointerDownPos = { x: 0, y: 0 };

    const handlePointerDown = (e: PointerEvent) => {
      pointerDownPos = { x: e.clientX, y: e.clientY };
    };
    const handlePointerUp = (e: PointerEvent) => {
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
            onSelectPatch(obj.userData.patchId as string);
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

      const { fixtures: curFixtures, patch: curPatch, stage: curStage, selectedPatchId: curSel } =
        latestProps.current;

      if (fogRef.current) {
        fogRef.current.density = 0.015 + curStage.hazeDensity * 0.045;
      }

      const activeIds = new Set(curPatch.map((p) => p.id));
      for (const [id, rig] of rigsRef.current.entries()) {
        if (!activeIds.has(id)) {
          scene.remove(rig.root);
          rigsRef.current.delete(id);
        }
      }

      for (const entry of curPatch) {
        const profile = curFixtures.find((f) => f.id === entry.fixtureId);
        if (!profile) continue;

        let rig = rigsRef.current.get(entry.id);
        if (!rig || rig.fixtureType !== profile.fixtureType) {
          if (rig) scene.remove(rig.root);
          rig = createFixtureRig(entry.id, profile.fixtureType);
          rigsRef.current.set(entry.id, rig);
          scene.add(rig.root);
        }

        rig.root.position.set(entry.position[0], entry.position[1], entry.position[2]);
        rig.root.rotation.set(
          THREE.MathUtils.degToRad(entry.rotation[0]),
          THREE.MathUtils.degToRad(entry.rotation[1]),
          THREE.MathUtils.degToRad(entry.rotation[2]),
        );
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
          rig.yoke.rotation.y = THREE.MathUtils.degToRad(rig.currentPanDeg);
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
            // Up to ~50 RPM (~5.2 rad/s)
            rig.spinner.rotation.y += decoded.motorSpeedNorm * 3.8 * dt;
          }
          for (let i = 0; i < rig.beamMats.length; i++) {
            const mat = rig.beamMats[i];
            // Slight warm/cool prism tint per facet while honoring DMX RGB
            const tint = i % 3 === 0 ? 1.0 : i % 3 === 1 ? 0.92 : 0.85;
            mat.uniforms.uColor.value.setRGB(r * tint, g * tint, b * tint);
            mat.uniforms.uIntensity.value = effectiveDimmer * 0.85;
            mat.uniforms.uHaze.value = curStage.hazeDensity;
            mat.uniforms.uTime.value = timeSec;
            rig.beamMeshes[i].visible = effectiveDimmer > 0.002;
          }
        } else if (rig.fixtureType === "laser") {
          // Animated 30° max scan fan steered by X/Y pan/tilt and spread by Zoom
          const halfSpreadRad = THREE.MathUtils.degToRad(
            Math.min(30, Math.max(4, decoded.beamAngleDeg)) * 0.5,
          );
          const xOffsetRad = THREE.MathUtils.degToRad(decoded.panDeg * 0.5);
          const yOffsetRad = THREE.MathUtils.degToRad(decoded.tiltDeg * 0.5);
          const count = rig.beamMeshes.length;

          for (let i = 0; i < count; i++) {
            const frac = count > 1 ? (i / (count - 1)) * 2 - 1 : 0;
            const wave = Math.sin(timeSec * 2.6 + i * 0.7) * 0.055;
            rig.beamMeshes[i].rotation.z = frac * halfSpreadRad + xOffsetRad;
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

      controls.update();
      renderer.render(scene, camera);
    };

    rafId = requestAnimationFrame(animate);

    return () => {
      cancelAnimationFrame(rafId);
      resizeObserver.disconnect();
      renderer.domElement.removeEventListener("pointerdown", handlePointerDown);
      renderer.domElement.removeEventListener("pointerup", handlePointerUp);
      controls.dispose();
      renderer.dispose();
      rigsRef.current.clear();
      if (renderer.domElement.parentNode === container) {
        container.removeChild(renderer.domElement);
      }
    };
  }, []);

  return (
    <div className="relative h-full w-full overflow-hidden bg-[#070709]">
      <div ref={containerRef} className="h-full w-full" />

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

      <div className="absolute right-3 top-3 flex items-center gap-1 rounded-md bg-zinc-950/75 p-0.5 border border-zinc-800/80 backdrop-blur-xs">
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
    </div>
  );
}
