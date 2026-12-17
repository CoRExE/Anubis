/* =====================================================================
   ANUBIS — filtre cathodique (WebGL)

   Un seul calque plein écran, en mélange alpha normal (pas de
   mix-blend-mode : un mode de fusion force le navigateur à recomposer
   toute la page à chaque image, c'est ce qui coûte le plus cher).

   Le shader produit à la fois de l'ombre (noir translucide : balayage,
   vignettage, cadre bombé du tube) et de la lumière (blanc-cyan
   translucide : bande de rafraîchissement, grain, reflet du verre),
   combinées en alpha prémultiplié.

   Économies :
   - rendu en pixels CSS (pas en pixels Retina) : 4× moins de fragments ;
   - 30 images/s au plus, et rien du tout quand l'intensité est à 0 ;
   - pas de rendu quand la fenêtre est cachée (requestAnimationFrame).

   F2 fait défiler les intensités (100 % → 50 % → coupé), mémorisées.
   AnubisCRT.glitch() déclenche une déchirure d'image brève (transitions).

   Limite : WebGL ne lit pas les pixels du HTML, le contenu n'est donc
   pas déformé en barillet ; seul le cadre l'est.
   ===================================================================== */
(() => {
  const LEVELS = [1, 0.5, 0];
  const FRAME_MS = 1000 / 30;
  let level = Number(localStorage.getItem('anubis.crt') || 0) % LEVELS.length;
  let glitchUntil = 0;

  const VERT = `
    attribute vec2 a;
    void main(){ gl_Position = vec4(a, 0.0, 1.0); }`;

  const FRAG = `
    precision mediump float;
    uniform vec2  uRes;     // pixels CSS
    uniform float uTime;
    uniform float uK;       // intensité 0..1
    uniform float uGlitch;  // 0..1, retombe après une transition

    float hash(vec2 p){
      p = fract(p * vec2(443.897, 441.423));
      p += dot(p, p.yx + 19.19);
      return fract((p.x + p.y) * p.x);
    }
    float sdRoundBox(vec2 p, vec2 b, float r){
      vec2 q = abs(p) - b + r;
      return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
    }

    void main(){
      vec2 frag = gl_FragCoord.xy;
      vec2 c = uRes * 0.5;
      vec2 p = frag - c;
      vec2 n = p / c;
      float t = uTime;

      // Verre bombé : coins arrondis « en coussin ».
      vec2 w = p * (1.0 + 0.022 * dot(n, n));
      float d = sdRoundBox(w, c - 2.0, 26.0);
      float inside = 1.0 - smoothstep(-1.5, 0.0, d);

      // ---- ombre ----
      float scan = pow(0.5 + 0.5 * sin(frag.y * 6.2831853 / 3.0), 1.5);
      float dark = (1.0 - scan) * 0.20;
      dark += smoothstep(0.55, 1.45, length(n * vec2(0.92, 1.0))) * 0.55;
      float flick = 0.012 * sin(t * 110.0) + 0.006 * sin(t * 23.0);
      dark += max(0.0, -flick);

      // ---- lumière ----
      float by = 1.0 - frag.y / uRes.y;
      float roll = exp(-pow((by - fract(t * 0.055)) * 12.0, 2.0)) * 0.045;
      float grain = max(0.0, hash(frag + fract(t * 37.0) * vec2(97.0, 53.0)) - 0.5) * 0.07;
      float rim = exp(-abs(d) / 9.0) * 0.16;
      float light = roll + grain + max(0.0, flick) + rim;
      vec3 lcol = mix(vec3(0.55, 0.95, 1.0), vec3(0.10, 0.85, 1.0), rim / (light + 1e-4));

      // ---- déchirure de transition ----
      if (uGlitch > 0.0) {
        float row = floor(frag.y / 7.0);
        float r = hash(vec2(row, floor(t * 24.0)));
        float band = step(1.0 - 0.22 * uGlitch, r);
        light += band * 0.18 * uGlitch;
        lcol = mix(lcol, r > 0.5 ? vec3(1.0, 0.16, 0.43) : vec3(0.1, 0.95, 1.0), band);
        dark += step(r, 0.10 * uGlitch) * 0.35;
      }

      dark  = clamp(dark * uK, 0.0, 1.0);
      light = clamp(light * uK, 0.0, 1.0);
      float a = dark + light - dark * light;
      vec3 col = lcol * light;                    // prémultiplié
      // Hors du verre : noir opaque.
      a = mix(1.0, a, inside);
      col *= inside;
      gl_FragColor = vec4(col, a);
    }`;

  const cv = document.createElement('canvas');
  cv.id = 'crtgl';
  Object.assign(cv.style, {
    position: 'fixed', inset: '0', width: '100%', height: '100%',
    zIndex: 61, pointerEvents: 'none',
  });
  document.body.appendChild(cv);

  let gl, u;
  try {
    gl = cv.getContext('webgl', { alpha: true, premultipliedAlpha: true, antialias: false, depth: false });
    if (!gl) throw new Error('WebGL indisponible');
    const sh = (type, src) => {
      const s = gl.createShader(type);
      gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      return s;
    };
    const prog = gl.createProgram();
    gl.attachShader(prog, sh(gl.VERTEX_SHADER, VERT));
    gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, FRAG));
    gl.linkProgram(prog);
    if (!gl.getProgramParameter(prog, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(prog));
    gl.useProgram(prog);
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(prog, 'a');
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);
    u = {};
    for (const k of ['uRes', 'uTime', 'uK', 'uGlitch']) u[k] = gl.getUniformLocation(prog, k);
  } catch (err) {
    console.warn('[crt] repli CSS :', err);
    cv.remove();
    document.body.classList.add('no-gl');
    return;
  }
  document.body.classList.add('gl');

  function resize() {
    cv.width = innerWidth;           // pixels CSS : le canvas est étiré, c'est voulu
    cv.height = innerHeight;
    gl.viewport(0, 0, cv.width, cv.height);
    gl.uniform2f(u.uRes, cv.width, cv.height);
  }
  resize();
  addEventListener('resize', resize);

  const t0 = performance.now();
  let lastDraw = 0;
  (function frame(now) {
    requestAnimationFrame(frame);
    const k = LEVELS[level];
    cv.style.display = k ? 'block' : 'none';
    if (!k || now - lastDraw < FRAME_MS) return;
    lastDraw = now;
    gl.uniform1f(u.uTime, (now - t0) / 1000);
    gl.uniform1f(u.uK, k);
    gl.uniform1f(u.uGlitch, Math.max(0, (glitchUntil - now) / 260));
    gl.drawArrays(gl.TRIANGLES, 0, 3);
  })(t0);

  window.AnubisCRT = {
    /** Passe à l'intensité suivante et renvoie le pourcentage appliqué. */
    cycle() {
      level = (level + 1) % LEVELS.length;
      localStorage.setItem('anubis.crt', String(level));
      return Math.round(LEVELS[level] * 100);
    },
    /** Déchirure d'image brève, dessinée par le shader (gratuite pour le DOM). */
    glitch() { glitchUntil = performance.now() + 260; },
  };
})();
