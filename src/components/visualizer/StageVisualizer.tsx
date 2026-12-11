import { useEffect, useRef, useState } from "react";
import * as THREE from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import type { FixtureProfile, PatchEntry, StageConfig } from "../../types/beamline";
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
  root: THREE.Group;
  yoke: THREE.Group;
  head: THREE.Group;
  lensMat: THREE.MeshBasicMaterial;
  beamMesh: THREE.Mesh;
  beamMat: THREE.ShaderMaterial;
  spotLight: THREE.SpotLight;
  spotTarget: THREE.Object3D;
  selectRing: THREE.Mesh;
  currentPanDeg: number;
  currentTiltDeg: number;
  initialized: boolean;
}

const BEAM_LENGTH = 10.5;
const LENS_RADIUS = 0.065;

const BEAM_VERTEX_SHADER = /* glsl */ `
  uniform float uFarRadius;

  varying vec3 vNormalView;
  varying vec3 vViewPos;
  varying vec2 vUv;
  varying vec3 vWorldPos;

  void main() {
    vUv = uv;
    float spread = mix(1.0, uFarRadius / 0.065, uv.y);
    vec3 pos = vec3(position.x * spread, position.y, position.z * spread);

    // Adjust surface normal for cone slope
    float slope = (uFarRadius - 0.065) / 10.5;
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

    // vUv.y goes 0 at lens -> 1 at far end
    float distAlong = 1.0 - vUv.y;
    float axialFade = pow(clamp(distAlong, 0.0, 1.0), 1.65);

    // Soft Fresnel edge falloff so cone edges never look polygonal
    vec3 N = normalize(vNormalView);
    vec3 V = normalize(vViewPos);
    float fresnel = pow(abs(dot(N, V)), 1.75);

    // Soft fade right at the lens origin to avoid harsh seam
    float nearFade = smoothstep(0.0, 0.04, vUv.y);

    // Gentle drifting haze wisps
    float n1 = noise(vWorldPos * 0.65 + vec3(uTime * 0.08, -uTime * 0.05, uTime * 0.04));
    float n2 = noise(vWorldPos * 1.45 - vec3(uTime * 0.05, uTime * 0.06, 0.0));
    float hazeMod = mix(0.75, 1.25, n1 * 0.65 + n2 * 0.35);

    float alpha = axialFade * fresnel * nearFade * uIntensity * (0.12 + uHaze * 0.34) * hazeMod;
    vec3 col = uColor * (1.1 + axialFade * 0.65);

    gl_FragColor = vec4(col, clamp(alpha, 0.0, 0.85));
  }
`;

function createMovingHeadRig(patchId: string): FixtureRig {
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

  // Base housing + truss clamp
  const base = new THREE.Mesh(new THREE.BoxGeometry(0.28, 0.1, 0.24), bodyMat);
  base.position.set(0, 0.05, 0);
  root.add(base);

  const clamp = new THREE.Mesh(new THREE.CylinderGeometry(0.03, 0.03, 0.08, 12), accentMat);
  clamp.position.set(0, -0.02, 0);
  root.add(clamp);

  // Subtle selection indicator ring around base
  const selectRing = new THREE.Mesh(
    new THREE.RingGeometry(0.2, 0.23, 32),
    new THREE.MeshBasicMaterial({
      color: 0xf59e0b,
      side: THREE.DoubleSide,
      transparent: true,
      opacity: 0.85,
    }),
  );
  selectRing.rotation.x = Math.PI / 2;
  selectRing.position.set(0, 0.01, 0);
  selectRing.visible = false;
  root.add(selectRing);

  // Yoke (rotates on local Y for Pan)
  const yoke = new THREE.Group();
  yoke.position.set(0, 0.1, 0);
  root.add(yoke);

  const yokeCross = new THREE.Mesh(new THREE.BoxGeometry(0.26, 0.04, 0.09), accentMat);
  yokeCross.position.set(0, 0.02, 0);
  yoke.add(yokeCross);

  const armGeo = new THREE.BoxGeometry(0.045, 0.24, 0.075);
  const armLeft = new THREE.Mesh(armGeo, bodyMat);
  armLeft.position.set(-0.115, 0.14, 0);
  yoke.add(armLeft);

  const armRight = new THREE.Mesh(armGeo, bodyMat);
  armRight.position.set(0.115, 0.14, 0);
  yoke.add(armRight);

  // Head (rotates on local X for Tilt, beam fires along local +Y)
  const head = new THREE.Group();
  head.position.set(0, 0.23, 0);
  yoke.add(head);

  const headHousing = new THREE.Mesh(
    new THREE.CylinderGeometry(0.082, 0.095, 0.22, 20),
    bodyMat,
  );
  headHousing.position.set(0, 0.01, 0);
  head.add(headHousing);

  const lensMat = new THREE.MeshBasicMaterial({ color: 0xffffff });
  const lens = new THREE.Mesh(new THREE.CircleGeometry(LENS_RADIUS, 24), lensMat);
  lens.rotation.x = -Math.PI / 2;
  lens.position.set(0, 0.122, 0);
  head.add(lens);

  // Volumetric light cone geometry (uniform lens radius, expanded dynamically in vertex shader)
  const coneGeo = new THREE.CylinderGeometry(LENS_RADIUS, LENS_RADIUS, BEAM_LENGTH, 40, 1, true);
  coneGeo.translate(0, BEAM_LENGTH * 0.5 + 0.122, 0);

  const beamMat = new THREE.ShaderMaterial({
    vertexShader: BEAM_VERTEX_SHADER,
    fragmentShader: BEAM_FRAGMENT_SHADER,
    uniforms: {
      uColor: { value: new THREE.Color(0x66ccff) },
      uIntensity: { value: 0.0 },
      uHaze: { value: 0.45 },
      uTime: { value: 0.0 },
      uFarRadius: { value: 1.6 },
    },
    transparent: true,
    depthWrite: false,
    blending: THREE.AdditiveBlending,
    side: THREE.DoubleSide,
  });

  const beamMesh = new THREE.Mesh(coneGeo, beamMat);
  head.add(beamMesh);

  // Real SpotLight for stage floor pool illumination
  const spotLight = new THREE.SpotLight(0xffffff, 0, 16, Math.PI / 10, 0.55, 1.5);
  spotLight.position.set(0, 0.13, 0);
  const spotTarget = new THREE.Object3D();
  spotTarget.position.set(0, 5.0, 0);
  head.add(spotLight);
  head.add(spotTarget);
  spotLight.target = spotTarget;

  return {
    patchId,
    root,
    yoke,
    head,
    lensMat,
    beamMesh,
    beamMat,
    spotLight,
    spotTarget,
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

const CAMERA_PRESETS: Record<CameraPreset, { pos: [number, number, number]; target: [number, number, number] }> = {
  foh: { pos: [0, 3.2, 7.6], target: [0, 1.4, -0.5] },
  top: { pos: [0, 11.5, 0.01], target: [0, 0, -0.4] },
  side: { pos: [8.2, 2.8, 1.0], target: [0, 1.6, -0.6] },
  stage: { pos: [-4.2, 2.2, 4.6], target: [0, 1.5, -1.0] },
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

  // Latest props in refs so the 60fps loop never recreates the WebGL context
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
    controls.maxDistance = 22.0;
    controls.target.set(...CAMERA_PRESETS.foh.target);
    controls.update();
    controlsRef.current = controls;

    // Subtle venue lighting so truss & fixture bodies stay legible during blackout
    const ambient = new THREE.AmbientLight(0x9ca3af, 0.24);
    scene.add(ambient);
    const keyRim = new THREE.DirectionalLight(0xcbd5e1, 0.35);
    keyRim.position.set(4, 8, 6);
    scene.add(keyRim);

    // Stage floor
    const floorMat = new THREE.MeshStandardMaterial({
      color: 0x0e0e12,
      roughness: 0.62,
      metalness: 0.28,
    });
    const floor = new THREE.Mesh(new THREE.PlaneGeometry(14, 10), floorMat);
    floor.rotation.x = -Math.PI / 2;
    scene.add(floor);

    // Architectural grid
    const grid = new THREE.GridHelper(14, 28, 0x27272a, 0x18181b);
    grid.position.y = 0.002;
    scene.add(grid);

    // Back truss rig (clean aluminum tubes)
    const trussMat = new THREE.MeshStandardMaterial({
      color: 0x3f3f46,
      roughness: 0.35,
      metalness: 0.85,
    });
    const trussGroup = new THREE.Group();
    const trussWidth = 8.4;
    const trussY = 4.32;
    const trussZ = -1.8;

    // Horizontal top & bottom truss chords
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
    // Two vertical side towers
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

    // Click-to-select fixture via raycasting
    const raycaster = new THREE.Raycaster();
    const pointer = new THREE.Vector2();
    let pointerDownPos = { x: 0, y: 0 };

    const handlePointerDown = (e: PointerEvent) => {
      pointerDownPos = { x: e.clientX, y: e.clientY };
    };
    const handlePointerUp = (e: PointerEvent) => {
      const dist = Math.hypot(e.clientX - pointerDownPos.x, e.clientY - pointerDownPos.y);
      if (dist > 6) return;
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

    // Crisp resize handling (prevents Hyprland tiling distortion)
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

    // 60 FPS Render Loop reading strictly from live decoded DMX bytes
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

      // Sync patched fixtures into Three.js rigs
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
        if (!rig) {
          rig = createMovingHeadRig(entry.id);
          rigsRef.current.set(entry.id, rig);
          scene.add(rig.root);
        }

        // Apply 3D stage transform from patch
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

        // Apply physical pan/tilt angular speed inertia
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

        // Compute effective brightness including shutter & strobe oscillator
        let strobeGate = 1.0;
        if (!decoded.shutterOpen) {
          strobeGate = 0.0;
        } else if (decoded.strobeHz > 0.05) {
          const cycle = (timeSec * decoded.strobeHz) % 1.0;
          strobeGate = cycle < 0.28 ? 1.0 : 0.0;
        }
        const effectiveDimmer = decoded.dimmer * strobeGate;

        const r = decoded.color[0];
        const g = decoded.color[1];
        const b = decoded.color[2];

        // Update volumetric cone spread from decoded beam angle
        const halfRad = THREE.MathUtils.degToRad(Math.max(decoded.beamAngleDeg, 2) * 0.5);
        const farRadius = LENS_RADIUS + Math.tan(halfRad) * BEAM_LENGTH;
        rig.beamMat.uniforms.uFarRadius.value = farRadius;

        rig.beamMat.uniforms.uColor.value.setRGB(r, g, b);
        rig.beamMat.uniforms.uIntensity.value = effectiveDimmer;
        rig.beamMat.uniforms.uHaze.value = curStage.hazeDensity;
        rig.beamMat.uniforms.uTime.value = timeSec;
        rig.beamMesh.visible = effectiveDimmer > 0.002;

        // Update lens emissive glow
        const lensBoost = 0.06 + effectiveDimmer * 0.94;
        rig.lensMat.color.setRGB(r * lensBoost, g * lensBoost, b * lensBoost);

        // Update floor pool SpotLight
        rig.spotLight.color.setRGB(r, g, b);
        rig.spotLight.intensity = effectiveDimmer * (profile.physical.maxLumens / 220.0);
        rig.spotLight.angle = Math.min(halfRad * 1.15, Math.PI * 0.45);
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

      {/* Top-left subtle viewport info */}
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

      {/* Top-right minimal camera presets */}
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
