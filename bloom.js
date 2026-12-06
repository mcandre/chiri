document.addEventListener('DOMContentLoaded', () => {
    const container = document.createElement('div');
    container.id = 'petal-container';
    document.body.prepend(container);

    const PETAL_COUNT = 9; // Number of petals in the freeze-frame scene

    // Horizontal hotspots (in % of hardware max screen width) and spread (% of max screen width)
    const HOTSPOTS = [
        { center: 22, spread: 8 },
        { center: 54, spread: 10 },
        { center: 82, spread: 7 }
    ];

    // Deterministic string hash (FNV-1a 32-bit) to derive a seed from the user agent
    function hashString(str) {
        let hash = 2166136261;
        for (let i = 0; i < str.length; i++) {
            hash ^= str.charCodeAt(i);
            hash = Math.imul(hash, 16777619);
        }
        return hash >>> 0;
    }

    // Deterministic PRNG (Mulberry32)
    function createPRNG(seed) {
        let a = seed >>> 0;
        return function () {
            a = (a + 0x6D2B79F5) >>> 0;
            let t = Math.imul(a ^ (a >>> 15), 1 | a);
            t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
            return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
        };
    }

    const rand = createPRNG(hashString(navigator.userAgent || 'default-seed'));

    function gaussianRandom() {
        let u = 0;
        let v = 0;
        while (u === 0) u = rand();
        while (v === 0) v = rand();
        return Math.sqrt(-2.0 * Math.log(u)) * Math.cos(2.0 * Math.PI * v);
    }

    function pickHotspotX(hotspot) {
        // 85% concentrated around the chosen hotspot, 15% wider scatter
        const spread = rand() < 0.85 ? hotspot.spread : hotspot.spread * 2.5;
        const rawX = hotspot.center + gaussianRandom() * spread;
        return Math.min(98, Math.max(2, rawX));
    }

    // Measure 25em in pixels inside the container so it matches local em sizing
    const emProbe = document.createElement('div');
    emProbe.style.position = 'fixed';
    emProbe.style.visibility = 'hidden';
    emProbe.style.width = '25em';
    container.appendChild(emProbe);
    const exclusionRadiusPx = emProbe.getBoundingClientRect().width;
    emProbe.remove();

    const maxWidthPx = window.screen.width || window.innerWidth;
    const maxHeightPx = window.screen.height || window.innerHeight;
    const bottomHalfTopPx = maxHeightPx * 0.5;
    const topCenterX = maxWidthPx / 2;

    function isNearTopCenter(xPx, yPx, sizePx) {
        const halfSize = sizePx / 2;
        const petalCenterX = xPx + halfSize;
        const petalCenterY = yPx + halfSize;
        const dx = petalCenterX - topCenterX;
        const dy = petalCenterY;
        return Math.hypot(dx, dy) < (exclusionRadiusPx + halfSize);
    }

    // Simulate a single freeze-frame snapshot in the bottom half of the hardware screen
    let placed = 0;
    let attempts = 0;
    const maxAttempts = PETAL_COUNT * 40;

    while (placed < PETAL_COUNT && attempts < maxAttempts) {
        attempts++;

        const hotspot = HOTSPOTS[Math.floor(rand() * HOTSPOTS.length)];
        const startXRatio = pickHotspotX(hotspot) / 100;
        const progress = 0.1 + rand() * 0.8;              // Phase value for sway & spin calculation
        const sway = (rand() - 0.5) * 160;                // -80px to +80px horizontal drift
        const scale = 0.85 + rand() * 0.3;                // Slight depth variation (13px–19px)
        const startRotate = rand() * 360;                 // Initial orientation in degrees
        const spin = (rand() < 0.5 ? -1 : 1) * (180 + rand() * 360);

        // Compute horizontal sway offset at the frozen progress point
        const swayOffset = progress <= 0.5
            ? sway * (progress / 0.5)
            : sway * (1 - 1.5 * ((progress - 0.5) / 0.5));

        const sizePx = 16 * scale;
        const xPx = startXRatio * maxWidthPx + swayOffset;
        const rawYPx = bottomHalfTopPx + rand() * (maxHeightPx - bottomHalfTopPx);
        const yPx = Math.min(maxHeightPx - sizePx, Math.max(bottomHalfTopPx, rawYPx));

        // Skip placement if the petal falls within the top-center exclusion radius on the max screen
        if (isNearTopCenter(xPx, yPx, sizePx)) {
            continue;
        }

        const rotation = startRotate + spin * progress;

        const petal = document.createElement('div');
        petal.classList.add('petal');
        petal.style.left = `${xPx.toFixed(1)}px`;
        petal.style.top = `${yPx.toFixed(1)}px`;
        petal.style.width = `${sizePx.toFixed(2)}px`;
        petal.style.height = `${sizePx.toFixed(2)}px`;
        petal.style.transform = `rotate(${rotation.toFixed(1)}deg)`;

        container.appendChild(petal);
        placed++;
    }
});
