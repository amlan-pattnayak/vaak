import { useEffect, useRef } from "react";
import * as THREE from "three";

const VERTEX_SHADER = /* glsl */ `
  uniform float uTime;
  uniform float uEnergy;
  uniform vec2 uPointer;

  varying vec2 vUv;
  varying float vElev;
  varying float vFade;

  void main() {
    vUv = uv;
    vec3 pos = position;

    // Taper cleanly toward edges so the wave floats in space
    float xNorm = pos.x / 13.0;
    float zNorm = pos.y / 4.5;
    float radialFade = exp(-xNorm * xNorm * 2.1) * exp(-zNorm * zNorm * 1.9);

    // Distance from pointer in plane space for tactile hover ripple
    vec2 pSpace = vec2(uPointer.x * 9.0, uPointer.y * 3.2);
    float dPtr = length(pos.xy - pSpace);
    float ptrRipple = sin(dPtr * 2.6 - uTime * 4.5) * exp(-dPtr * 0.42) * 0.48;

    // Layered acoustic harmonics (fundamental + voice formants)
    float w1 = sin(pos.x * 0.62 - uTime * 1.85 + pos.y * 0.55) * 0.68;
    float w2 = sin(pos.x * 1.38 + uTime * 2.55 - pos.y * 0.9) * 0.34;
    float w3 = cos(pos.x * 2.45 - uTime * 3.4 + pos.y * 1.3) * 0.16;

    float amp = 0.72 + uEnergy * 1.45;
    float elev = (w1 + w2 + w3) * amp * radialFade + ptrRipple * radialFade;

    pos.z += elev;
    vElev = elev;
    vFade = radialFade;

    gl_Position = projectionMatrix * modelViewMatrix * vec4(pos, 1.0);
  }
`;

const FRAGMENT_SHADER = /* glsl */ `
  uniform float uTime;
  uniform float uEnergy;

  varying vec2 vUv;
  varying float vElev;
  varying float vFade;

  void main() {
    // Crisp anti-aliased horizontal scanlines (studio oscilloscope strata)
    float rows = 30.0;
    float rowCoord = vUv.y * rows;
    float rowDist = abs(fract(rowCoord - 0.5) - 0.5) / max(fwidth(rowCoord), 0.0001);
    float rowLine = 1.0 - smoothstep(0.0, 1.35, rowDist);

    // Subtle elevation contour rings on high peaks
    float contourCoord = vElev * 4.2;
    float contourDist = abs(fract(contourCoord - 0.5) - 0.5) / max(fwidth(contourCoord), 0.0001);
    float contourLine = (1.0 - smoothstep(0.0, 1.25, contourDist)) * smoothstep(0.18, 0.9, abs(vElev));

    // Subtle vertical frequency ticks
    float cols = 72.0;
    float colCoord = vUv.x * cols;
    float colDist = abs(fract(colCoord - 0.5) - 0.5) / max(fwidth(colCoord), 0.0001);
    float colTick = (1.0 - smoothstep(0.0, 1.1, colDist)) * 0.14;

    float hNorm = clamp((vElev + 0.7) / 1.9, 0.0, 1.0);
    vec3 baseCol = vec3(0.32, 0.35, 0.40);      // cool graphite
    vec3 midCol  = vec3(0.235, 0.796, 0.420);   // #3ccb6b studio green
    vec3 peakCol = vec3(0.95, 0.96, 0.97);      // crisp ivory crest
    vec3 hotCol  = vec3(0.949, 0.275, 0.227);   // #f2463a tally peak

    vec3 col = mix(baseCol, midCol, smoothstep(0.32, 0.72, hNorm));
    col = mix(col, peakCol, smoothstep(0.72, 0.92, hNorm));
    col = mix(col, hotCol, smoothstep(0.88, 1.0, hNorm) * (0.4 + uEnergy * 0.6));

    float lineMask = max(rowLine * 0.92, contourLine * 0.55) + colTick * rowLine;
    // Soft luminous surface sheen beneath the scanlines
    float surfaceGlow = smoothstep(0.15, 0.95, hNorm) * 0.14;

    float alpha = (lineMask + surfaceGlow) * vFade * 0.95;
    if (alpha < 0.01) discard;

    gl_FragColor = vec4(col, alpha);
  }
`;

/**
 * Custom GLSL ShaderMaterial 3D acoustic oscilloscope surface in Three.js.
 * Renders anti-aliased wave strata with spring-damped speech energy and tactile hover ripples.
 */
export function AcousticField({
  energy = 0.2,
  className = "",
}: {
  energy?: number;
  className?: string;
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  const energyRef = useRef(energy);
  energyRef.current = energy;

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;

    const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;

    const scene = new THREE.Scene();
    const camera = new THREE.PerspectiveCamera(
      36,
      host.clientWidth / Math.max(1, host.clientHeight),
      0.1,
      100
    );
    camera.position.set(0, -6.2, 8.6);
    camera.lookAt(0, 0.3, 0);

    const renderer = new THREE.WebGLRenderer({
      alpha: true,
      antialias: true,
      powerPreference: "high-performance",
    });
    renderer.setPixelRatio(Math.min(window.devicePixelRatio || 1, 2));
    renderer.setSize(host.clientWidth, host.clientHeight);
    host.appendChild(renderer.domElement);

    const geometry = new THREE.PlaneGeometry(26, 9, 180, 56);
    const uniforms = {
      uTime: { value: 0 },
      uEnergy: { value: 0.25 },
      uPointer: { value: new THREE.Vector2(0, 0) },
    };

    const material = new THREE.ShaderMaterial({
      vertexShader: VERTEX_SHADER,
      fragmentShader: FRAGMENT_SHADER,
      uniforms,
      transparent: true,
      depthWrite: false,
      side: THREE.DoubleSide,
    });

    const mesh = new THREE.Mesh(geometry, material);
    mesh.rotation.x = -0.18;
    scene.add(mesh);

    const ptrTarget = new THREE.Vector2(0, 0);
    const ptrCurr = new THREE.Vector2(0, 0);
    let hoverBoost = 0;

    const onMove = (e: PointerEvent) => {
      const rect = host.getBoundingClientRect();
      const inside =
        e.clientX >= rect.left &&
        e.clientX <= rect.right &&
        e.clientY >= rect.top &&
        e.clientY <= rect.bottom;
      if (inside) {
        ptrTarget.x = ((e.clientX - rect.left) / Math.max(1, rect.width)) * 2 - 1;
        ptrTarget.y = -(((e.clientY - rect.top) / Math.max(1, rect.height)) * 2 - 1);
        hoverBoost = 0.28;
      } else {
        hoverBoost = 0;
      }
    };
    window.addEventListener("pointermove", onMove, { passive: true });

    const ro = new ResizeObserver(() => {
      const w = host.clientWidth;
      const h = Math.max(1, host.clientHeight);
      camera.aspect = w / h;
      camera.updateProjectionMatrix();
      renderer.setSize(w, h);
    });
    ro.observe(host);

    let smoothEnergy = 0.25;
    let energyVel = 0;
    let raf = 0;
    const clock = new THREE.Clock();

    const animate = () => {
      const dt = Math.min(clock.getDelta(), 0.05);
      uniforms.uTime.value = clock.getElapsedTime();

      const target = Math.max(0.22, energyRef.current + hoverBoost);
      const force = (target - smoothEnergy) * 26.0;
      energyVel = (energyVel + force * dt) * Math.exp(-7.2 * dt);
      smoothEnergy = Math.max(0.18, smoothEnergy + energyVel * dt);
      uniforms.uEnergy.value = smoothEnergy;

      ptrCurr.lerp(ptrTarget, 0.08);
      uniforms.uPointer.value.copy(ptrCurr);

      mesh.rotation.z = ptrCurr.x * 0.05;
      mesh.rotation.x = -0.18 + ptrCurr.y * 0.04;

      renderer.render(scene, camera);
      if (!reducedMotion) {
        raf = requestAnimationFrame(animate);
      }
    };

    animate();

    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("pointermove", onMove);
      ro.disconnect();
      geometry.dispose();
      material.dispose();
      renderer.dispose();
      if (renderer.domElement.parentNode === host) {
        host.removeChild(renderer.domElement);
      }
    };
  }, []);

  return <div ref={hostRef} aria-hidden="true" className={className} />;
}
