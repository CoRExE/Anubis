/* =====================================================================
   ANUBIS — filtre cathodique (WebGL)

   Deux calques plein écran posés au-dessus de l'interface :
   - « multiply » : ce qui assombrit — lignes de balayage, grille d'ouverture
     RVB, vignettage, et le cadre noir du tube (coins bombés) ;
   - « screen »   : ce qui éclaire — bande de rafraîchissement, grain,
     scintillement, reflet sur le bord du verre.

   Limite : WebGL ne peut pas lire les pixels du HTML, donc le contenu
   lui-même n'est pas déformé en barillet ; seul le cadre l'est.

   F2 fait défiler les intensités (100 % → 50 % → coupé), mémorisées.
   ===================================================================== */
(() => {
  const LEVELS = [1, 0.5, 0];
  let level = Number(localStorage.getItem('anubis.crt') || 0) % LEVELS.length;

  const VERT = `
    attribute vec2 a;
    void main(){ gl_Position = vec4(a, 0.0, 1.0); }`;

  const FRAG = `
    precision highp float;
    uniform vec2  uRes;   // taille en pixels physiques
    uniform float uDpr;
    uniform float uTime;
    uniform float uK;     // intensité 0..1
    uniform int   uMode;  // 0 = multiply (ombres), 1 = screen (lumières)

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
      vec2 n = p / c;                                  // -1..1

      // Verre bombé : les coordonnées gonflent vers les bords, ce qui
      // arrondit les coins du cadre en « coussin ».
      vec2 w = p * (1.0 + 0.022 * dot(n, n));
      float d = sdRoundBox(w, c - 2.0 * uDpr, 26.0 * uDpr);
      float inside = 1.0 - smoothstep(-1.5 * uDpr, 0.0, d);

      float t = uTime;

      if (uMode == 0) {
        // ---- OMBRES -------------------------------------------------
        float y = frag.y / uDpr;
        float scan = pow(0.5 + 0.5 * sin(y * 6.2831853 / 3.0), 1.5);
        float dark = (1.0 - scan) * 0.18;

        float vig = smoothstep(0.55, 1.45, length(n * vec2(0.92, 1.0)));
        dark += vig * 0.55;

        float flick = 0.012 * sin(t * 110.0) + 0.006 * sin(t * 23.0);
        dark += max(0.0, -flick);

        // Grille d'ouverture : triades verticales R, V, B.
        float tri = mod(floor(frag.x / max(1.0, uDpr * 0.5)), 3.0);
        vec3 mask = tri < 0.5 ? vec3(1.0, 0.72, 0.72)
                  : tri < 1.5 ? vec3(0.72, 1.0, 0.72)
                              : vec3(0.72, 0.72, 1.0);

        vec3 f = vec3(1.0 - dark) * mix(vec3(1.0), mask, 0.55);
        f = mix(vec3(1.0), f, uK);
        f *= inside;                                   // hors du verre : noir
        gl_FragColor = vec4(f, 1.0);
      } else {
        // ---- LUMIÈRES -----------------------------------------------
        float by = 1.0 - frag.y / uRes.y;              // 0 en haut
        float bd = by - fract(t * 0.055);
        float roll = exp(-pow(bd * 12.0, 2.0)) * 0.045;

        float g = hash(frag + fract(t * 37.0) * vec2(97.0, 53.0));
        float grain = max(0.0, g - 0.5) * 0.07;

        float flick = max(0.0, 0.012 * sin(t * 110.0) + 0.006 * sin(t * 23.0));

        float rim = exp(-abs(d) / (9.0 * uDpr)) * inside;

        vec3 col = vec3(0.55, 0.95, 1.0) * (roll + grain + flick)
                 + vec3(0.10, 0.85, 1.0) * rim * 0.16;
        gl_FragColor = vec4(col * uK * inside, 1.0);
      }
    }`;

  function layer(mode, blend) {
    const cv = document.createElement('canvas');
    cv.className = 'crtgl';
    Object.assign(cv.style, {
      position: 'fixed', inset: '0', width: '100%', height: '100%',
      zIndex: 61, pointerEvents: 'none', mixBlendMode: blend,
    });
    document.body.appendChild(cv);
    const gl = cv.getContext('webgl', { alpha: false, antialias: false, preserveDrawingBuffer: false });
    if (!gl) { cv.remove(); return null; }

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

    // Un seul triangle qui couvre tout l'écran.
    gl.bindBuffer(gl.ARRAY_BUFFER, gl.createBuffer());
    gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
    const loc = gl.getAttribLocation(prog, 'a');
    gl.enableVertexAttribArray(loc);
    gl.vertexAttribPointer(loc, 2, gl.FLOAT, false, 0, 0);

    const u = {};
    for (const k of ['uRes', 'uDpr', 'uTime', 'uK', 'uMode']) u[k] = gl.getUniformLocation(prog, k);
    gl.uniform1i(u.uMode, mode);
    return { cv, gl, u };
  }

  let layers;
  try {
    layers = [layer(0, 'multiply'), layer(1, 'screen')];
    if (layers.some(l => !l)) throw new Error('WebGL indisponible');
  } catch (err) {
    console.warn('[crt] repli CSS :', err);
    (layers || []).forEach(l => l && l.cv.remove());
    document.body.classList.add('no-gl');
    return;
  }
  document.body.classList.add('gl');

  function resize() {
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    for (const { cv, gl, u } of layers) {
      cv.width = Math.round(innerWidth * dpr);
      cv.height = Math.round(innerHeight * dpr);
      gl.viewport(0, 0, cv.width, cv.height);
      gl.uniform2f(u.uRes, cv.width, cv.height);
      gl.uniform1f(u.uDpr, dpr);
    }
  }
  resize();
  addEventListener('resize', resize);

  const t0 = performance.now();
  (function frame(now) {
    const k = LEVELS[level];
    for (const { cv, gl, u } of layers) {
      cv.style.display = k ? 'block' : 'none';
      if (!k) continue;
      gl.uniform1f(u.uTime, (now - t0) / 1000);
      gl.uniform1f(u.uK, k);
      gl.drawArrays(gl.TRIANGLES, 0, 3);
    }
    requestAnimationFrame(frame);
  })(t0);

  window.AnubisCRT = {
    /** Passe à l'intensité suivante et renvoie le pourcentage appliqué. */
    cycle() {
      level = (level + 1) % LEVELS.length;
      localStorage.setItem('anubis.crt', String(level));
      return Math.round(LEVELS[level] * 100);
    },
  };
})();
