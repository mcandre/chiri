(() => {
  // ==========================================
  // CONFIGURATION
  // ==========================================
  const SPAWN_DURATION_SECONDS = 2; // 'n' seconds: spawns stop after this time
  const PETALS_PER_SECOND = 12;     // Density scales automatically with 'n'
  const MAX_TOTAL_PETALS = 8;       // Hard cap on total spawned petals
  const PETAL_IMAGE_SRC = "favicon.png";

  // Horizontal hotspot around center (0 = tight center, 1 = full screen width)
  const CENTER_SPREAD = 0.45;
  // ==========================================

  const totalPetals = Math.min(
    MAX_TOTAL_PETALS,
    Math.max(1, Math.round(SPAWN_DURATION_SECONDS * PETALS_PER_SECOND))
  );
  const spawnDurationMs = SPAWN_DURATION_SECONDS * 1000;

  // Bell-shaped random value in [-0.5, 0.5] centered around 0
  function centeredRandom() {
    return (Math.random() + Math.random() + Math.random()) / 3 - 0.5;
  }

  // Create the overlay container
  const container = document.createElement("div");
  container.id = "petal-overlay";
  document.body.appendChild(container);

  const petals = [];
  let active = true;

  function removePetal(petalData) {
    const idx = petals.indexOf(petalData);
    if (idx !== -1) {
      petals.splice(idx, 1);
    }
    petalData.el.remove();
  }

  function spawnPetal() {
    const img = document.createElement("img");
    img.src = PETAL_IMAGE_SRC;
    img.className = "falling-petal";
    img.alt = "";
    img.draggable = false;

    const screenW = window.innerWidth;
    const screenH = window.innerHeight;

    // Fallback dimensions until image finishes decoding
    const imgW = img.naturalWidth || 32;
    const imgH = img.naturalHeight || 32;

    // Hotspot spawns closer to the horizontal center of the page
    const centerX = screenW * 0.5;
    const rawX = centerX + centeredRandom() * screenW * CENTER_SPREAD;
    const startX = Math.max(-imgW, Math.min(screenW, rawX));
    const startY = -imgH - Math.random() * 40;

    // Natural leaf/petal aerodynamics: slow vertical fall + layered sway waves
    const petalData = {
      el: img,
      x: startX,
      y: startY,
      vy: 55 + Math.random() * 45,
      swayAmp1: 35 + Math.random() * 55,
      swayFreq1: 0.7 + Math.random() * 0.6,
      swayPhase1: Math.random() * Math.PI * 2,
      swayAmp2: 10 + Math.random() * 15,
      swayFreq2: 1.8 + Math.random() * 1.2,
      swayPhase2: Math.random() * Math.PI * 2,
      windDrift: (Math.random() - 0.5) * 20,
      rotZ: Math.random() * 360,
      rotZSpeed: (Math.random() - 0.5) * 45,
      flipPhase: Math.random() * Math.PI * 2,
      flipSpeed: 1.2 + Math.random() * 1.5,
      age: 0,
      screenH,
      imgH,
      popping: false,
      popAge: 0
    };

    // Click / tap handler to make the petal vanish smoothly
    img.addEventListener("pointerdown", (e) => {
      e.stopPropagation();
      if (!petalData.popping) {
        petalData.popping = true;
        petalData.el.style.pointerEvents = "none";
      }
    });

    img.style.transform = `translate3d(${startX}px, ${startY}px, 0)`;
    container.appendChild(img);
    petals.push(petalData);
  }

  // Schedule all spawns evenly across [0, n] seconds with slight organic jitter
  const spawnTimers = [];
  for (let i = 0; i < totalPetals; i++) {
    const baseDelay = (i / totalPetals) * spawnDurationMs;
    const jitter = (Math.random() - 0.5) * (spawnDurationMs / totalPetals) * 0.8;
    const delay = Math.max(0, Math.min(spawnDurationMs, baseDelay + jitter));

    spawnTimers.push(setTimeout(spawnPetal, delay));
  }

  let lastTime = performance.now();

  function animate(now) {
    const dt = Math.min((now - lastTime) / 1000, 0.1);
    lastTime = now;

    for (let i = petals.length - 1; i >= 0; i--) {
      const p = petals[i];
      p.age += dt;

      if (p.popping) {
        p.popAge += dt;
        const fadeProgress = Math.min(1, p.popAge / 0.16);
        p.el.style.opacity = (1 - fadeProgress).toFixed(2);
        if (fadeProgress >= 1) {
          removePetal(p);
          continue;
        }
      }

      const horizontalVelocityFactor = Math.abs(Math.cos(p.age * p.swayFreq1 + p.swayPhase1));
      const currentVy = p.vy * (0.75 + 0.35 * (1 - horizontalVelocityFactor));
      p.y += currentVy * dt;

      const sway1 = Math.sin(p.age * p.swayFreq1 + p.swayPhase1) * p.swayAmp1;
      const sway2 = Math.sin(p.age * p.swayFreq2 + p.swayPhase2) * p.swayAmp2;
      const currentX = p.x + sway1 + sway2 + p.windDrift * p.age;

      const tilt = Math.cos(p.age * p.swayFreq1 + p.swayPhase1) * 28;
      p.rotZ += p.rotZSpeed * dt;
      const rotX = Math.sin(p.age * p.flipSpeed + p.flipPhase) * 35;
      const rotY = Math.cos(p.age * p.flipSpeed * 0.8 + p.flipPhase) * 35;

      p.el.style.transform =
        `translate3d(${currentX.toFixed(2)}px, ${p.y.toFixed(2)}px, 0) ` +
        `rotateZ(${(p.rotZ + tilt).toFixed(1)}deg) ` +
        `rotateX(${rotX.toFixed(1)}deg) ` +
        `rotateY(${rotY.toFixed(1)}deg)`;

      const actualH = p.el.naturalHeight || p.imgH;
      if (p.y > window.innerHeight + actualH + 20) {
        removePetal(p);
      }
    }

    if (petals.length > 0 || now - startTime <= spawnDurationMs + 100) {
      requestAnimationFrame(animate);
    } else if (active) {
      active = false;
      container.remove();
    }
  }

  const startTime = performance.now();
  requestAnimationFrame(animate);
})();
