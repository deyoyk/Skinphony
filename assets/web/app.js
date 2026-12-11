const $ = (id) => document.getElementById(id);
const TYPES = ["head", "bust", "full"];
const DEFAULTS = {
  player: "LoveDeyo",
  type: "full",
  size: 512,
  overlay: true,
  shading: true,
  cape: false,
  rotateX: 0,
  rotateY: 0,
};

const state = { ...DEFAULTS };
let renderToken = 0;
let profileController = null;
let toastTimer = null;
let sizeTimer = null;

function clampSize(value) {
  const number = Number(value);
  if (!Number.isFinite(number)) return DEFAULTS.size;
  return Math.min(1024, Math.max(8, Math.round(number)));
}

function clampAngle(value) {
  const number = Number(value);
  if (!Number.isFinite(number)) return 0;
  return Math.min(360, Math.max(0, Math.round(number)));
}

function angleLabel(value) {
  return `${Math.round(value)}°`;
}

function initState() {
  const params = new URLSearchParams(window.location.search);
  const player = params.get("player");
  if (player && player.trim()) state.player = player.trim();
  const type = params.get("type");
  if (TYPES.includes(type)) state.type = type;
  if (params.has("size")) state.size = clampSize(params.get("size"));
  if (params.has("overlay")) state.overlay = params.get("overlay") !== "false";
  if (params.has("shading")) state.shading = params.get("shading") !== "false";
  if (params.has("cape")) state.cape = params.get("cape") === "true";
  if (params.has("x")) state.rotateX = clampAngle(params.get("x"));
  if (params.has("y")) state.rotateY = clampAngle(params.get("y"));
}

function syncSize() {
  $("size").value = String(state.size);
  $("sizeSlider").value = String(state.size);
  $("sizeValue").value = String(state.size);
}

function syncAngles() {
  $("rotateX").value = String(state.rotateX);
  $("rotateXSlider").value = String(state.rotateX);
  $("rotateXValue").value = angleLabel(state.rotateX);
  $("rotateY").value = String(state.rotateY);
  $("rotateYSlider").value = String(state.rotateY);
  $("rotateYValue").value = angleLabel(state.rotateY);
}

function syncControls() {
  $("player").value = state.player;
  syncSize();
  syncAngles();
  $("overlay").checked = state.overlay;
  $("shading").checked = state.shading;
  $("cape").checked = state.cape;
  $("cape").disabled = state.type === "head";
  $("capeOption").classList.toggle("disabled", state.type === "head");
  document.querySelectorAll("[data-type]").forEach((button) => {
    const active = button.dataset.type === state.type;
    button.classList.toggle("active", active);
    button.setAttribute("aria-pressed", active ? "true" : "false");
  });
}

function queryFor(type) {
  const params = new URLSearchParams();
  params.set("size", String(state.size));
  params.set("overlay", String(state.overlay));
  params.set("shading", String(state.shading));
  if (type !== "head") params.set("cape", String(state.cape));
  params.set("x", String(state.rotateX));
  params.set("y", String(state.rotateY));
  return params.toString();
}

function renderPath(type = state.type) {
  return `/v1/skins/${encodeURIComponent(state.player)}/${type}?${queryFor(type)}`;
}

function profilePath() {
  return `/v1/skins/${encodeURIComponent(state.player)}`;
}

function absolute(path) {
  return new URL(path, window.location.origin).toString();
}

function safeName(name) {
  return String(name).replace(/[^a-z0-9_-]+/gi, "_").slice(0, 32) || "player";
}

function updateUrl() {
  const params = new URLSearchParams();
  params.set("player", state.player);
  params.set("type", state.type);
  params.set("size", String(state.size));
  params.set("overlay", String(state.overlay));
  params.set("shading", String(state.shading));
  params.set("cape", String(state.cape));
  params.set("x", String(state.rotateX));
  params.set("y", String(state.rotateY));
  window.history.replaceState(null, "", `?${params.toString()}`);
}

function render({ push = true } = {}) {
  if (push) updateUrl();
  const token = ++renderToken;
  const path = renderPath();
  const url = absolute(path);

  $("imageUrl").value = url;
  $("download").href = path;
  $("download").setAttribute(
    "download",
    `skinfony-${safeName(state.player)}-${state.type}-${state.size}-x${state.rotateX}-y${state.rotateY}.png`,
  );
  $("openImage").href = path;
  $("curl").textContent = `curl -o skin.png "${url}"`;
  $("rotationBadge").textContent = `x ${angleLabel(state.rotateX)} · y ${angleLabel(state.rotateY)}`;
  $("renderImage").hidden = true;
  $("renderError").hidden = true;
  $("spinner").hidden = false;
  $("previewStatus").textContent = "rendering";

  const preload = new Image();
  preload.onload = () => {
    if (token !== renderToken) return;
    $("renderImage").src = path;
    $("renderImage").hidden = false;
    $("spinner").hidden = true;
    $("previewStatus").textContent = "live render";
  };
  preload.onerror = () => {
    if (token !== renderToken) return;
    $("spinner").hidden = true;
    $("renderError").hidden = false;
    $("renderError").textContent =
      "Could not render that player. Check the username or UUID.";
    $("previewStatus").textContent = "error";
  };
  preload.src = path;

  loadProfile(token);
}

async function loadProfile(token) {
  if (profileController) profileController.abort();
  profileController = new AbortController();

  $("profileName").textContent = state.player;
  $("profileId").textContent = "loading...";
  $("profileModel").textContent = "...";
  $("fallbackRow").hidden = true;
  $("copySkin").disabled = true;
  $("copySkin").dataset.url = "";
  $("copyCape").hidden = true;
  $("copyCape").dataset.url = "";
  $("openSkin").hidden = true;
  $("openCape").hidden = true;
  $("skinState").textContent = "loading...";
  $("capeState").textContent = "loading...";

  try {
    const response = await fetch(profilePath(), {
      signal: profileController.signal,
      headers: { Accept: "application/json" },
    });
    if (!response.ok) throw new Error("profile request failed");
    const profile = await response.json();
    if (token !== renderToken) return;

    $("profileName").textContent = profile.name || state.player;
    $("profileId").textContent = profile.id || "no Mojang profile";
    $("profileModel").textContent = profile.model || "classic";
    $("fallbackRow").hidden = !profile.fallback;
    $("profileFallback").textContent = profile.fallbackReason
      ? String(profile.fallbackReason).replaceAll("_", " ")
      : "Steve fallback";

    setLink("openSkin", profile.skinUrl);
    $("skinState").textContent = profile.skinUrl ? "available" : "none";
    $("copySkin").disabled = !profile.skinUrl;
    $("copySkin").dataset.url = profile.skinUrl || "";

    setLink("openCape", profile.capeUrl);
    $("capeState").textContent = profile.capeUrl ? "available" : "none";
    $("copyCape").hidden = !profile.capeUrl;
    $("copyCape").dataset.url = profile.capeUrl || "";
  } catch (error) {
    if (error.name === "AbortError") return;
    if (token !== renderToken) return;
    $("profileId").textContent = "profile unavailable";
    $("profileModel").textContent = "classic";
    $("fallbackRow").hidden = false;
    $("profileFallback").textContent = "Steve fallback";
    $("skinState").textContent = "none";
    $("capeState").textContent = "none";
  }
}

function setLink(id, url) {
  const element = $(id);
  if (url) {
    element.href = url;
    element.hidden = false;
  } else {
    element.removeAttribute("href");
    element.hidden = true;
  }
}

function setPlayer(value) {
  const player = value.trim();
  if (!player) {
    $("player").focus();
    return;
  }
  state.player = player;
  render();
}

function queueRender() {
  window.clearTimeout(sizeTimer);
  sizeTimer = window.setTimeout(() => render(), 160);
}

function copy(value) {
  if (!value) return;
  if (navigator.clipboard && navigator.clipboard.writeText) {
    navigator.clipboard
      .writeText(value)
      .then(() => toast("Copied"))
      .catch(() => fallbackCopy(value));
  } else {
    fallbackCopy(value);
  }
}

function fallbackCopy(value) {
  const field = document.createElement("textarea");
  field.value = value;
  field.style.position = "fixed";
  field.style.opacity = "0";
  document.body.appendChild(field);
  field.select();
  document.execCommand("copy");
  field.remove();
  toast("Copied");
}

function toast(message) {
  const element = $("toast");
  element.textContent = message;
  element.classList.add("show");
  window.clearTimeout(toastTimer);
  toastTimer = window.setTimeout(() => element.classList.remove("show"), 1800);
}

function bindAngle(sliderId, numberId, outputId, key) {
  $(sliderId).addEventListener("input", (event) => {
    state[key] = clampAngle(event.target.value);
    syncAngles();
    queueRender();
  });

  $(numberId).addEventListener("input", (event) => {
    const value = Number(event.target.value);
    if (!Number.isInteger(value) || value < 0 || value > 360) return;
    state[key] = value;
    $(sliderId).value = String(value);
    $(outputId).value = angleLabel(value);
    queueRender();
  });

  $(numberId).addEventListener("change", () => {
    state[key] = clampAngle($(numberId).value);
    syncAngles();
    render();
  });
}

function bind() {
  $("controls").addEventListener("submit", (event) => {
    event.preventDefault();
    setPlayer($("player").value);
  });

  $("player").addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      setPlayer($("player").value);
    }
  });

  document.querySelectorAll("[data-player]").forEach((button) => {
    button.addEventListener("click", () => {
      state.player = button.dataset.player;
      $("player").value = state.player;
      render();
    });
  });

  document.querySelectorAll("[data-type]").forEach((button) => {
    button.addEventListener("click", () => {
      state.type = button.dataset.type;
      syncControls();
      render();
    });
  });

  $("sizeSlider").addEventListener("input", (event) => {
    state.size = clampSize(event.target.value);
    syncSize();
    queueRender();
  });

  $("size").addEventListener("input", (event) => {
    const value = Number(event.target.value);
    if (!Number.isInteger(value) || value < 8 || value > 1024) return;
    state.size = value;
    $("sizeValue").value = String(value);
    $("sizeSlider").value = String(value);
    queueRender();
  });

  $("size").addEventListener("change", () => {
    state.size = clampSize($("size").value);
    syncSize();
    render();
  });

  bindAngle("rotateXSlider", "rotateX", "rotateXValue", "rotateX");
  bindAngle("rotateYSlider", "rotateY", "rotateYValue", "rotateY");

  $("overlay").addEventListener("change", (event) => {
    state.overlay = event.target.checked;
    render();
  });
  $("shading").addEventListener("change", (event) => {
    state.shading = event.target.checked;
    render();
  });
  $("cape").addEventListener("change", (event) => {
    state.cape = event.target.checked;
    render();
  });

  $("copyUrl").addEventListener("click", () => copy($("imageUrl").value));
  $("copyCurl").addEventListener("click", () => copy($("curl").textContent));
  $("copySkin").addEventListener("click", () => copy($("copySkin").dataset.url));
  $("copyCape").addEventListener("click", () => copy($("copyCape").dataset.url));
  $("imageUrl").addEventListener("focus", (event) => event.target.select());
}

initState();
syncControls();
bind();
updateUrl();
render({ push: false });
