(() => {
  "use strict";

  const WE_TYPES = ["Scene", "Video", "Web", "Application"];
  const LIB_TYPES = ["Scene", "Video", "Web", "Application", "Live2D"];
  const WE_RATINGS = ["Everyone", "Questionable", "Mature"];
  const WE_RESOLUTIONS = [
    "1920 x 1080",
    "2560 x 1440",
    "3840 x 2160",
    "3440 x 1440",
    "3840 x 1080",
    "Portrait",
  ];
  const WE_GENRES = [
    "Abstract",
    "Animal",
    "Anime",
    "Cartoon",
    "CGI",
    "Cyberpunk",
    "Fantasy",
    "Game",
    "Landscape",
    "Medieval",
    "Meme",
    "Music",
    "Nature",
    "Pixel art",
    "Relaxing",
    "Retro",
    "Sci-Fi",
    "Space",
    "Technology",
    "Vehicle",
  ];

  const QUALITY_PRESETS = {
    low: {
      targetFps: 15,
      renderScalePercent: 75,
      particleDensityPercent: 50,
      bloomEnabled: false,
      shadowQuality: "off",
      reflectionsEnabled: false,
      ssaoEnabled: false,
    },
    medium: {
      targetFps: 24,
      renderScalePercent: 75,
      particleDensityPercent: 75,
      bloomEnabled: true,
      shadowQuality: "medium",
      reflectionsEnabled: false,
      ssaoEnabled: false,
    },
    high: {
      targetFps: 30,
      renderScalePercent: 100,
      particleDensityPercent: 100,
      bloomEnabled: true,
      shadowQuality: "high",
      reflectionsEnabled: true,
      ssaoEnabled: true,
    },
    ultra: {
      targetFps: 60,
      renderScalePercent: 100,
      particleDensityPercent: 100,
      bloomEnabled: true,
      shadowQuality: "high",
      reflectionsEnabled: true,
      ssaoEnabled: true,
    },
  };

  const EXTERNAL_SOURCE_META = {
    wallhaven: {
      label: "Wallhaven (4K)",
      placeholder: "Search Wallhaven 4K wallpapers (e.g. cyberpunk, mountain, minimal)…",
      loadingText: "Loading Wallhaven 4K catalog…",
      emptyTitle: "No Wallhaven wallpapers found",
      emptySub: "Try another keyword or clear the resolution filter.",
    },
    moewalls: {
      label: "MoeWalls",
      placeholder: "Search MoeWalls live wallpapers (e.g. anime, cyberpunk, gaming)…",
      loadingText: "Loading MoeWalls live wallpapers…",
      emptyTitle: "No MoeWalls wallpapers found",
      emptySub: "Try another keyword, category, or browse page 1.",
      categories: [
        { id: "", label: "All" },
        { id: "abstract", label: "Abstract" },
        { id: "animal", label: "Animal" },
        { id: "anime", label: "Anime" },
        { id: "fantasy", label: "Fantasy" },
        { id: "games", label: "Games" },
        { id: "landscape", label: "Landscape" },
        { id: "lifestyle", label: "Lifestyle" },
        { id: "movies", label: "Movies" },
        { id: "others", label: "Others" },
        { id: "pixel-art", label: "Pixel Art" },
        { id: "sci-fi", label: "Sci-fi" },
        { id: "vehicle", label: "Vehicle" },
      ],
    },
    motionbgs: {
      label: "MotionBGs",
      placeholder: "Search MotionBGs animated wallpapers (e.g. anime, nature, car)…",
      loadingText: "Loading MotionBGs 4K live wallpapers…",
      emptyTitle: "No MotionBGs wallpapers found",
      emptySub: "Try another keyword or pick a category above.",
      categories: [
        { id: "", label: "All" },
        { id: "4k", label: "4K Wallpapers" },
        { id: "tag:anime", label: "Anime" },
        { id: "tag:games", label: "Games" },
        { id: "tag:superhero", label: "Superhero" },
        { id: "tag:nature", label: "Nature" },
        { id: "gifs", label: "Gifs" },
        { id: "tag:girl", label: "Anime Girl" },
        { id: "tag:demon-slayer", label: "Demon Slayer" },
        { id: "tag:car", label: "Car" },
        { id: "tag:goku", label: "Goku" },
        { id: "tag:naruto-art", label: "Naruto" },
        { id: "tag:bmw", label: "BMW" },
        { id: "tag:one-piece", label: "One Piece" },
        { id: "tag:pokemon", label: "Pokemon" },
        { id: "tag:minecraft", label: "Minecraft" },
        { id: "tag:samurai", label: "Samurai" },
        { id: "tag:rain", label: "Rain" },
        { id: "tag:spiderman", label: "Spider-Man" },
        { id: "tag:white", label: "White" },
        { id: "tag:batman", label: "Batman" },
        { id: "tag:space", label: "Space" },
        { id: "tag:red", label: "Red" },
        { id: "tag:dark", label: "Dark" },
        { id: "tag:bleach", label: "Bleach" },
        { id: "tag:cyberpunk", label: "Cyberpunk" },
        { id: "tag:valorant", label: "Valorant" },
        { id: "tag:cat", label: "Cat" },
        { id: "tag:blue", label: "Blue" },
        { id: "tag:purple", label: "Purple" },
      ],
    },
    nasa: {
      label: "NASA Live",
      placeholder: "Search NASA HD space & Earth videos (e.g. aurora, earth, nebula)…",
      loadingText: "Loading NASA Public Domain video loops…",
      emptyTitle: "No NASA videos found",
      emptySub: "Try searching for earth, aurora, mars, nebula, or iss.",
    },
    wikimedia: {
      label: "Wikimedia Loops",
      placeholder: "Search CC0 / Public Domain timelapses (e.g. clouds, ocean, forest)…",
      loadingText: "Loading Wikimedia Commons open-license videos…",
      emptyTitle: "No Wikimedia open-license videos found",
      emptySub: "Try searching for timelapse, nature, clouds, night sky, or ocean.",
    },
  };

  function makeExternalSourceState() {
    return {
      loaded: false,
      loading: false,
      page: 1,
      totalPages: 1,
      totalCount: 0,
      items: [],
      selectedId: null,
      error: null,
      search: "",
      category: "",
    };
  }

  const state = {
    view: "installed",
    library: [],
    scannedRoots: [],
    monitors: [],
    inspectorMonitorOverridden: false,
    settings: null,
    status: {
      state: "stopped",
      activePath: null,
      activeTitle: null,
      workerCount: 0,
      pid: null,
      memoryMb: null,
      paused: false,
      muted: false,
      lastError: null,
    },
    configPath: "",
    selectedKey: null,
    ctxTargetKey: null,
    sortBy: "title",
    density: "medium",
    search: "",
    draftProps: {},
    extraDirsDraft: [],
    settingsTab: "quality",
    appRulesDraft: [],
    playlistsDraft: [],
    activePlaylistIdDraft: null,
    toastTimer: null,
    appVersion: "1.0.0",
    weInstalled: false,
    catalog: [],
    catalogSelectedId: null,
    discoverSource: "workshop",
    workshopGuideForceShow: false,
    updateInfo: null,
    updateModalOpen: false,
    updateAutoPromptedVersion: null,
    updateProgress: null,

    // Active quality draft in Settings (so segmented buttons stay crisp before Save)
    qualityDraft: {
      preset: "high",
      renderScalePercent: 100,
      particleDensityPercent: 100,
    },

    // First-run onboarding wizard state
    onboarding: {
      open: false,
      step: 1,
      autoPrompted: false,
      preset: "high",
      fps: 30,
      pauseFs: true,
      pauseMax: true,
      pauseBat: true,
      closeTray: true,
      startWindows: false,
    },

    // Keyless external free Discover sources
    external: {
      wallhaven: makeExternalSourceState(),
      moewalls: makeExternalSourceState(),
      motionbgs: makeExternalSourceState(),
      nasa: makeExternalSourceState(),
      wikimedia: makeExternalSourceState(),
    },
    downloadingExternalIds: new Set(),
    externalDownloadProgress: new Map(),

    // Installed / Favorites Filter Results drawer state
    libFilters: {
      audioOnly: false,
      mediaOnly: false,
      customizableOnly: false,
      hideAnime: false,
      types: new Set(LIB_TYPES),
      ratings: new Set(WE_RATINGS),
      tags: new Set(), // empty = all tags allowed
    },

    // Steam Workshop Discover state + Filter Results drawer state
    workshop: {
      loaded: false,
      loading: false,
      page: 1,
      totalPages: 1,
      totalCount: 0,
      items: [],
      selectedId: null,
      error: null,
      filters: {
        approved: false,
        audio: false,
        customizable: false,
        hideAnime: false,
        types: new Set(),
        rating: "Everyone",
        resolution: "",
        genres: new Set(),
      },
    },
  };

  function post(payload) {
    if (window.ipc && typeof window.ipc.postMessage === "function") {
      window.ipc.postMessage(JSON.stringify(payload));
    }
  }

  function normPath(p) {
    if (!p) return "";
    return p.trim().replace(/[\\/]+$/, "").replace(/\\/g, "/").toLowerCase();
  }

  function applyWindowsAccent(accent) {
    if (!accent) return;
    const root = document.documentElement.style;
    if (accent.base) root.setProperty("--accent", accent.base);
    if (accent.hover) root.setProperty("--accent-hover", accent.hover);
    if (accent.subtle) root.setProperty("--accent-subtle", accent.subtle);
    if (accent.textOnAccent) root.setProperty("--text-on-accent", accent.textOnAccent);
  }

  function updateSliderFill(inp) {
    const min = Number(inp.min || 0);
    const max = Number(inp.max || 100);
    const val = Number(inp.value || 0);
    const pct = max > min ? ((val - min) / (max - min)) * 100 : 0;
    inp.style.setProperty("--pct", `${Math.max(0, Math.min(100, pct))}%`);
  }

  function formatBytes(bytes) {
    if (!bytes) return "Unknown size";
    if (bytes >= 1024 * 1024 * 1024) return `${(bytes / (1024 * 1024 * 1024)).toFixed(2)} GB`;
    if (bytes >= 1024 * 1024) return `${(bytes / (1024 * 1024)).toFixed(1)} MB`;
    return `${Math.max(1, Math.round(bytes / 1024))} KB`;
  }

  function formatCount(n) {
    if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(1)}M`;
    if (n >= 1_000) return `${(n / 1_000).toFixed(1)}K`;
    return String(n || 0);
  }

  function weColorToHex(raw) {
    if (typeof raw !== "string") return "#ffffff";
    const parts = raw.trim().split(/[\s,]+/).map(Number).filter((n) => !Number.isNaN(n));
    if (parts.length < 3) return "#ffffff";
    const scale = parts.slice(0, 3).some((v) => v > 1.01) ? 1 : 255;
    const hex = parts.slice(0, 3)
      .map((v) => Math.max(0, Math.min(255, Math.round(v * scale))).toString(16).padStart(2, "0"))
      .join("");
    return "#" + hex;
  }

  function hexToWeColor(hex) {
    const clean = (hex || "#ffffff").replace(/^#/, "");
    if (clean.length !== 6) return "1 1 1";
    const r = (parseInt(clean.slice(0, 2), 16) / 255).toFixed(5);
    const g = (parseInt(clean.slice(2, 4), 16) / 255).toFixed(5);
    const b = (parseInt(clean.slice(4, 6), 16) / 255).toFixed(5);
    return `${r} ${g} ${b}`;
  }

  function showToast(kind, message) {
    const el = document.getElementById("toast");
    if (!el) return;
    el.hidden = false;
    el.className = `toast is-${kind || "info"}`;
    el.textContent = message;
    if (state.toastTimer) clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => { el.hidden = true; }, 3600);
  }

  window.__frameReceiveState = function (snapshot) {
    if (snapshot.accent) applyWindowsAccent(snapshot.accent);
    state.library = snapshot.library || [];
    state.scannedRoots = snapshot.scannedRoots || [];
    state.monitors = snapshot.monitors || [];
    state.settings = snapshot.settings || state.settings;
    state.status = snapshot.status || state.status;
    state.configPath = snapshot.configPath || state.configPath;
    state.appVersion = snapshot.appVersion || state.appVersion;
    state.weInstalled = Boolean(snapshot.weInstalled);
    state.catalog = snapshot.catalog || [];
    if (!state.catalog.some((c) => c.id === state.catalogSelectedId)) {
      state.catalogSelectedId = state.catalog[0] ? state.catalog[0].id : null;
    }
    if (snapshot.updateInfo !== undefined) {
      const prevVer = state.updateInfo && state.updateInfo.latestVersion;
      state.updateInfo = snapshot.updateInfo;
      if (
        state.updateInfo
        && state.updateInfo.updateAvailable
        && state.updateInfo.latestVersion
        && state.updateAutoPromptedVersion !== state.updateInfo.latestVersion
      ) {
        state.updateAutoPromptedVersion = state.updateInfo.latestVersion;
        state.updateModalOpen = true;
      } else if (
        prevVer
        && state.updateInfo
        && !state.updateInfo.updateAvailable
      ) {
        state.updateModalOpen = false;
      }
    }

    if (state.settings) {
      state.extraDirsDraft = [...(state.settings.extraLibraryDirs || [])];
      state.appRulesDraft = (state.settings.appRules || []).map((r) => ({ ...r }));
      state.playlistsDraft = (state.settings.playlists || []).map((p) => ({
        id: p.id,
        name: p.name,
        items: [...(p.items || [])],
      }));
      state.activePlaylistIdDraft = state.settings.activePlaylistId || null;
      if (!state.settings.onboardingCompleted && !state.onboarding.autoPrompted) {
        state.onboarding.autoPrompted = true;
        openOnboardingFromSettings(state.settings);
      }
    }

    const ids = new Set(state.library.map((w) => w.id));
    if (state.workshop.items.length > 0) {
      state.workshop.items.forEach((it) => { it.installed = ids.has(it.id); });
    }
    for (const srcKey of ["wallhaven", "moewalls", "motionbgs", "nasa", "wikimedia"]) {
      const ext = state.external[srcKey];
      if (ext && ext.items.length > 0) {
        ext.items.forEach((it) => { it.installed = ids.has(it.id); });
      }
    }

    const exists = state.library.some((w) => w.key === state.selectedKey);
    if (!exists) {
      const activeNorm = normPath(state.status.activePath);
      const activeMatch = activeNorm
        ? state.library.find((w) => w.normKey === activeNorm)
        : null;
      state.selectedKey = activeMatch
        ? activeMatch.key
        : (state.library[0] ? state.library[0].key : null);
    }
    resetDraftFromSelected();

    if (snapshot.toast && snapshot.toast.message) {
      showToast(snapshot.toast.kind, snapshot.toast.message);
    }

    renderAll();
  };

  window.__frameReceiveStatus = function (status) {
    state.status = status || state.status;
    renderTopLiveStatus();
    renderStatusbar();
  };

  window.__frameDragState = function (active) {
    const el = document.getElementById("drop-overlay");
    if (el) el.hidden = !active;
  };

  window.__frameReceiveWorkshop = function (res) {
    state.workshop.loading = false;
    state.workshop.loaded = true;
    state.workshop.page = res.page || 1;
    state.workshop.totalPages = res.totalPages || 1;
    state.workshop.totalCount = res.totalCount || 0;
    state.workshop.items = res.items || [];
    state.workshop.error = res.error || null;
    if (!state.workshop.items.some((i) => i.id === state.workshop.selectedId)) {
      state.workshop.selectedId = state.workshop.items[0] ? state.workshop.items[0].id : null;
    }
    if (state.discoverSource === "workshop") {
      renderWorkshop();
    }
  };

  window.__frameReceiveExternal = function (res) {
    const src = res && res.source;
    const ext = src && state.external[src];
    if (!ext) return;
    ext.loading = false;
    ext.loaded = !res.error;
    ext.page = res.page || 1;
    ext.totalPages = res.totalPages || 1;
    ext.totalCount = res.totalCount || 0;
    ext.items = res.items || [];
    ext.error = res.error || null;
    if (!ext.items.some((i) => i.id === ext.selectedId)) {
      ext.selectedId = ext.items[0] ? ext.items[0].id : null;
    }
    if (state.discoverSource === src) {
      renderExternalSource(src);
    }
  };

  window.__frameExternalDownloadProgress = function (prog) {
    if (!prog || !prog.id) return;
    state.downloadingExternalIds.add(prog.id);
    state.externalDownloadProgress.set(prog.id, prog);
    if (isExternalDiscoverSource(state.discoverSource)) {
      renderExternalDownloadProgress(state.discoverSource);
    }
  };

  window.__frameExternalDownloadDone = function (id, ok) {
    if (id) {
      state.downloadingExternalIds.delete(id);
      state.externalDownloadProgress.delete(id);
    }
    if (ok && id) {
      for (const srcKey of ["wallhaven", "moewalls", "motionbgs", "nasa", "wikimedia"]) {
        const it = state.external[srcKey].items.find((x) => x.id === id);
        if (it) it.installed = true;
      }
    }
    if (isExternalDiscoverSource(state.discoverSource)) {
      renderExternalSource(state.discoverSource);
    }
  };

  function isExternalDiscoverSource(src) {
    return src === "wallhaven" || src === "moewalls" || src === "motionbgs" || src === "nasa" || src === "wikimedia";
  }

  window.__frameUpdateProgress = function (prog) {
    state.updateProgress = prog || null;
    if (prog && prog.stage && prog.stage !== "idle") {
      state.updateModalOpen = true;
    }
    renderUpdateBanner();
  };

  function buildFilterDrawers() {
    // 1. Installed Filter Drawer checkboxes
    const libTypesEl = document.getElementById("lib-f-types");
    libTypesEl.innerHTML = "";
    for (const t of LIB_TYPES) {
      libTypesEl.appendChild(makeCheckbox(t, state.libFilters.types.has(t), (checked) => {
        if (checked) state.libFilters.types.add(t); else state.libFilters.types.delete(t);
        updateFilterBadges();
        renderGrid();
      }));
    }

    const libRatingsEl = document.getElementById("lib-f-ratings");
    libRatingsEl.innerHTML = "";
    for (const r of WE_RATINGS) {
      libRatingsEl.appendChild(makeCheckbox(r, state.libFilters.ratings.has(r), (checked) => {
        if (checked) state.libFilters.ratings.add(r); else state.libFilters.ratings.delete(r);
        updateFilterBadges();
        renderGrid();
      }));
    }

    const libTagsEl = document.getElementById("lib-f-tags");
    libTagsEl.innerHTML = "";
    for (const g of WE_GENRES) {
      libTagsEl.appendChild(makeCheckbox(g, state.libFilters.tags.has(g), (checked) => {
        if (checked) state.libFilters.tags.add(g); else state.libFilters.tags.delete(g);
        updateFilterBadges();
        renderGrid();
      }));
    }

    // 2. Steam Workshop Filter Drawer checkboxes
    const wsTypesEl = document.getElementById("ws-f-types");
    wsTypesEl.innerHTML = "";
    for (const t of WE_TYPES) {
      wsTypesEl.appendChild(makeCheckbox(t, state.workshop.filters.types.has(t), (checked) => {
        if (checked) state.workshop.filters.types.add(t); else state.workshop.filters.types.delete(t);
        updateFilterBadges();
        fetchWorkshop(1);
      }));
    }

    const wsRatingsEl = document.getElementById("ws-f-ratings");
    wsRatingsEl.innerHTML = "";
    for (const r of ["Everyone", "Questionable", "Mature", "All"]) {
      const lbl = document.createElement("label");
      lbl.className = "we-check";
      const inp = document.createElement("input");
      inp.type = "radio";
      inp.name = "ws-rating-radio";
      inp.value = r;
      inp.checked = state.workshop.filters.rating === r;
      inp.addEventListener("change", () => {
        state.workshop.filters.rating = r;
        updateFilterBadges();
        fetchWorkshop(1);
      });
      const sp = document.createElement("span");
      sp.textContent = r;
      lbl.appendChild(inp);
      lbl.appendChild(sp);
      wsRatingsEl.appendChild(lbl);
    }

    const wsResEl = document.getElementById("ws-f-resolutions");
    wsResEl.innerHTML = "";
    for (const res of WE_RESOLUTIONS) {
      wsResEl.appendChild(makeCheckbox(res, state.workshop.filters.resolution === res, (checked) => {
        state.workshop.filters.resolution = checked ? res : "";
        // Single-select resolution for clean Steam tag query
        wsResEl.querySelectorAll("input").forEach((box) => {
          if (box.dataset.val !== res) box.checked = false;
        });
        updateFilterBadges();
        fetchWorkshop(1);
      }));
    }

    const wsGenresEl = document.getElementById("ws-f-genres");
    wsGenresEl.innerHTML = "";
    for (const g of WE_GENRES) {
      wsGenresEl.appendChild(makeCheckbox(g, state.workshop.filters.genres.has(g), (checked) => {
        if (checked) state.workshop.filters.genres.add(g); else state.workshop.filters.genres.delete(g);
        updateFilterBadges();
        fetchWorkshop(1);
      }));
    }
  }

  function makeCheckbox(labelText, initialChecked, onChange) {
    const lbl = document.createElement("label");
    lbl.className = "we-check";
    const inp = document.createElement("input");
    inp.type = "checkbox";
    inp.checked = initialChecked;
    inp.dataset.val = labelText;
    inp.addEventListener("change", () => onChange(inp.checked));
    const sp = document.createElement("span");
    sp.textContent = labelText;
    lbl.appendChild(inp);
    lbl.appendChild(sp);
    return lbl;
  }

  function isLibFiltered() {
    const f = state.libFilters;
    return (
      f.audioOnly ||
      f.mediaOnly ||
      f.customizableOnly ||
      f.hideAnime ||
      f.types.size < LIB_TYPES.length ||
      f.ratings.size < WE_RATINGS.length ||
      f.tags.size > 0
    );
  }

  function isWsFiltered() {
    const f = state.workshop.filters;
    return (
      f.approved ||
      f.audio ||
      f.customizable ||
      f.hideAnime ||
      f.types.size > 0 ||
      f.rating !== "Everyone" ||
      Boolean(f.resolution) ||
      f.genres.size > 0
    );
  }

  function updateFilterBadges() {
    const libBtn = document.getElementById("btn-lib-filters");
    const libLbl = document.getElementById("lib-filter-label");
    const lf = isLibFiltered();
    libBtn.classList.toggle("is-filtered", lf);
    libLbl.textContent = lf ? "Filter Results (Filtered)" : "Filter Results";

    const wsBtn = document.getElementById("btn-ws-filters");
    const wsLbl = document.getElementById("ws-filter-label");
    const wf = isWsFiltered();
    wsBtn.classList.toggle("is-filtered", wf);
    wsLbl.textContent = wf ? "Filter Results (Filtered)" : "Filter Results";
  }

  function fetchWorkshop(pageNum) {
    state.workshop.loading = true;
    state.workshop.error = null;
    renderWorkshop();

    const f = state.workshop.filters;
    const extraTags = [];
    if (f.approved) extraTags.push("Approved");
    if (f.audio) extraTags.push("Audio Responsive");
    if (f.customizable) extraTags.push("Customizable");
    if (f.resolution) extraTags.push(f.resolution);
    for (const g of f.genres) {
      if (!(f.hideAnime && g.toLowerCase() === "anime")) extraTags.push(g);
    }

    const typeArr = [...f.types];
    const primaryType = typeArr.length === 1 ? typeArr[0] : "";
    if (typeArr.length > 1) {
      for (const t of typeArr) extraTags.push(t);
    }

    post({
      cmd: "fetchWorkshop",
      query: {
        sort: document.getElementById("ws-sort").value || "trend",
        search: document.getElementById("ws-search-input").value.trim(),
        wallpaperType: primaryType,
        ageRating: f.rating || "Everyone",
        requiredTags: extraTags,
        hideAnime: Boolean(f.hideAnime),
        page: Math.max(1, pageNum || 1),
      },
    });
  }

  function selectedWallpaper() {
    return state.library.find((w) => w.key === state.selectedKey) || null;
  }

  function resetDraftFromSelected() {
    const wp = selectedWallpaper();
    state.draftProps = wp ? { ...(wp.overrides || {}) } : {};
  }

  function renderAll() {
    renderUpdateBanner();
    renderOnboarding();
    renderNavCounts();
    renderTopLiveStatus();
    renderGrid();
    renderInspector();
    renderDiscover();
    renderDisplays();
    renderSettings();
    renderStatusbar();
    updateFilterBadges();
  }

  function renderUpdateNotesHtml(rawNotes) {
    const lines = String(rawNotes || "")
      .split(/\r?\n/)
      .map((l) => l.trim())
      .filter((l) => l.length > 0 && !l.startsWith("**Full Changelog**"));
    if (lines.length === 0) {
      return "<ul><li>Performance improvements, compatibility fixes, and visual parity updates.</li></ul>";
    }
    const items = [];
    for (const raw of lines) {
      const cleaned = raw
        .replace(/^#+\s*/, "")
        .replace(/^[-*•]\s*/, "")
        .replace(/\*\*([^*]+)\*\*/g, "$1")
        .replace(/`([^`]+)`/g, "$1")
        .trim();
      if (!cleaned) continue;
      items.push(cleaned);
    }
    const ul = document.createElement("ul");
    for (const item of items.slice(0, 10)) {
      const li = document.createElement("li");
      li.textContent = item;
      ul.appendChild(li);
    }
    return ul;
  }

  function renderUpdateBanner() {
    const headerBtn = document.getElementById("btn-header-update");
    const headerLabel = document.getElementById("header-update-label");
    const modal = document.getElementById("update-modal");
    const upd = state.updateInfo;
    const prog = state.updateProgress;
    const hasUpdate = Boolean(upd && upd.updateAvailable);

    if (!hasUpdate) {
      headerBtn.hidden = true;
      modal.hidden = true;
      return;
    }

    const latestVer = upd.latestVersion || "New Version";
    const isBusy = Boolean(
      prog && (prog.stage === "connecting" || prog.stage === "downloading" || prog.stage === "verifying")
    );
    const isDone = Boolean(prog && prog.stage === "launching");
    const isErr = Boolean(prog && prog.stage === "error");

    headerBtn.hidden = false;
    if (isBusy) {
      headerLabel.textContent = prog.percent > 0 ? `Downloading ${prog.percent}%` : "Updating…";
    } else if (isDone) {
      headerLabel.textContent = "Installer Ready";
    } else {
      headerLabel.textContent = `Update ${latestVer}`;
    }

    modal.hidden = !state.updateModalOpen;
    if (!state.updateModalOpen) return;

    document.getElementById("upd-cur-ver").textContent = `v${state.appVersion}`;
    document.getElementById("upd-new-ver").textContent = latestVer;
    const sizeEl = document.getElementById("upd-size-pill");
    if (upd.msiSizeBytes && upd.msiSizeBytes > 0) {
      sizeEl.hidden = false;
      sizeEl.textContent = formatBytes(upd.msiSizeBytes);
    } else {
      sizeEl.hidden = true;
    }

    const notesBox = document.getElementById("upd-notes-box");
    notesBox.innerHTML = "";
    const rendered = renderUpdateNotesHtml(upd.releaseNotes);
    if (typeof rendered === "string") {
      notesBox.innerHTML = rendered;
    } else {
      notesBox.appendChild(rendered);
    }

    const progCard = document.getElementById("upd-progress-card");
    const errBox = document.getElementById("upd-error-box");
    const installBtn = document.getElementById("btn-update-install");
    const dismissBtn = document.getElementById("btn-update-dismiss");

    if (isErr) {
      progCard.hidden = true;
      errBox.hidden = false;
      errBox.textContent = prog.message || "Failed to download the update installer.";
      installBtn.disabled = false;
      installBtn.textContent = "Retry Download";
      dismissBtn.textContent = "Later";
    } else if (isBusy || isDone) {
      errBox.hidden = true;
      progCard.hidden = false;
      const pct = Math.max(0, Math.min(100, Number(prog.percent || 0)));
      const fill = document.getElementById("upd-progress-fill");
      const isIndet = prog.stage === "connecting" || (prog.stage === "downloading" && !prog.totalBytes);
      fill.classList.toggle("is-indeterminate", isIndet);
      fill.style.width = `${pct}%`;

      document.getElementById("upd-progress-stage").textContent = prog.message || "Downloading…";
      document.getElementById("upd-progress-pct").textContent = isIndet ? "…" : `${pct}%`;
      const bytesText = prog.totalBytes > 0
        ? `${formatBytes(prog.downloadedBytes)} / ${formatBytes(prog.totalBytes)}`
        : (prog.downloadedBytes > 0 ? `${formatBytes(prog.downloadedBytes)} downloaded` : "Connecting…");
      document.getElementById("upd-progress-bytes").textContent = bytesText;
      document.getElementById("upd-progress-hint").textContent = isDone
        ? "Setup Wizard launched"
        : (upd.msiName || "Verified MSI installer");

      installBtn.disabled = true;
      installBtn.textContent = isDone ? "Installer Launched" : `Downloading ${pct}%…`;
      dismissBtn.textContent = isDone ? "Close" : "Hide";
    } else {
      errBox.hidden = true;
      progCard.hidden = true;
      installBtn.disabled = false;
      installBtn.textContent = upd.msiUrl ? "Download & Install" : "Open Download Page";
      dismissBtn.textContent = "Later";
    }
  }

  function fetchExternalSource(src, pageNum) {
    const ext = state.external[src];
    if (!ext) return;
    ext.loading = true;
    ext.error = null;
    ext.search = document.getElementById("ws-search-input").value.trim();
    if (state.discoverSource === src) {
      renderExternalSource(src);
    }
    post({
      cmd: "fetchExternalSource",
      query: {
        source: src,
        search: ext.search,
        category: ext.category || "",
        sort: src === "wallhaven" ? (document.getElementById("ext-sort").value || "toplist") : "",
        resolution: src === "wallhaven" ? (document.getElementById("ext-res").value || "") : "",
        hideAnime: src === "wallhaven" ? Boolean(document.getElementById("ext-hide-anime").checked) : false,
        page: Math.max(1, pageNum || 1),
      },
    });
  }

  function renderExternalCategoryBar(src) {
    const bar = document.getElementById("ext-cat-bar");
    if (!bar) return;
    const meta = EXTERNAL_SOURCE_META[src];
    const cats = meta && Array.isArray(meta.categories) ? meta.categories : null;
    if (!isExternalDiscoverSource(src) || !cats || cats.length === 0) {
      bar.hidden = true;
      bar.innerHTML = "";
      return;
    }
    const ext = state.external[src];
    const activeCat = (ext && ext.category) || "";
    bar.hidden = false;
    bar.innerHTML = "";
    const frag = document.createDocumentFragment();
    for (const cat of cats) {
      const btn = document.createElement("button");
      btn.type = "button";
      btn.className = "ext-cat-chip";
      if (cat.id === activeCat) btn.classList.add("is-active");
      btn.textContent = cat.label;
      btn.addEventListener("click", () => {
        if (!state.external[src]) return;
        state.external[src].category = cat.id;
        // Clear search box when clicking a category pill so the category listing loads cleanly.
        const inp = document.getElementById("ws-search-input");
        const clr = document.getElementById("ws-search-clear");
        if (inp) inp.value = "";
        if (clr) clr.hidden = true;
        state.external[src].search = "";
        renderExternalCategoryBar(src);
        fetchExternalSource(src, 1);
      });
      frag.appendChild(btn);
    }
    bar.appendChild(frag);
  }

  function renderWorkshopGuideBanner() {
    const banner = document.getElementById("ws-guide-banner");
    const text = document.getElementById("ws-guide-text");
    const isWs = state.discoverSource === "workshop";
    const dismissed = Boolean(state.settings && state.settings.workshopNoticeDismissed);
    const shouldShow = isWs && (state.workshopGuideForceShow || !dismissed);
    banner.hidden = !shouldShow;
    if (!shouldShow) return;

    if (state.weInstalled) {
      text.innerHTML =
        "<strong>Wallpaper Engine detected on Steam.</strong> Click <strong>Subscribe in Steam</strong> on any item below and Steam will download it — Wallpaper Rust watches your Workshop folder and adds it to <strong>Installed</strong> automatically. You can also browse our 100% free built-in sources without Steam:";
    } else {
      text.innerHTML =
        "<strong>Steam Workshop downloads require Wallpaper Engine on Steam</strong> (not detected on this PC). You can still browse here, or use the free sources below:";
    }
  }

  function setDiscoverSource(src) {
    const valid = ["workshop", "wallhaven", "moewalls", "motionbgs", "nasa", "wikimedia", "free"];
    const next = valid.includes(src) ? src : "workshop";
    const prev = state.discoverSource;
    const searchInp = document.getElementById("ws-search-input");
    const searchClear = document.getElementById("ws-search-clear");

    if (isExternalDiscoverSource(prev)) {
      state.external[prev].search = searchInp.value;
    }

    state.discoverSource = next;
    document.querySelectorAll("#discover-source-pivot .win-seg").forEach((b) => {
      b.classList.toggle("is-active", b.dataset.discoverSrc === next);
    });

    const isWs = next === "workshop";
    const isFree = next === "free";
    const isExt = isExternalDiscoverSource(next);
    const isWh = next === "wallhaven";

    document.getElementById("ws-search-wrap").hidden = isFree;
    document.getElementById("ws-btn-search").hidden = isFree;
    document.getElementById("btn-ws-filters").hidden = !isWs;
    document.getElementById("btn-ws-guide-help").hidden = !isWs;
    document.getElementById("ws-sort").hidden = !isWs;
    document.getElementById("ext-sort").hidden = !isWh;
    document.getElementById("ext-res").hidden = !isWh;
    document.getElementById("ext-hide-anime-wrap").hidden = !isWh;
    document.getElementById("ws-pager").hidden = isFree;
    document.getElementById("discover-free-note").hidden = !isFree;

    if (isExt) {
      searchInp.placeholder = EXTERNAL_SOURCE_META[next].placeholder;
      if (prev !== next) {
        searchInp.value = state.external[next].search || "";
        searchClear.hidden = searchInp.value.length === 0;
      }
    } else if (isWs) {
      searchInp.placeholder = "Search Steam Workshop…";
      if (prev !== next && isExternalDiscoverSource(prev)) {
        searchInp.value = "";
        searchClear.hidden = true;
      }
    }

    renderExternalCategoryBar(next);
    renderWorkshopGuideBanner();

    const drawer = document.getElementById("ws-filter-drawer");
    if (!isWs) {
      drawer.hidden = true;
    } else {
      const btn = document.getElementById("btn-ws-filters");
      drawer.hidden = !btn.classList.contains("is-open");
      if (!state.workshop.loaded && !state.workshop.loading) {
        fetchWorkshop(1);
      }
    }

    if (isExt && !state.external[next].loaded && !state.external[next].loading) {
      fetchExternalSource(next, 1);
    }

    renderDiscover();
  }

  function renderDiscover() {
    renderWorkshopGuideBanner();
    if (state.discoverSource === "free") {
      renderFreeCatalog();
    } else if (isExternalDiscoverSource(state.discoverSource)) {
      renderExternalSource(state.discoverSource);
    } else {
      renderWorkshop();
    }
  }

  function renderExternalSource(src) {
    const ext = state.external[src];
    const meta = EXTERNAL_SOURCE_META[src];
    if (!ext || !meta) return;

    const loading = document.getElementById("ws-loading");
    const grid = document.getElementById("ws-grid");
    const empty = document.getElementById("ws-empty");
    const emptyTitle = document.getElementById("ws-empty-title");
    const emptySub = document.getElementById("ws-empty-sub");
    const retryBtn = document.getElementById("ws-btn-retry");

    loading.textContent = meta.loadingText;
    loading.hidden = !ext.loading;
    document.getElementById("ws-prev").disabled = ext.loading || ext.page <= 1;
    document.getElementById("ws-next").disabled = ext.loading || ext.page >= ext.totalPages;
    document.getElementById("ws-page-label").textContent =
      ext.totalCount > 0
        ? `Page ${ext.page} / ${Math.min(ext.totalPages, 999)} (${formatCount(ext.totalCount)})`
        : `Page ${ext.page}`;

    grid.innerHTML = "";
    if (ext.loading) {
      empty.hidden = true;
      if (retryBtn) retryBtn.hidden = true;
      renderExternalInspector(src);
      return;
    }

    if (ext.error) {
      empty.hidden = false;
      emptyTitle.textContent = `Could not load ${meta.label}`;
      emptySub.textContent = ext.error;
      if (retryBtn) retryBtn.hidden = false;
      renderExternalInspector(src);
      return;
    }

    if (retryBtn) retryBtn.hidden = true;
    empty.hidden = ext.items.length > 0;
    if (ext.items.length === 0) {
      emptyTitle.textContent = meta.emptyTitle;
      emptySub.textContent = meta.emptySub;
    }

    const frag = document.createDocumentFragment();
    for (const item of ext.items) {
      const card = document.createElement("div");
      card.className = "wp-card";
      if (item.id === ext.selectedId) card.classList.add("is-selected");
      card.tabIndex = 0;

      if (item.previewUrl) {
        const img = document.createElement("img");
        img.className = "wp-card-img";
        img.loading = "lazy";
        img.decoding = "async";
        img.referrerPolicy = "no-referrer";
        img.src = item.previewUrl;
        img.alt = item.title;
        card.appendChild(img);
      } else {
        const ph = document.createElement("div");
        ph.className = "wp-card-placeholder";
        ph.textContent = item.wallpaperType || "Media";
        card.appendChild(ph);
      }

      const footer = document.createElement("div");
      footer.className = "wp-card-footer";
      if (item.installed) {
        const dot = document.createElement("span");
        dot.className = "card-live-dot";
        dot.title = "Downloaded in Installed";
        footer.appendChild(dot);
      }
      const t = document.createElement("div");
      t.className = "wp-card-title";
      t.textContent = item.title;
      footer.appendChild(t);
      card.appendChild(footer);

      card.addEventListener("click", () => {
        if (ext.selectedId !== item.id) {
          ext.selectedId = item.id;
          for (const el of grid.children) {
            el.classList.toggle("is-selected", el === card);
          }
          renderExternalInspector(src);
        }
      });

      card.addEventListener("dblclick", () => {
        ext.selectedId = item.id;
        triggerExternalPrimaryAction(item);
      });

      frag.appendChild(card);
    }
    grid.appendChild(frag);
    renderExternalInspector(src);
  }

  function renderExternalInspector(src) {
    const ext = state.external[src];
    const meta = EXTERNAL_SOURCE_META[src];
    const empty = document.getElementById("ws-insp-empty");
    const body = document.getElementById("ws-insp-body");
    const item = ext && ext.items.find((i) => i.id === ext.selectedId);

    if (!item) {
      empty.hidden = false;
      body.hidden = true;
      empty.querySelector(".inspector-empty-title").textContent = meta ? meta.label : "Discover";
      empty.querySelector("p").textContent = "Select any wallpaper to inspect details and download with 1 click.";
      return;
    }

    empty.hidden = true;
    body.hidden = false;

    const img = document.getElementById("ws-insp-preview");
    img.referrerPolicy = "no-referrer";
    if (img.src !== item.previewUrl) img.src = item.previewUrl;
    img.alt = item.title;
    document.getElementById("ws-insp-title").textContent = item.title;
    document.getElementById("ws-insp-type").textContent = item.wallpaperType || "Video";

    const resEl = document.getElementById("ws-insp-res");
    if (item.resolution) {
      resEl.hidden = false;
      resEl.textContent = item.resolution;
    } else {
      resEl.hidden = true;
    }

    document.getElementById("ws-insp-size").textContent =
      item.fileSizeBytes > 0 ? formatBytes(item.fileSizeBytes) : (item.license || "Free");
    document.getElementById("ws-insp-subs").textContent =
      item.installed ? "Downloaded" : (item.license || "Free");
    document.getElementById("ws-insp-desc").textContent = item.description || "";
    document.getElementById("ws-insp-id").textContent =
      `${item.author || meta.label} · ${item.license || "Open"} · ID: ${item.id}`;

    const tagsEl = document.getElementById("ws-insp-tags");
    tagsEl.innerHTML = "";
    for (const tag of item.tags || []) {
      const chip = document.createElement("span");
      chip.className = "meta-chip";
      chip.textContent = tag;
      tagsEl.appendChild(chip);
    }

    const subBtn = document.getElementById("ws-btn-subscribe");
    const browserBtn = document.getElementById("ws-btn-browser");
    const dlBtn = document.getElementById("ws-btn-steam-downloads");
    const hint = document.getElementById("ws-insp-hint");
    const isDownloading = state.downloadingExternalIds.has(item.id);

    browserBtn.hidden = !item.sourceUrl;
    browserBtn.textContent = "Source";
    if (dlBtn) dlBtn.hidden = true;

    subBtn.disabled = isDownloading;
    if (isDownloading) {
      const prog = state.externalDownloadProgress.get(item.id);
      subBtn.textContent = prog && prog.percent > 0 && prog.stage === "downloading"
        ? `Downloading ${prog.percent}%…`
        : "Downloading…";
      hint.textContent = "Saving to your local library — it will apply on your desktop automatically once ready.";
    } else if (item.installed) {
      subBtn.textContent = "Apply Installed Wallpaper";
      hint.textContent = "Saved locally in your Installed library — works offline with zero re-downloading.";
    } else {
      subBtn.textContent = "Download & Apply";
      hint.textContent = `Downloads from ${meta.label} (${item.license || "Open License"}).`;
    }
    renderExternalDownloadProgress(src);
  }

  function renderExternalDownloadProgress(src) {
    const box = document.getElementById("ws-dl-progress");
    if (!box) return;
    const ext = state.external[src];
    const item = ext && ext.items.find((i) => i.id === ext.selectedId);
    const active = Boolean(item && state.downloadingExternalIds.has(item.id));
    box.hidden = !active;
    if (!active) return;

    const prog = state.externalDownloadProgress.get(item.id) || {
      stage: "connecting",
      percent: 0,
      downloadedBytes: 0,
      totalBytes: item.fileSizeBytes || 0,
      message: "Connecting…",
    };
    const isIndet = prog.stage === "connecting" || (prog.stage === "downloading" && !prog.totalBytes);
    const pct = Math.max(0, Math.min(100, Number(prog.percent || 0)));

    document.getElementById("ws-dl-stage").textContent = prog.message || "Downloading…";
    document.getElementById("ws-dl-pct").textContent = isIndet ? "…" : `${pct}%`;
    const fill = document.getElementById("ws-dl-fill");
    fill.classList.toggle("is-indeterminate", isIndet);
    fill.style.width = `${pct}%`;

    const bytesText = prog.stage === "saving"
      ? "Writing project metadata & launching…"
      : prog.totalBytes > 0
        ? `${formatBytes(prog.downloadedBytes)} / ${formatBytes(prog.totalBytes)}`
        : (prog.downloadedBytes > 0 ? `${formatBytes(prog.downloadedBytes)} downloaded` : "Establishing secure connection…");
    document.getElementById("ws-dl-bytes").textContent = bytesText;

    const subBtn = document.getElementById("ws-btn-subscribe");
    if (subBtn && subBtn.disabled) {
      subBtn.textContent = prog.stage === "saving"
        ? "Applying…"
        : (!isIndet && pct > 0 ? `Downloading ${pct}%…` : "Downloading…");
    }
  }

  function triggerExternalPrimaryAction(item) {
    if (!item || state.downloadingExternalIds.has(item.id)) return;
    if (item.installed) {
      const local = state.library.find((w) => w.id === item.id);
      if (local) {
        state.selectedKey = local.key;
        post({
          cmd: "applyWallpaper",
          path: local.path,
          title: local.title,
          save_default: true,
        });
        return;
      }
    }
    state.downloadingExternalIds.add(item.id);
    state.externalDownloadProgress.set(item.id, {
      id: item.id,
      stage: "connecting",
      percent: 0,
      downloadedBytes: 0,
      totalBytes: item.fileSizeBytes || 0,
      message: item.source === "nasa"
        ? "Resolving NASA HD video stream…"
        : item.source === "moewalls" || item.source === "motionbgs"
          ? "Resolving live wallpaper video stream…"
          : "Connecting to media server…",
    });
    if (isExternalDiscoverSource(state.discoverSource)) {
      renderExternalInspector(state.discoverSource);
    }
    post({ cmd: "downloadExternalWallpaper", item, apply: true });
  }

  function renderFreeCatalog() {
    const grid = document.getElementById("ws-grid");
    const loading = document.getElementById("ws-loading");
    const empty = document.getElementById("ws-empty");
    const retryBtn = document.getElementById("ws-btn-retry");
    if (retryBtn) retryBtn.hidden = true;
    loading.hidden = true;
    grid.innerHTML = "";
    empty.hidden = state.catalog.length > 0;

    const frag = document.createDocumentFragment();
    for (const item of state.catalog) {
      const card = document.createElement("div");
      card.className = "wp-card";
      if (item.id === state.catalogSelectedId) card.classList.add("is-selected");
      card.tabIndex = 0;

      const img = document.createElement("img");
      img.className = "wp-card-img";
      img.src = item.previewDataUri;
      img.alt = item.title;
      card.appendChild(img);

      const footer = document.createElement("div");
      footer.className = "wp-card-footer";
      if (item.installed) {
        const dot = document.createElement("span");
        dot.className = "card-live-dot";
        dot.title = "Installed in library";
        footer.appendChild(dot);
      }
      const t = document.createElement("div");
      t.className = "wp-card-title";
      t.textContent = item.title;
      footer.appendChild(t);
      card.appendChild(footer);

      card.addEventListener("click", () => {
        state.catalogSelectedId = item.id;
        renderFreeCatalog();
      });
      card.addEventListener("dblclick", () => {
        state.catalogSelectedId = item.id;
        post({ cmd: "installCatalogItem", id: item.id, apply: true });
      });

      frag.appendChild(card);
    }
    grid.appendChild(frag);
    renderFreeCatalogInspector();
  }

  function renderFreeCatalogInspector() {
    const empty = document.getElementById("ws-insp-empty");
    const body = document.getElementById("ws-insp-body");
    const item = state.catalog.find((c) => c.id === state.catalogSelectedId);
    if (!item) {
      empty.hidden = false;
      body.hidden = true;
      empty.querySelector(".inspector-empty-title").textContent = "Steam Workshop";
      empty.querySelector("p").textContent = "Select any wallpaper to inspect details and subscribe via your Steam client.";
      return;
    }
    empty.hidden = true;
    body.hidden = false;

    const img = document.getElementById("ws-insp-preview");
    if (img.src !== item.previewDataUri) img.src = item.previewDataUri;
    img.alt = item.title;
    document.getElementById("ws-insp-title").textContent = item.title;
    document.getElementById("ws-insp-type").textContent = item.wallpaperType;
    const resEl = document.getElementById("ws-insp-res");
    resEl.hidden = false;
    resEl.textContent = "Free · MIT";
    document.getElementById("ws-insp-size").textContent = item.audioReactive ? "Audio Reactive" : "Interactive";
    document.getElementById("ws-insp-subs").textContent = item.installed ? "Installed" : "Ready";
    document.getElementById("ws-insp-desc").textContent = item.description || "";
    document.getElementById("ws-insp-id").textContent = `Catalog ID: ${item.id}`;

    const tagsEl = document.getElementById("ws-insp-tags");
    tagsEl.innerHTML = "";
    for (const tag of item.tags || []) {
      const chip = document.createElement("span");
      chip.className = "meta-chip";
      chip.textContent = tag;
      tagsEl.appendChild(chip);
    }

    const subBtn = document.getElementById("ws-btn-subscribe");
    const browserBtn = document.getElementById("ws-btn-browser");
    const dlBtn = document.getElementById("ws-btn-steam-downloads");
    const hint = document.getElementById("ws-insp-hint");
    const dlProg = document.getElementById("ws-dl-progress");
    if (dlProg) dlProg.hidden = true;
    subBtn.disabled = false;
    browserBtn.hidden = true;
    if (dlBtn) dlBtn.hidden = true;
    if (item.installed) {
      subBtn.textContent = "Apply Wallpaper";
      hint.textContent = "Installed locally — customizable colors & controls are available in Installed.";
    } else {
      subBtn.textContent = "Install & Apply";
      hint.textContent = "Installs instantly into your library with 1 click — no Steam or Wallpaper Engine required.";
    }
  }

  function renderNavCounts() {
    document.getElementById("nav-count").textContent = String(state.library.length);
    const favCount = state.library.filter((w) => w.isFavorite).length;
    document.getElementById("nav-fav-count").textContent = String(favCount);
  }

  function renderTopLiveStatus() {
    const dot = document.getElementById("status-dot");
    const title = document.getElementById("live-title");
    const meta = document.getElementById("live-meta");
    const btnPause = document.getElementById("btn-pause");
    const btnMute = document.getElementById("btn-mute");
    const btnReload = document.getElementById("btn-reload");
    const iconPause = document.getElementById("icon-pause");

    dot.className = `status-dot is-${state.status.state || "stopped"}`;
    const hasActive = Boolean(state.status.activePath);
    const ramText = state.status.memoryMb != null ? `${state.status.memoryMb.toFixed(1)} MB` : "0 MB";

    if (state.status.state === "running") {
      title.textContent = state.status.activeTitle || "Active Wallpaper";
      meta.textContent = ramText;
    } else if (state.status.state === "paused") {
      title.textContent = state.status.activeTitle || "Wallpaper";
      meta.textContent = "Paused";
    } else if (state.status.state === "error") {
      title.textContent = "Worker error";
      meta.textContent = "ERR";
    } else {
      title.textContent = "No wallpaper";
      meta.textContent = "Idle";
    }

    btnPause.disabled = !hasActive;
    btnReload.disabled = !hasActive;
    btnPause.classList.toggle("is-active", Boolean(state.status.paused));
    btnMute.classList.toggle("is-active", Boolean(state.status.muted));

    if (state.status.paused) {
      iconPause.innerHTML = '<path d="M3.5 2L12 7L3.5 12V2Z"/>';
    } else {
      iconPause.innerHTML = '<rect x="3" y="2.2" width="2.8" height="9.6" rx="0.8"/><rect x="8.2" y="2.2" width="2.8" height="9.6" rx="0.8"/>';
    }
  }

  function getFilteredLibrary() {
    const q = state.search.trim().toLowerCase();
    const f = state.libFilters;
    const favoritesOnly = state.view === "favorites";
    const list = state.library.filter((w) => {
      if (favoritesOnly && !w.isFavorite) return false;
      if (f.audioOnly && !w.audioReactive) return false;
      if (f.mediaOnly && !w.mediaIntegration) return false;
      if (f.customizableOnly && (!w.properties || w.properties.length === 0)) return false;
      if (f.hideAnime && (w.tags || []).some((t) => String(t).toLowerCase() === "anime")) return false;
      if (f.types.size > 0 && !f.types.has(w.wallpaperType)) return false;
      if (f.ratings.size < WE_RATINGS.length) {
        const rating = w.contentRating || "Everyone";
        if (!f.ratings.has(rating)) return false;
      }
      if (f.tags.size > 0) {
        const wtags = (w.tags || []).map((t) => t.toLowerCase());
        const hit = [...f.tags].some((t) => wtags.includes(t.toLowerCase()));
        if (!hit) return false;
      }
      if (q) {
        const hay = `${w.title} ${w.id} ${w.wallpaperType} ${w.source} ${(w.tags || []).join(" ")}`.toLowerCase();
        if (!hay.includes(q)) return false;
      }
      return true;
    });

    list.sort((a, b) => {
      if (state.sortBy === "type") return a.wallpaperType.localeCompare(b.wallpaperType) || a.title.localeCompare(b.title);
      if (state.sortBy === "source") return a.source.localeCompare(b.source) || a.title.localeCompare(b.title);
      return a.title.localeCompare(b.title);
    });
    return list;
  }

  // Persistent DOM cache keyed by stable wallpaper key (`wp_<16-hex>`) so adding/updating
  // wallpapers while the app is open NEVER tears down, reloads, or scrambles existing thumbnails.
  const libraryCardCache = new Map();
  let hoveredAnimCard = null;
  let hoverAnimTimer = null;

  function stopHoverAnimation(card) {
    if (hoverAnimTimer) {
      clearTimeout(hoverAnimTimer);
      hoverAnimTimer = null;
    }
    const target = card || hoveredAnimCard;
    if (!target) return;
    const refs = target._refs;
    if (refs && refs.img && refs.thumbUrl && refs.img.src !== refs.thumbUrl) {
      refs.img.src = refs.thumbUrl;
    }
    if (hoveredAnimCard === target) hoveredAnimCard = null;
  }

  function updateCardSelection(prevKey, nextKey) {
    if (prevKey && prevKey !== nextKey) {
      const oldCard = libraryCardCache.get(prevKey);
      if (oldCard) oldCard.classList.remove("is-selected");
    }
    if (nextKey) {
      const newCard = libraryCardCache.get(nextKey);
      if (newCard) newCard.classList.add("is-selected");
    }
  }

  function createWallpaperCard(wp) {
    const card = document.createElement("div");
    card.className = "wp-card";
    card.dataset.wpKey = wp.key;
    card.tabIndex = 0;

    const mediaSlot = document.createElement("div");
    mediaSlot.className = "wp-card-media-slot";
    card.appendChild(mediaSlot);

    const favBtn = document.createElement("button");
    favBtn.className = "card-fav-btn";
    favBtn.innerHTML = '<svg width="13" height="13" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4"><path d="M8 2.2L9.75 5.75L13.7 6.32L10.85 9.1L11.52 13.02L8 11.17L4.48 13.02L5.15 9.1L2.3 6.32L6.25 5.75L8 2.2Z" stroke-linejoin="round"/></svg>';
    favBtn.addEventListener("click", (e) => {
      e.stopPropagation();
      const cur = card._wpData;
      if (cur) post({ cmd: "toggleFavorite", path: cur.path });
    });
    card.appendChild(favBtn);

    const footer = document.createElement("div");
    footer.className = "wp-card-footer";
    const liveDot = document.createElement("span");
    liveDot.className = "card-live-dot";
    liveDot.hidden = true;
    footer.appendChild(liveDot);
    const titleEl = document.createElement("div");
    titleEl.className = "wp-card-title";
    footer.appendChild(titleEl);
    card.appendChild(footer);

    // Animate GIF previews ONLY on the single card currently hovered (after 140ms debounce
    // so rapid scrolling across 100+ cards never triggers unnecessary GIF decodes).
    card.addEventListener("mouseenter", () => {
      const cur = card._wpData;
      const refs = card._refs;
      if (!cur || !cur.previewIsAnimated || !cur.previewUrl || !refs || !refs.img) return;
      stopHoverAnimation();
      hoverAnimTimer = setTimeout(() => {
        hoverAnimTimer = null;
        if (card.matches(":hover") && card._refs && card._refs.img && cur.previewUrl) {
          hoveredAnimCard = card;
          card._refs.img.src = cur.previewUrl;
        }
      }, 140);
    });
    card.addEventListener("mouseleave", () => {
      if (hoverAnimTimer) {
        clearTimeout(hoverAnimTimer);
        hoverAnimTimer = null;
      }
      if (hoveredAnimCard === card) {
        stopHoverAnimation(card);
      }
    });

    card.addEventListener("click", () => {
      const cur = card._wpData;
      if (cur && state.selectedKey !== cur.key) {
        const prevKey = state.selectedKey;
        state.selectedKey = cur.key;
        resetDraftFromSelected();
        updateCardSelection(prevKey, cur.key);
        renderInspector();
      }
    });

    card.addEventListener("dblclick", () => {
      const cur = card._wpData;
      if (cur) {
        const prevKey = state.selectedKey;
        state.selectedKey = cur.key;
        updateCardSelection(prevKey, cur.key);
        applySelectedWallpaper(true);
      }
    });

    card.addEventListener("contextmenu", (e) => {
      const cur = card._wpData;
      if (!cur) return;
      e.preventDefault();
      e.stopPropagation();
      const prevKey = state.selectedKey;
      state.selectedKey = cur.key;
      state.ctxTargetKey = cur.key;
      resetDraftFromSelected();
      updateCardSelection(prevKey, cur.key);
      renderInspector();
      openContextMenu(e.clientX, e.clientY, cur);
    });

    card._refs = {
      mediaSlot,
      favBtn,
      liveDot,
      titleEl,
      img: null,
      thumbUrl: null,
      previewUrl: null,
      placeholderType: null,
    };
    return card;
  }

  function syncWallpaperCard(card, wp, activeNorm) {
    card._wpData = wp;
    const { mediaSlot, favBtn, liveDot, titleEl } = card._refs;
    card.classList.toggle("is-selected", wp.key === state.selectedKey);

    const staticUrl = wp.previewThumbUrl || wp.previewUrl || null;
    if (staticUrl) {
      if (card._refs.thumbUrl !== staticUrl) {
        if (hoveredAnimCard === card) stopHoverAnimation(card);
        mediaSlot.innerHTML = "";
        const img = document.createElement("img");
        img.className = "wp-card-img";
        img.decoding = "async";
        img.alt = wp.title;
        img.addEventListener("error", () => {
          if (!img.dataset.retried) {
            img.dataset.retried = "1";
            setTimeout(() => {
              if (card._refs.thumbUrl === staticUrl) {
                const sep = staticUrl.includes("?") ? "&" : "?";
                img.src = `${staticUrl}${sep}r=${Date.now()}`;
              }
            }, 1200);
          }
        });
        img.src = staticUrl;
        mediaSlot.appendChild(img);
        card._refs.img = img;
        card._refs.thumbUrl = staticUrl;
        card._refs.previewUrl = wp.previewUrl || null;
        card._refs.placeholderType = null;
      } else {
        card._refs.previewUrl = wp.previewUrl || null;
      }
    } else if (card._refs.placeholderType !== wp.wallpaperType || card._refs.thumbUrl !== null) {
      if (hoveredAnimCard === card) stopHoverAnimation(card);
      mediaSlot.innerHTML = "";
      const ph = document.createElement("div");
      ph.className = "wp-card-placeholder";
      ph.textContent = wp.wallpaperType;
      mediaSlot.appendChild(ph);
      card._refs.img = null;
      card._refs.thumbUrl = null;
      card._refs.previewUrl = null;
      card._refs.placeholderType = wp.wallpaperType;
    }

    favBtn.classList.toggle("is-fav", Boolean(wp.isFavorite));
    favBtn.title = wp.isFavorite ? "Remove from Favorites" : "Add to Favorites";

    const isLive = Boolean(activeNorm && wp.normKey === activeNorm && state.status.state !== "stopped");
    liveDot.hidden = !isLive;
    liveDot.className = "card-live-dot" + (state.status.paused ? " is-paused" : "");
    if (titleEl.textContent !== wp.title) {
      titleEl.textContent = wp.title;
    }
  }

  function renderGrid() {
    const grid = document.getElementById("wallpaper-grid");
    const gridScroll = grid ? grid.closest(".grid-scroll") : null;
    const savedScrollTop = gridScroll ? gridScroll.scrollTop : 0;
    const empty = document.getElementById("empty-state");
    const emptyTitle = document.getElementById("empty-title");
    const emptySub = document.getElementById("empty-sub");
    const items = getFilteredLibrary();
    const activeNorm = normPath(state.status.activePath);

    grid.className = `wallpaper-grid is-${state.density}`;
    empty.hidden = items.length > 0;
    if (items.length === 0) {
      if (state.view === "favorites") {
        emptyTitle.textContent = "No favorite wallpapers yet";
        emptySub.textContent = "Hover any wallpaper tile and click the star icon to pin favorites.";
      } else {
        emptyTitle.textContent = "No wallpapers match this filter";
        emptySub.textContent = "Adjust your search or Filter Results settings.";
      }
    }

    // Prune cache entries for wallpapers removed from the library entirely.
    const allLibraryKeys = new Set(state.library.map((w) => w.key));
    for (const cachedKey of [...libraryCardCache.keys()]) {
      if (!allLibraryKeys.has(cachedKey)) {
        const el = libraryCardCache.get(cachedKey);
        if (el && el.parentNode === grid) grid.removeChild(el);
        libraryCardCache.delete(cachedKey);
      }
    }

    // Reconcile visible cards in exact sorted order without recreating existing <img> nodes.
    const visibleKeys = new Set(items.map((w) => w.key));
    for (let child = grid.firstElementChild; child; ) {
      const next = child.nextElementSibling;
      if (!visibleKeys.has(child.dataset.wpKey)) {
        grid.removeChild(child);
      }
      child = next;
    }

    let cursor = grid.firstElementChild;
    for (const wp of items) {
      let card = libraryCardCache.get(wp.key);
      if (!card) {
        card = createWallpaperCard(wp);
        libraryCardCache.set(wp.key, card);
      }
      syncWallpaperCard(card, wp, activeNorm);
      if (card === cursor) {
        cursor = cursor.nextElementSibling;
      } else {
        grid.insertBefore(card, cursor);
      }
    }
    if (gridScroll && Math.abs(gridScroll.scrollTop - savedScrollTop) > 1) {
      gridScroll.scrollTop = savedScrollTop;
    }
  }

  function renderWorkshop() {
    const loading = document.getElementById("ws-loading");
    const grid = document.getElementById("ws-grid");
    const empty = document.getElementById("ws-empty");
    const emptyTitle = document.getElementById("ws-empty-title");
    const emptySub = document.getElementById("ws-empty-sub");
    const retryBtn = document.getElementById("ws-btn-retry");
    const ws = state.workshop;

    loading.textContent = "Loading Steam Workshop catalog…";
    loading.hidden = !ws.loading;
    document.getElementById("ws-prev").disabled = ws.loading || ws.page <= 1;
    document.getElementById("ws-next").disabled = ws.loading || ws.page >= ws.totalPages;
    document.getElementById("ws-page-label").textContent =
      ws.totalCount > 0
        ? `Page ${ws.page} / ${Math.min(ws.totalPages, 999)} (${formatCount(ws.totalCount)})`
        : `Page ${ws.page}`;

    grid.innerHTML = "";
    if (ws.loading) {
      empty.hidden = true;
      if (retryBtn) retryBtn.hidden = true;
      renderWorkshopInspector();
      return;
    }

    if (ws.error) {
      empty.hidden = false;
      emptyTitle.textContent = "Could not load Steam Workshop";
      emptySub.textContent = ws.error;
      if (retryBtn) retryBtn.hidden = false;
      renderWorkshopInspector();
      return;
    }

    if (retryBtn) retryBtn.hidden = true;
    empty.hidden = ws.items.length > 0;
    if (ws.items.length === 0) {
      emptyTitle.textContent = "No matching Workshop wallpapers";
      emptySub.textContent = "Try broadening your search keyword or resetting filters.";
    }

    const frag = document.createDocumentFragment();
    for (const item of ws.items) {
      const card = document.createElement("div");
      card.className = "wp-card";
      if (item.id === ws.selectedId) card.classList.add("is-selected");
      card.tabIndex = 0;

      if (item.previewUrl) {
        const img = document.createElement("img");
        img.className = "wp-card-img";
        img.loading = "lazy";
        img.decoding = "async";
        img.referrerPolicy = "no-referrer";
        img.src = item.previewUrl;
        img.alt = item.title;
        card.appendChild(img);
      } else {
        const ph = document.createElement("div");
        ph.className = "wp-card-placeholder";
        ph.textContent = item.wallpaperType;
        card.appendChild(ph);
      }

      const footer = document.createElement("div");
      footer.className = "wp-card-footer";
      if (item.installed) {
        const dot = document.createElement("span");
        dot.className = "card-live-dot";
        dot.title = "Installed in library";
        footer.appendChild(dot);
      }
      const t = document.createElement("div");
      t.className = "wp-card-title";
      t.textContent = item.title;
      footer.appendChild(t);
      card.appendChild(footer);

      card.addEventListener("click", () => {
        if (ws.selectedId !== item.id) {
          ws.selectedId = item.id;
          for (const el of grid.children) {
            el.classList.toggle("is-selected", el === card);
          }
          renderWorkshopInspector();
        }
      });

      card.addEventListener("dblclick", () => {
        ws.selectedId = item.id;
        triggerWorkshopPrimaryAction(item);
      });

      frag.appendChild(card);
    }
    grid.appendChild(frag);
    renderWorkshopInspector();
  }

  function renderWorkshopInspector() {
    const empty = document.getElementById("ws-insp-empty");
    const body = document.getElementById("ws-insp-body");
    const item = state.workshop.items.find((i) => i.id === state.workshop.selectedId);

    if (!item) {
      empty.hidden = false;
      body.hidden = true;
      empty.querySelector(".inspector-empty-title").textContent = "Steam Workshop";
      empty.querySelector("p").textContent = "Select any wallpaper to inspect details and subscribe via your Steam client.";
      return;
    }

    empty.hidden = true;
    body.hidden = false;

    const img = document.getElementById("ws-insp-preview");
    img.referrerPolicy = "no-referrer";
    if (img.src !== item.previewUrl) img.src = item.previewUrl;
    img.alt = item.title;
    document.getElementById("ws-insp-title").textContent = item.title;
    document.getElementById("ws-insp-type").textContent = item.wallpaperType;
    const resEl = document.getElementById("ws-insp-res");
    if (item.resolution) {
      resEl.hidden = false;
      resEl.textContent = item.resolution;
    } else {
      resEl.hidden = true;
    }
    document.getElementById("ws-insp-size").textContent = formatBytes(item.fileSizeBytes);
    document.getElementById("ws-insp-subs").textContent = `${formatCount(item.subscriptions)} subs`;
    document.getElementById("ws-insp-desc").textContent = item.description || "";
    document.getElementById("ws-insp-id").textContent = `Workshop ID: ${item.id}`;

    const tagsEl = document.getElementById("ws-insp-tags");
    tagsEl.innerHTML = "";
    for (const tag of item.tags || []) {
      const chip = document.createElement("span");
      chip.className = "meta-chip";
      chip.textContent = tag;
      tagsEl.appendChild(chip);
    }

    const subBtn = document.getElementById("ws-btn-subscribe");
    const browserBtn = document.getElementById("ws-btn-browser");
    const dlBtn = document.getElementById("ws-btn-steam-downloads");
    const hint = document.getElementById("ws-insp-hint");
    const dlProg = document.getElementById("ws-dl-progress");
    if (dlProg) dlProg.hidden = true;
    subBtn.disabled = false;
    browserBtn.hidden = false;
    browserBtn.textContent = "Browser";
    if (dlBtn) dlBtn.hidden = !state.weInstalled;
    if (item.installed) {
      subBtn.textContent = "Apply Installed Wallpaper";
      hint.textContent = "Already downloaded in your local Steam Workshop library.";
    } else if (!state.weInstalled) {
      subBtn.textContent = "Open in Steam";
      hint.textContent = "Requires Wallpaper Engine on Steam to subscribe. Use the other tabs for free downloads.";
    } else {
      subBtn.textContent = "Subscribe in Steam";
      hint.textContent = "Opens in your Steam client (or use Browser). Once subscribed, Wallpaper Rust detects the Steam download and adds it to Installed automatically.";
    }
  }

  function triggerWorkshopPrimaryAction(item) {
    if (!item) return;
    if (item.installed) {
      const local = state.library.find((w) => w.id === item.id);
      if (local) {
        state.selectedKey = local.key;
        post({
          cmd: "applyWallpaper",
          path: local.path,
          title: local.title,
          save_default: true,
        });
        return;
      }
    }
    post({ cmd: "openSteamWorkshop", id: item.id });
  }

  function openContextMenu(x, y, wp) {
    closeImportMenu();
    const menu = document.getElementById("ctx-menu");
    document.getElementById("ctx-fav-label").textContent = wp.isFavorite
      ? "Remove from Favorites"
      : "Add to Favorites";
    document.getElementById("ctx-remove-btn").hidden = !wp.isImported;
    const delBtn = document.getElementById("ctx-delete-btn");
    if (delBtn) delBtn.hidden = !wp.isDeletable;

    const plWrap = document.getElementById("ctx-playlists-wrap");
    if (plWrap) {
      plWrap.innerHTML = "";
      if (state.playlistsDraft.length > 0) {
        plWrap.hidden = false;
        const hdr = document.createElement("div");
        hdr.className = "ctx-playlists-label";
        hdr.textContent = "Playlists";
        plWrap.appendChild(hdr);
        for (const pl of state.playlistsDraft) {
          const inPl = (pl.items || []).includes(wp.normKey);
          const itemBtn = document.createElement("button");
          itemBtn.className = "ctx-item";
          itemBtn.dataset.action = "togglePlaylist";
          itemBtn.dataset.playlistId = pl.id;
          itemBtn.textContent = `${inPl ? "✓ " : "+ "}${pl.name}`;
          plWrap.appendChild(itemBtn);
        }
      } else {
        plWrap.hidden = true;
      }
    }

    menu.hidden = false;
    const mw = menu.offsetWidth || 210;
    const mh = menu.offsetHeight || 220;
    menu.style.left = `${Math.max(6, Math.min(x, window.innerWidth - mw - 8))}px`;
    menu.style.top = `${Math.max(6, Math.min(y, window.innerHeight - mh - 8))}px`;
  }

  function closeContextMenu() {
    document.getElementById("ctx-menu").hidden = true;
    state.ctxTargetKey = null;
  }

  function closeImportMenu() {
    document.getElementById("import-menu").hidden = true;
    const btn = document.getElementById("btn-import");
    if (btn) {
      btn.classList.remove("is-open", "is-active");
      btn.setAttribute("aria-expanded", "false");
    }
  }

  function populateMonitorScopeSelect(sel, desiredValue, globalDefault, markDefault) {
    if (!sel) return;
    sel.innerHTML = "";
    const defKey = globalDefault || "default";
    const allOpt = document.createElement("option");
    allOpt.value = "default";
    allOpt.textContent = markDefault && defKey === "default" ? "All Displays (Default)" : "All Displays";
    sel.appendChild(allOpt);
    for (const m of state.monitors) {
      const opt = document.createElement("option");
      opt.value = m.deviceName;
      const isDef = markDefault && defKey === m.deviceName;
      opt.textContent = `${m.label}${m.isPrimary ? " (Primary)" : ""}${isDef ? " (Default)" : ""} · ${m.width}×${m.height}`;
      sel.appendChild(opt);
    }
    const hasDesired = [...sel.options].some((o) => o.value === desiredValue);
    const hasDef = [...sel.options].some((o) => o.value === defKey);
    sel.value = hasDesired ? desiredValue : (hasDef ? defKey : "default");
  }

  function renderInspector() {
    const empty = document.getElementById("inspector-empty");
    const body = document.getElementById("inspector-body");
    const wp = selectedWallpaper();

    if (!wp) {
      empty.hidden = false;
      body.hidden = true;
      return;
    }

    empty.hidden = true;
    body.hidden = false;

    const img = document.getElementById("insp-preview");
    const fb = document.getElementById("insp-preview-fallback");
    const staticSrc = wp.previewThumbUrl || wp.previewUrl || null;
    if (staticSrc) {
      img.hidden = false;
      fb.hidden = true;
      img.dataset.staticSrc = staticSrc;
      img.dataset.animSrc = wp.previewIsAnimated && wp.previewUrl ? wp.previewUrl : "";
      const wantSrc = img.matches(":hover") && img.dataset.animSrc ? img.dataset.animSrc : staticSrc;
      if (img.src !== wantSrc) img.src = wantSrc;
      img.alt = wp.title;
      if (!img.dataset.hoverBound) {
        img.dataset.hoverBound = "1";
        img.addEventListener("mouseenter", () => {
          if (img.dataset.animSrc && img.src !== img.dataset.animSrc) img.src = img.dataset.animSrc;
        });
        img.addEventListener("mouseleave", () => {
          if (img.dataset.staticSrc && img.src !== img.dataset.staticSrc) img.src = img.dataset.staticSrc;
        });
      }
    } else {
      img.hidden = true;
      fb.hidden = false;
    }

    document.getElementById("btn-insp-fav").classList.toggle("is-fav", Boolean(wp.isFavorite));
    document.getElementById("insp-title").textContent = wp.title;
    document.getElementById("insp-type").textContent = wp.wallpaperType;
    document.getElementById("insp-source").textContent = wp.source;
    document.getElementById("insp-id").textContent = wp.id;
    const weWarn = document.getElementById("wp-we-assets-warn");
    if (weWarn) {
      weWarn.hidden = !(wp.wallpaperType === "Scene" && !state.weInstalled);
    }
    document.getElementById("insp-audio-badge").hidden = !wp.audioReactive;
    document.getElementById("insp-media-badge").hidden = !wp.mediaIntegration;

    const monSel = document.getElementById("insp-monitor");
    const globalDef = (state.settings && state.settings.defaultMonitor) || "default";
    const desiredMon = state.inspectorMonitorOverridden && monSel.value ? monSel.value : globalDef;
    populateMonitorScopeSelect(monSel, desiredMon, globalDef, true);

    const activeNorm = normPath(state.status.activePath);
    const isRunningThis = activeNorm && activeNorm === wp.normKey && state.status.state !== "stopped";
    document.getElementById("btn-apply").textContent = isRunningThis ? "Re-apply Wallpaper" : "Apply Wallpaper";
    document.getElementById("btn-stop").disabled = state.status.state === "stopped";

    renderWallpaperAudioControl(wp);
    renderWallpaperDisplayControl(wp);
    renderWallpaperPlaylistControl(wp);
    renderPropertiesEditor(wp);
  }

  function renderWallpaperDisplayControl(wp) {
    const card = document.getElementById("wp-display-card");
    if (!card) return;
    const supportsDisplay =
      wp.wallpaperType === "Scene" ||
      wp.wallpaperType === "Video" ||
      wp.wallpaperType === "Live2D";
    card.hidden = !supportsDisplay;
    if (!supportsDisplay) return;

    const alignSel = document.getElementById("wp-alignment");
    const speedInp = document.getElementById("wp-speed");
    const speedVal = document.getElementById("wp-speed-val");
    const align = wp.alignment || (wp.wallpaperType === "Live2D" ? "contain" : "cover");
    const speed = Number(wp.playbackSpeed != null ? wp.playbackSpeed : 1.0);

    alignSel.value = align;
    speedInp.value = String(Math.max(0.25, Math.min(2.0, speed)));
    speedVal.textContent = `${Number(speedInp.value).toFixed(2)}×`;
    updateSliderFill(speedInp);
  }

  function renderWallpaperPlaylistControl(wp) {
    const card = document.getElementById("wp-playlist-card");
    if (!card) return;
    if (!state.playlistsDraft || state.playlistsDraft.length === 0) {
      card.hidden = true;
      return;
    }
    card.hidden = false;
    const sel = document.getElementById("wp-playlist-select");
    const btn = document.getElementById("btn-wp-playlist-toggle");
    const prevId = sel.value;
    sel.innerHTML = "";
    for (const pl of state.playlistsDraft) {
      const opt = document.createElement("option");
      opt.value = pl.id;
      opt.textContent = pl.name;
      sel.appendChild(opt);
    }
    if (state.playlistsDraft.some((p) => p.id === prevId)) {
      sel.value = prevId;
    } else if (state.activePlaylistIdDraft && state.playlistsDraft.some((p) => p.id === state.activePlaylistIdDraft)) {
      sel.value = state.activePlaylistIdDraft;
    }
    syncInspectorPlaylistButton(wp);
  }

  function syncInspectorPlaylistButton(wp) {
    const sel = document.getElementById("wp-playlist-select");
    const btn = document.getElementById("btn-wp-playlist-toggle");
    if (!sel || !btn || !wp) return;
    const pl = state.playlistsDraft.find((p) => p.id === sel.value);
    const inPl = pl ? (pl.items || []).includes(wp.normKey) : false;
    btn.textContent = inPl ? "Remove" : "Add";
  }

  function toggleWallpaperInPlaylist(playlistId, wp) {
    const pl = state.playlistsDraft.find((p) => p.id === playlistId);
    if (!pl || !wp) return;
    const idx = pl.items.indexOf(wp.normKey);
    if (idx >= 0) {
      pl.items.splice(idx, 1);
    } else {
      pl.items.push(wp.normKey);
    }
    post({
      cmd: "savePlaylists",
      playlists: state.playlistsDraft,
      active_playlist_id: state.activePlaylistIdDraft,
    });
  }

  function renderWallpaperAudioControl(wp) {
    const card = document.getElementById("wp-audio-card");
    const supportsAudio = wp.wallpaperType === "Scene" || wp.wallpaperType === "Video" || wp.wallpaperType === "Web";
    card.hidden = !supportsAudio;
    if (!supportsAudio) return;

    const enabledInp = document.getElementById("wp-audio-enabled");
    const subEl = document.getElementById("wp-audio-sub");
    const volRow = document.getElementById("wp-audio-vol-row");
    const volInp = document.getElementById("wp-audio-vol");
    const volVal = document.getElementById("wp-audio-vol-val");

    const globalMuted = Boolean(state.settings && state.settings.muted);
    const isEnabled = !wp.audioMuted;
    const effectiveVol = wp.audioVolume != null
      ? Number(wp.audioVolume)
      : Number((state.settings && state.settings.masterVolume != null) ? state.settings.masterVolume : 100);

    enabledInp.checked = isEnabled;
    volInp.value = String(effectiveVol);
    volVal.textContent = `${effectiveVol}%`;
    updateSliderFill(volInp);
    volRow.classList.toggle("is-muted-row", !isEnabled);

    if (wp.audioMuted) {
      subEl.textContent = "Muted for this wallpaper";
    } else if (globalMuted) {
      subEl.textContent = "Global audio is muted in toolbar";
    } else if (wp.audioVolume != null) {
      subEl.textContent = `Custom wallpaper volume (${effectiveVol}%)`;
    } else {
      subEl.textContent = "Enable music & sound effects";
    }
  }

  function renderPropertiesEditor(wp) {
    const list = document.getElementById("props-list");
    const countEl = document.getElementById("props-count");
    const footer = document.getElementById("props-footer");
    list.innerHTML = "";

    const editableProps = wp.properties.filter((p) => p.propType !== "text");
    countEl.textContent = editableProps.length > 0 ? `${editableProps.length} items` : "";

    if (wp.properties.length === 0) {
      const msg = document.createElement("div");
      msg.className = "prop-empty";
      msg.textContent = "No user-configurable properties for this wallpaper.";
      list.appendChild(msg);
      footer.hidden = true;
      return;
    }

    footer.hidden = editableProps.length === 0;

    for (const prop of wp.properties) {
      if (prop.propType === "text") {
        const h = document.createElement("div");
        h.className = "prop-heading";
        h.textContent = prop.label;
        list.appendChild(h);
        continue;
      }

      const currentVal = Object.prototype.hasOwnProperty.call(state.draftProps, prop.key)
        ? state.draftProps[prop.key]
        : prop.defaultValue;

      const row = document.createElement("div");
      row.className = "prop-row";

      const lbl = document.createElement("div");
      lbl.className = "prop-label";
      lbl.textContent = prop.label;
      lbl.title = prop.key;
      row.appendChild(lbl);

      if (prop.propType === "bool") {
        const sw = document.createElement("label");
        sw.className = "win-toggle";
        const inp = document.createElement("input");
        inp.type = "checkbox";
        inp.checked = Boolean(currentVal);
        inp.addEventListener("change", () => { state.draftProps[prop.key] = inp.checked; });
        const sl = document.createElement("span");
        sl.className = "win-toggle-track";
        sw.appendChild(inp);
        sw.appendChild(sl);
        row.appendChild(sw);
      } else if (prop.propType === "slider") {
        row.classList.add("is-stacked");
        const wrap = document.createElement("div");
        wrap.className = "prop-slider-wrap";
        const inp = document.createElement("input");
        inp.type = "range";
        inp.className = "win-slider";
        inp.min = prop.min != null ? String(prop.min) : "0";
        inp.max = prop.max != null ? String(prop.max) : "100";
        inp.step = prop.step != null ? String(prop.step) : "1";
        const num = Number(currentVal != null ? currentVal : (prop.min || 0));
        inp.value = String(Number.isNaN(num) ? 0 : num);
        updateSliderFill(inp);

        const readout = document.createElement("span");
        readout.className = "mono-val";
        readout.textContent = formatNum(Number(inp.value));

        inp.addEventListener("input", () => {
          const v = Number(inp.value);
          state.draftProps[prop.key] = v;
          readout.textContent = formatNum(v);
          updateSliderFill(inp);
        });
        wrap.appendChild(inp);
        wrap.appendChild(readout);
        row.appendChild(wrap);
      } else if (prop.propType === "color") {
        const wrap = document.createElement("div");
        wrap.className = "color-ctrl";
        const hex = weColorToHex(String(currentVal || "1 1 1"));
        const inp = document.createElement("input");
        inp.type = "color";
        inp.value = hex;
        const code = document.createElement("span");
        code.className = "mono-val";
        code.textContent = hex.toUpperCase();
        inp.addEventListener("input", () => {
          code.textContent = inp.value.toUpperCase();
          state.draftProps[prop.key] = hexToWeColor(inp.value);
        });
        wrap.appendChild(inp);
        wrap.appendChild(code);
        row.appendChild(wrap);
      } else if (prop.propType === "combo") {
        row.classList.add("is-stacked");
        const sel = document.createElement("select");
        sel.className = "win-select";
        for (const opt of prop.options) {
          const el = document.createElement("option");
          el.value = JSON.stringify(opt.value);
          el.textContent = opt.label;
          if (String(opt.value) === String(currentVal)) el.selected = true;
          sel.appendChild(el);
        }
        sel.addEventListener("change", () => {
          try { state.draftProps[prop.key] = JSON.parse(sel.value); }
          catch { state.draftProps[prop.key] = sel.value; }
        });
        row.appendChild(sel);
      } else {
        row.classList.add("is-stacked");
        const inp = document.createElement("input");
        inp.type = "text";
        inp.className = "win-input";
        inp.value = currentVal != null ? String(currentVal) : "";
        inp.addEventListener("input", () => { state.draftProps[prop.key] = inp.value; });
        row.appendChild(inp);
      }

      list.appendChild(row);
    }
  }

  function formatNum(v) { return Number.isInteger(v) ? String(v) : v.toFixed(2); }

  function renderDisplays() {
    const curMode = (state.settings && state.settings.displayMode) || "per_monitor";
    document.querySelectorAll("#display-mode-pivot .win-seg").forEach((b) => {
      b.classList.toggle("is-active", b.dataset.displayMode === curMode);
    });
    const globalDef = (state.settings && state.settings.defaultMonitor) || "default";
    populateMonitorScopeSelect(
      document.getElementById("displays-default-monitor"),
      globalDef,
      globalDef,
      false
    );
    const canvas = document.getElementById("monitor-canvas");
    const list = document.getElementById("displays-list");
    canvas.innerHTML = "";
    list.innerHTML = "";
    if (state.monitors.length === 0) return;

    let minX = Infinity, minY = Infinity, maxX = -Infinity, maxY = -Infinity;
    for (const m of state.monitors) {
      minX = Math.min(minX, m.x);
      minY = Math.min(minY, m.y);
      maxX = Math.max(maxX, m.x + m.width);
      maxY = Math.max(maxY, m.y + m.height);
    }
    const spanW = Math.max(1, maxX - minX);
    const spanH = Math.max(1, maxY - minY);
    const pad = 28;
    const cw = Math.max(300, canvas.clientWidth || 720) - pad * 2;
    const ch = Math.max(180, canvas.clientHeight || 290) - pad * 2;
    const scale = Math.min(cw / spanW, ch / spanH);
    const offsetX = pad + (cw - spanW * scale) * 0.5;
    const offsetY = pad + (ch - spanH * scale) * 0.5;

    for (const m of state.monitors) {
      const assignedNorm = normPath(m.assignedPath);
      const wp = assignedNorm ? state.library.find((w) => w.normKey === assignedNorm) : null;

      const rect = document.createElement("div");
      rect.className = "monitor-rect" + (m.isPrimary ? " is-primary" : "");
      rect.style.left = `${Math.round(offsetX + (m.x - minX) * scale)}px`;
      rect.style.top = `${Math.round(offsetY + (m.y - minY) * scale)}px`;
      rect.style.width = `${Math.max(100, Math.round(m.width * scale))}px`;
      rect.style.height = `${Math.max(66, Math.round(m.height * scale))}px`;

      if (wp && (wp.previewThumbUrl || wp.previewUrl)) {
        const img = document.createElement("img");
        img.src = wp.previewThumbUrl || wp.previewUrl;
        img.alt = "";
        rect.appendChild(img);
      }

      const info = document.createElement("div");
      info.className = "monitor-rect-info";
      info.innerHTML = `<div class="monitor-rect-label">${m.label}${m.isPrimary ? " · Primary" : ""}</div>
        <div class="monitor-rect-res">${m.width}×${m.height} · ${m.dpiPercent}%</div>`;
      rect.appendChild(info);

      rect.addEventListener("click", () => {
        state.inspectorMonitorOverridden = true;
        switchView("installed");
        const sel = document.getElementById("insp-monitor");
        if (sel) sel.value = m.deviceName;
      });
      canvas.appendChild(rect);

      const card = document.createElement("div");
      card.className = "display-info-card";
      card.innerHTML = `
        <div class="display-info-head">
          <strong>${m.label}${m.isPrimary ? " · Primary" : ""}</strong>
          <span class="meta-mono">${m.deviceName}</span>
        </div>
        <div class="display-kv"><span>Resolution</span><code>${m.width} × ${m.height}</code></div>
        <div class="display-kv"><span>Origin</span><code>(${m.x}, ${m.y})</code></div>
        <div class="display-kv"><span>DPI Scale</span><code>${m.dpiPercent}%</code></div>
        <div class="display-kv"><span>Wallpaper</span><code>${wp ? wp.title : (m.assignedPath || "None")}</code></div>
      `;
      list.appendChild(card);
    }
  }

  function renderSettings() {
    if (!state.settings) return;
    document.getElementById("settings-config-path").textContent = state.configPath;
    state.qualityDraft.preset = state.settings.qualityPreset || "high";
    state.qualityDraft.renderScalePercent = Number(state.settings.renderScalePercent || 100);
    state.qualityDraft.particleDensityPercent = Number(state.settings.particleDensityPercent || 100);

    document.getElementById("set-fps").value = String(state.settings.targetFps);
    syncFpsPresetButtons(state.settings.targetFps);
    syncQualityPresetButtons();
    document.getElementById("set-bloom").checked = state.settings.bloomEnabled !== false;
    document.getElementById("set-shadow-quality").value = state.settings.shadowQuality || "high";
    document.getElementById("set-reflections").checked = state.settings.reflectionsEnabled !== false;
    document.getElementById("set-ssao").checked = state.settings.ssaoEnabled !== false;
    document.getElementById("set-gpu").value = state.settings.highPerfGpu ? "high" : "low";
    const defMonVal = state.settings.defaultMonitor || "default";
    populateMonitorScopeSelect(
      document.getElementById("set-default-monitor"),
      defMonVal,
      defMonVal,
      false
    );
    document.getElementById("set-pause-fs").checked = Boolean(state.settings.pauseOnFullscreen);
    document.getElementById("set-pause-max").checked = Boolean(state.settings.pauseOnMaximized);
    document.getElementById("set-pause-bat").checked = Boolean(state.settings.pauseOnBatterySaver);
    const pauseBatteryEl = document.getElementById("set-pause-battery");
    if (pauseBatteryEl) pauseBatteryEl.checked = Boolean(state.settings.pauseOnBattery);
    const muteOtherEl = document.getElementById("set-mute-other-audio");
    if (muteOtherEl) muteOtherEl.checked = Boolean(state.settings.muteOnOtherAudio);
    const hotkeysEl = document.getElementById("set-global-hotkeys");
    if (hotkeysEl) hotkeysEl.checked = state.settings.globalHotkeysEnabled !== false;
    document.getElementById("set-playlist-interval").value = String(state.settings.playlistIntervalMinutes || 0);
    document.getElementById("set-playlist-fav").checked = Boolean(state.settings.playlistFavoritesOnly);
    document.getElementById("set-playlist-shuffle").checked = Boolean(state.settings.playlistShuffle);
    const volInp = document.getElementById("set-volume");
    volInp.value = String(state.settings.masterVolume);
    updateSliderFill(volInp);
    document.getElementById("set-volume-val").textContent = `${state.settings.masterVolume}%`;
    document.getElementById("set-muted").checked = Boolean(state.settings.muted);
    document.getElementById("set-close-tray").checked = Boolean(state.settings.closeToTray);
    document.getElementById("set-start-windows").checked = Boolean(state.settings.startWithWindows);
    document.getElementById("set-check-updates").checked = state.settings.checkForUpdates !== false;
    document.getElementById("set-we-assets").value = state.settings.weAssetsOverride || "";
    const updDesc = document.getElementById("update-status-desc");
    if (state.updateInfo && !state.updateInfo.error) {
      if (state.updateInfo.updateAvailable) {
        updDesc.textContent = `Current v${state.appVersion} · Update ${state.updateInfo.latestVersion} available`;
      } else {
        updDesc.textContent = `Wallpaper Rust v${state.appVersion} · Up to date`;
      }
    } else if (state.updateInfo && state.updateInfo.error) {
      updDesc.textContent = `Wallpaper Rust v${state.appVersion} · Check failed (offline or rate-limited)`;
    } else {
      updDesc.textContent = `Wallpaper Rust v${state.appVersion}`;
    }
    renderExtraDirs();
    renderSettingsTab();
    renderAppRules();
    renderPlaylistsManager();
  }

  function renderSettingsTab() {
    const activeTab = state.settingsTab || "quality";
    document.querySelectorAll("#settings-subnav .settings-subtab").forEach((btn) => {
      const active = btn.dataset.settingsTab === activeTab;
      btn.classList.toggle("is-active", active);
      btn.setAttribute("aria-selected", active ? "true" : "false");
    });
    document.querySelectorAll("[data-settings-pane]").forEach((pane) => {
      pane.hidden = pane.dataset.settingsPane !== activeTab;
    });
  }

  function renderAppRules() {
    const list = document.getElementById("app-rules-list");
    if (!list) return;
    list.innerHTML = "";
    if (!state.appRulesDraft || state.appRulesDraft.length === 0) {
      const li = document.createElement("li");
      li.className = "dir-empty";
      li.textContent = "No application rules configured yet.";
      list.appendChild(li);
      return;
    }
    const actionMeta = {
      pause: { label: "Pause", cls: "is-pause" },
      keep_running: { label: "Keep Running", cls: "is-keep" },
      mute: { label: "Mute Audio", cls: "is-mute" },
    };
    state.appRulesDraft.forEach((rule, idx) => {
      const li = document.createElement("li");
      li.className = "dir-item";
      const main = document.createElement("div");
      main.className = "rule-item-main";
      const code = document.createElement("code");
      code.textContent = rule.exe_name;
      const badge = document.createElement("span");
      const meta = actionMeta[rule.action] || actionMeta.pause;
      badge.className = `rule-badge ${meta.cls}`;
      badge.textContent = meta.label;
      main.appendChild(code);
      main.appendChild(badge);
      const rm = document.createElement("button");
      rm.className = "win-btn btn-sm";
      rm.textContent = "Remove";
      rm.addEventListener("click", () => {
        state.appRulesDraft.splice(idx, 1);
        post({ cmd: "saveAppRules", rules: state.appRulesDraft });
      });
      li.appendChild(main);
      li.appendChild(rm);
      list.appendChild(li);
    });
  }

  function addOrUpdateAppRule(exeRaw, action) {
    let exe = String(exeRaw || "").trim();
    if (!exe) return;
    exe = exe.split(/[\\/]/).pop().trim().toLowerCase();
    if (!exe) return;
    if (!exe.endsWith(".exe")) exe += ".exe";
    const existing = state.appRulesDraft.find((r) => r.exe_name.toLowerCase() === exe);
    if (existing) {
      existing.action = action;
    } else {
      state.appRulesDraft.push({ exe_name: exe, action });
    }
    post({ cmd: "saveAppRules", rules: state.appRulesDraft });
  }

  function renderPlaylistsManager() {
    const sel = document.getElementById("set-active-playlist");
    const list = document.getElementById("playlists-list");
    if (!sel || !list) return;
    sel.innerHTML = "";
    const defOpt = document.createElement("option");
    defOpt.value = "";
    defOpt.textContent = "All Wallpapers (or Favorites fallback)";
    sel.appendChild(defOpt);
    for (const pl of state.playlistsDraft) {
      const opt = document.createElement("option");
      opt.value = pl.id;
      opt.textContent = `${pl.name} (${(pl.items || []).length})`;
      sel.appendChild(opt);
    }
    sel.value = state.activePlaylistIdDraft || "";

    list.innerHTML = "";
    if (state.playlistsDraft.length === 0) {
      const li = document.createElement("li");
      li.className = "dir-empty";
      li.textContent = "No custom playlists yet. Create one above, then right-click any wallpaper to add it.";
      list.appendChild(li);
      return;
    }
    state.playlistsDraft.forEach((pl, idx) => {
      const li = document.createElement("li");
      li.className = "dir-item";
      const main = document.createElement("div");
      main.className = "rule-item-main";
      const title = document.createElement("strong");
      title.textContent = pl.name;
      const count = document.createElement("span");
      count.className = "meta-chip";
      const n = (pl.items || []).length;
      count.textContent = `${n} wallpaper${n === 1 ? "" : "s"}`;
      main.appendChild(title);
      main.appendChild(count);
      if (state.activePlaylistIdDraft === pl.id) {
        const act = document.createElement("span");
        act.className = "meta-chip is-accent";
        act.textContent = "Active";
        main.appendChild(act);
      }
      const actions = document.createElement("div");
      actions.className = "header-actions";
      if (state.activePlaylistIdDraft !== pl.id) {
        const useBtn = document.createElement("button");
        useBtn.className = "win-btn btn-sm";
        useBtn.textContent = "Use";
        useBtn.addEventListener("click", () => {
          state.activePlaylistIdDraft = pl.id;
          post({
            cmd: "savePlaylists",
            playlists: state.playlistsDraft,
            active_playlist_id: state.activePlaylistIdDraft,
          });
        });
        actions.appendChild(useBtn);
      }
      const delBtn = document.createElement("button");
      delBtn.className = "win-btn btn-sm";
      delBtn.textContent = "Delete";
      delBtn.addEventListener("click", () => {
        const removed = state.playlistsDraft.splice(idx, 1)[0];
        if (removed && state.activePlaylistIdDraft === removed.id) {
          state.activePlaylistIdDraft = null;
        }
        post({
          cmd: "savePlaylists",
          playlists: state.playlistsDraft,
          active_playlist_id: state.activePlaylistIdDraft,
        });
      });
      actions.appendChild(delBtn);
      li.appendChild(main);
      li.appendChild(actions);
      list.appendChild(li);
    });
  }

  function syncFpsPresetButtons(fps) {
    document.querySelectorAll("#fps-presets .win-seg").forEach((b) => {
      b.classList.toggle("is-active", Number(b.dataset.fps) === Number(fps));
    });
  }

  function syncQualityPresetButtons() {
    document.querySelectorAll("#quality-presets .win-seg").forEach((b) => {
      b.classList.toggle("is-active", b.dataset.preset === state.qualityDraft.preset);
    });
    document.querySelectorAll("#set-render-scale .win-seg").forEach((b) => {
      b.classList.toggle("is-active", Number(b.dataset.scale) === Number(state.qualityDraft.renderScalePercent));
    });
    document.querySelectorAll("#set-particle-density .win-seg").forEach((b) => {
      b.classList.toggle("is-active", Number(b.dataset.density) === Number(state.qualityDraft.particleDensityPercent));
    });
  }

  function applyQualityPresetToSettingsForm(presetName) {
    const p = QUALITY_PRESETS[presetName];
    if (!p) return;
    state.qualityDraft.preset = presetName;
    state.qualityDraft.renderScalePercent = p.renderScalePercent;
    state.qualityDraft.particleDensityPercent = p.particleDensityPercent;
    document.getElementById("set-fps").value = String(p.targetFps);
    syncFpsPresetButtons(p.targetFps);
    document.getElementById("set-bloom").checked = p.bloomEnabled;
    document.getElementById("set-shadow-quality").value = p.shadowQuality;
    document.getElementById("set-reflections").checked = p.reflectionsEnabled;
    document.getElementById("set-ssao").checked = p.ssaoEnabled;
    syncQualityPresetButtons();
  }

  function detectMatchingQualityPreset() {
    const fps = Number(document.getElementById("set-fps").value) || 30;
    const scale = Number(state.qualityDraft.renderScalePercent);
    const pd = Number(state.qualityDraft.particleDensityPercent);
    const bloom = document.getElementById("set-bloom").checked;
    const shadow = document.getElementById("set-shadow-quality").value;
    const refl = document.getElementById("set-reflections").checked;
    const ssao = document.getElementById("set-ssao").checked;
    for (const [name, p] of Object.entries(QUALITY_PRESETS)) {
      if (
        p.targetFps === fps
        && p.renderScalePercent === scale
        && p.particleDensityPercent === pd
        && p.bloomEnabled === bloom
        && p.shadowQuality === shadow
        && p.reflectionsEnabled === refl
        && p.ssaoEnabled === ssao
      ) {
        return name;
      }
    }
    return "custom";
  }

  function openOnboardingFromSettings(s) {
    const ob = state.onboarding;
    ob.open = true;
    ob.step = 1;
    ob.preset = (s && QUALITY_PRESETS[s.qualityPreset]) ? s.qualityPreset : "high";
    ob.fps = (s && s.targetFps) ? Number(s.targetFps) : QUALITY_PRESETS[ob.preset].targetFps;
    ob.pauseFs = s ? Boolean(s.pauseOnFullscreen) : true;
    ob.pauseMax = s ? Boolean(s.pauseOnMaximized) : true;
    ob.pauseBat = s ? Boolean(s.pauseOnBatterySaver) : true;
    ob.closeTray = s ? Boolean(s.closeToTray) : true;
    ob.startWindows = s ? Boolean(s.startWithWindows) : false;
    renderOnboarding();
  }

  function renderOnboarding() {
    const modal = document.getElementById("onboarding-modal");
    if (!modal) return;
    const ob = state.onboarding;
    modal.hidden = !ob.open;
    if (!ob.open) return;

    const fill = document.getElementById("ob-progress-fill");
    if (fill) {
      fill.style.width = `${Math.round((ob.step / 3) * 1000) / 10}%`;
    }

    for (const stepNum of [1, 2, 3]) {
      const pane = document.getElementById(`ob-step-${stepNum}`);
      if (pane) pane.hidden = ob.step !== stepNum;
      const dot = document.querySelector(`[data-ob-dot="${stepNum}"]`);
      if (dot) {
        dot.classList.toggle("is-active", ob.step === stepNum);
        dot.classList.toggle("is-done", ob.step > stepNum);
        const numEl = dot.querySelector(".ob-step-num");
        if (numEl) numEl.textContent = ob.step > stepNum ? "✓" : String(stepNum);
      }
    }

    document.querySelectorAll("#ob-preset-grid .ob-preset-card").forEach((c) => {
      c.classList.toggle("is-selected", c.dataset.obPreset === ob.preset);
    });
    document.querySelectorAll("#ob-fps-pivot .win-seg").forEach((b) => {
      b.classList.toggle("is-active", Number(b.dataset.obFps) === Number(ob.fps));
    });

    document.getElementById("ob-pause-fs").checked = ob.pauseFs;
    document.getElementById("ob-pause-max").checked = ob.pauseMax;
    document.getElementById("ob-pause-bat").checked = ob.pauseBat;
    document.getElementById("ob-close-tray").checked = ob.closeTray;
    document.getElementById("ob-start-windows").checked = ob.startWindows;

    const p = QUALITY_PRESETS[ob.preset] || QUALITY_PRESETS.high;
    const presetLabel = ob.preset.charAt(0).toUpperCase() + ob.preset.slice(1);
    document.getElementById("ob-lib-count").textContent = `${state.library.length} wallpaper${state.library.length === 1 ? "" : "s"}`;
    document.getElementById("ob-we-status").textContent = state.weInstalled
      ? "Detected on Steam"
      : "Not detected (Free sources ready)";
    document.getElementById("ob-profile-summary").textContent =
      `${presetLabel} · ${ob.fps} FPS · ${p.renderScalePercent}% scale`;

    document.getElementById("ob-btn-back").hidden = ob.step <= 1;
    document.getElementById("ob-btn-discover").hidden = ob.step !== 3;
    document.getElementById("ob-btn-next").textContent = ob.step === 3 ? "Finish" : "Next";
  }

  function finishOnboarding(openDiscoverAfter) {
    const ob = state.onboarding;
    const p = QUALITY_PRESETS[ob.preset] || QUALITY_PRESETS.high;
    const effectivePreset = Number(ob.fps) === p.targetFps ? ob.preset : "custom";
    ob.open = false;
    renderOnboarding();

    post({
      cmd: "completeOnboarding",
      quality_preset: effectivePreset,
      target_fps: ob.fps,
      render_scale_percent: p.renderScalePercent,
      particle_density_percent: p.particleDensityPercent,
      bloom_enabled: p.bloomEnabled,
      shadow_quality: p.shadowQuality,
      reflections_enabled: p.reflectionsEnabled,
      ssao_enabled: p.ssaoEnabled,
      pause_on_fullscreen: ob.pauseFs,
      pause_on_maximized: ob.pauseMax,
      pause_on_battery_saver: ob.pauseBat,
      close_to_tray: ob.closeTray,
      start_with_windows: ob.startWindows,
    });

    if (openDiscoverAfter) {
      switchView("discover");
      setDiscoverSource("wallhaven");
    }
  }

  function renderExtraDirs() {
    const ul = document.getElementById("dir-list");
    ul.innerHTML = "";
    if (state.extraDirsDraft.length === 0) {
      const li = document.createElement("li");
      li.className = "prop-empty";
      li.textContent = "No extra library folders added.";
      ul.appendChild(li);
      return;
    }
    state.extraDirsDraft.forEach((dir, idx) => {
      const li = document.createElement("li");
      li.className = "dir-item";
      const span = document.createElement("span");
      span.textContent = dir;
      const btn = document.createElement("button");
      btn.className = "dir-remove";
      btn.textContent = "×";
      btn.title = "Remove directory";
      btn.addEventListener("click", () => {
        state.extraDirsDraft.splice(idx, 1);
        renderExtraDirs();
      });
      li.appendChild(span);
      li.appendChild(btn);
      ul.appendChild(li);
    });
  }

  function renderStatusbar() {
    const el = document.getElementById("footer-summary");
    const ram = state.status.memoryMb != null ? ` · Worker ${state.status.memoryMb.toFixed(1)} MB` : "";
    const workers = state.status.workerCount > 1 ? ` (${state.status.workerCount} workers)` : "";
    el.textContent = `${state.library.length} installed · ${state.monitors.length} display(s)${ram}${workers}`;
  }

  function switchView(viewName) {
    state.view = viewName;
    document.querySelectorAll("[data-view]").forEach((t) => {
      const active = t.dataset.view === viewName;
      t.classList.toggle("is-active", active);
      t.setAttribute("aria-selected", active ? "true" : "false");
    });

    const isLib = viewName === "installed" || viewName === "favorites";
    document.getElementById("view-library").classList.toggle("is-active", isLib);
    document.getElementById("view-discover").classList.toggle("is-active", viewName === "discover");
    document.getElementById("view-displays").classList.toggle("is-active", viewName === "displays");
    document.getElementById("view-settings").classList.toggle("is-active", viewName === "settings");

    if (isLib) {
      renderGrid();
    } else if (viewName === "discover") {
      setDiscoverSource(state.discoverSource);
    } else if (viewName === "displays") {
      requestAnimationFrame(renderDisplays);
    }
  }

  function applySelectedWallpaper(saveDefault) {
    const wp = selectedWallpaper();
    if (!wp) return;
    const monitorKey = document.getElementById("insp-monitor").value || "default";
    post({
      cmd: "applyWallpaper",
      path: wp.path,
      title: wp.title,
      monitor_key: monitorKey,
      save_default: Boolean(saveDefault),
    });
  }

  function wireEvents() {
    buildFilterDrawers();

    window.addEventListener("contextmenu", (e) => {
      const tag = (e.target && e.target.tagName) ? e.target.tagName.toLowerCase() : "";
      if (tag !== "input" && tag !== "textarea") e.preventDefault();
      if (!e.target.closest(".wp-card")) closeContextMenu();
    });

    window.addEventListener("click", (e) => {
      if (!e.target.closest("#ctx-menu")) closeContextMenu();
      if (!e.target.closest(".import-wrap")) closeImportMenu();
    });

    // Installed Filter Results drawer toggle + checkboxes
    document.getElementById("btn-lib-filters").addEventListener("click", () => {
      const drawer = document.getElementById("lib-filter-drawer");
      const btn = document.getElementById("btn-lib-filters");
      drawer.hidden = !drawer.hidden;
      btn.classList.toggle("is-open", !drawer.hidden);
    });
    document.getElementById("lib-filter-reset").addEventListener("click", () => {
      state.libFilters = {
        audioOnly: false,
        mediaOnly: false,
        customizableOnly: false,
        hideAnime: false,
        types: new Set(LIB_TYPES),
        ratings: new Set(WE_RATINGS),
        tags: new Set(),
      };
      document.getElementById("lib-f-audio").checked = false;
      document.getElementById("lib-f-media").checked = false;
      document.getElementById("lib-f-custom").checked = false;
      document.getElementById("lib-f-hide-anime").checked = false;
      buildFilterDrawers();
      updateFilterBadges();
      renderGrid();
    });
    document.getElementById("lib-f-audio").addEventListener("change", (e) => {
      state.libFilters.audioOnly = e.target.checked;
      updateFilterBadges();
      renderGrid();
    });
    document.getElementById("lib-f-media").addEventListener("change", (e) => {
      state.libFilters.mediaOnly = e.target.checked;
      updateFilterBadges();
      renderGrid();
    });
    document.getElementById("lib-f-custom").addEventListener("change", (e) => {
      state.libFilters.customizableOnly = e.target.checked;
      updateFilterBadges();
      renderGrid();
    });
    document.getElementById("lib-f-hide-anime").addEventListener("change", (e) => {
      state.libFilters.hideAnime = e.target.checked;
      updateFilterBadges();
      renderGrid();
    });
    document.getElementById("lib-tags-all").addEventListener("click", () => {
      state.libFilters.tags = new Set(WE_GENRES);
      buildFilterDrawers();
      updateFilterBadges();
      renderGrid();
    });
    document.getElementById("lib-tags-none").addEventListener("click", () => {
      state.libFilters.tags.clear();
      buildFilterDrawers();
      updateFilterBadges();
      renderGrid();
    });

    // Workshop Filter Results drawer toggle + checkboxes
    document.getElementById("btn-ws-filters").addEventListener("click", () => {
      const drawer = document.getElementById("ws-filter-drawer");
      const btn = document.getElementById("btn-ws-filters");
      drawer.hidden = !drawer.hidden;
      btn.classList.toggle("is-open", !drawer.hidden);
    });
    document.getElementById("ws-filter-reset").addEventListener("click", () => {
      state.workshop.filters = {
        approved: false,
        audio: false,
        customizable: false,
        hideAnime: false,
        types: new Set(),
        rating: "Everyone",
        resolution: "",
        genres: new Set(),
      };
      document.getElementById("ws-f-approved").checked = false;
      document.getElementById("ws-f-audio").checked = false;
      document.getElementById("ws-f-custom").checked = false;
      document.getElementById("ws-f-hide-anime").checked = false;
      document.getElementById("ws-search-input").value = "";
      document.getElementById("ws-search-clear").hidden = true;
      buildFilterDrawers();
      updateFilterBadges();
      fetchWorkshop(1);
    });
    document.getElementById("ws-f-approved").addEventListener("change", (e) => {
      state.workshop.filters.approved = e.target.checked;
      updateFilterBadges();
      fetchWorkshop(1);
    });
    document.getElementById("ws-f-audio").addEventListener("change", (e) => {
      state.workshop.filters.audio = e.target.checked;
      updateFilterBadges();
      fetchWorkshop(1);
    });
    document.getElementById("ws-f-custom").addEventListener("change", (e) => {
      state.workshop.filters.customizable = e.target.checked;
      updateFilterBadges();
      fetchWorkshop(1);
    });
    document.getElementById("ws-f-hide-anime").addEventListener("change", (e) => {
      state.workshop.filters.hideAnime = e.target.checked;
      if (e.target.checked && state.workshop.filters.genres.has("Anime")) {
        state.workshop.filters.genres.delete("Anime");
        buildFilterDrawers();
      }
      updateFilterBadges();
      fetchWorkshop(1);
    });
    document.getElementById("ws-tags-clear").addEventListener("click", () => {
      state.workshop.filters.genres.clear();
      buildFilterDrawers();
      updateFilterBadges();
      fetchWorkshop(1);
    });

    document.getElementById("btn-import").addEventListener("click", (e) => {
      e.stopPropagation();
      closeContextMenu();
      const menu = document.getElementById("import-menu");
      const btn = document.getElementById("btn-import");
      const willOpen = menu.hidden;
      menu.hidden = !willOpen;
      btn.classList.toggle("is-open", willOpen);
      btn.classList.toggle("is-active", willOpen);
      btn.setAttribute("aria-expanded", willOpen ? "true" : "false");
    });
    document.getElementById("btn-import-file").addEventListener("click", () => {
      closeImportMenu();
      post({ cmd: "importWallpaperFile" });
    });
    document.getElementById("btn-import-folder").addEventListener("click", () => {
      closeImportMenu();
      post({ cmd: "importWallpaperFolder" });
    });
    document.getElementById("btn-import-library-dir").addEventListener("click", () => {
      closeImportMenu();
      post({ cmd: "browseFolder", target: "extraDir" });
    });

    document.getElementById("ctx-menu").addEventListener("click", (e) => {
      const btn = e.target.closest("[data-action]");
      if (!btn) return;
      const wp = state.library.find((w) => w.key === state.ctxTargetKey) || selectedWallpaper();
      const action = btn.dataset.action;
      closeContextMenu();
      if (!wp) return;

      if (action === "apply") {
        state.selectedKey = wp.key;
        applySelectedWallpaper(true);
      } else if (action === "favorite") {
        post({ cmd: "toggleFavorite", path: wp.path });
      } else if (action === "openFolder") {
        post({ cmd: "openFolder", path: wp.path });
      } else if (action === "copyId") {
        if (navigator.clipboard && navigator.clipboard.writeText) {
          navigator.clipboard.writeText(wp.id).then(() => showToast("info", `Copied ID: ${wp.id}`));
        }
      } else if (action === "resetProps") {
        state.draftProps = {};
        post({ cmd: "resetWallpaperProperties", path: wp.path, apply_now: true });
      } else if (action === "removeImported") {
        post({ cmd: "removeImported", path: wp.path });
      } else if (action === "deleteFromDisk") {
        if (window.confirm(`Permanently delete "${wp.title}" from disk?`)) {
          post({ cmd: "deleteDownloadedWallpaper", path: wp.path });
        }
      } else if (action === "togglePlaylist") {
        const pid = btn.dataset.playlistId;
        if (pid) toggleWallpaperInPlaylist(pid, wp);
      }
    });

    document.querySelectorAll("[data-view]").forEach((tab) => {
      tab.addEventListener("click", () => switchView(tab.dataset.view));
    });

    const wsSearchInp = document.getElementById("ws-search-input");
    const wsSearchClear = document.getElementById("ws-search-clear");
    function runDiscoverSearch(pageNum) {
      if (isExternalDiscoverSource(state.discoverSource)) {
        fetchExternalSource(state.discoverSource, pageNum || 1);
      } else if (state.discoverSource === "workshop") {
        fetchWorkshop(pageNum || 1);
      }
    }

    wsSearchInp.addEventListener("input", () => {
      wsSearchClear.hidden = wsSearchInp.value.length === 0;
    });
    wsSearchClear.addEventListener("click", () => {
      wsSearchInp.value = "";
      wsSearchClear.hidden = true;
      runDiscoverSearch(1);
    });
    document.getElementById("ws-btn-search").addEventListener("click", () => runDiscoverSearch(1));
    const wsRetryBtn = document.getElementById("ws-btn-retry");
    if (wsRetryBtn) {
      wsRetryBtn.addEventListener("click", () => runDiscoverSearch(1));
    }
    wsSearchInp.addEventListener("keydown", (e) => { if (e.key === "Enter") runDiscoverSearch(1); });
    document.getElementById("ws-sort").addEventListener("change", () => fetchWorkshop(1));
    document.getElementById("ext-sort").addEventListener("change", () => fetchExternalSource("wallhaven", 1));
    document.getElementById("ext-res").addEventListener("change", () => fetchExternalSource("wallhaven", 1));
    document.getElementById("ext-hide-anime").addEventListener("change", () => fetchExternalSource("wallhaven", 1));

    document.getElementById("ws-prev").addEventListener("click", () => {
      if (isExternalDiscoverSource(state.discoverSource)) {
        const ext = state.external[state.discoverSource];
        if (ext && ext.page > 1) fetchExternalSource(state.discoverSource, ext.page - 1);
      } else if (state.workshop.page > 1) {
        fetchWorkshop(state.workshop.page - 1);
      }
    });
    document.getElementById("ws-next").addEventListener("click", () => {
      if (isExternalDiscoverSource(state.discoverSource)) {
        const ext = state.external[state.discoverSource];
        if (ext && ext.page < ext.totalPages) fetchExternalSource(state.discoverSource, ext.page + 1);
      } else if (state.workshop.page < state.workshop.totalPages) {
        fetchWorkshop(state.workshop.page + 1);
      }
    });
    document.getElementById("ws-btn-subscribe").addEventListener("click", () => {
      if (state.discoverSource === "free") {
        const item = state.catalog.find((c) => c.id === state.catalogSelectedId);
        if (item) post({ cmd: "installCatalogItem", id: item.id, apply: true });
        return;
      }
      if (isExternalDiscoverSource(state.discoverSource)) {
        const ext = state.external[state.discoverSource];
        const item = ext && ext.items.find((i) => i.id === ext.selectedId);
        triggerExternalPrimaryAction(item);
        return;
      }
      const item = state.workshop.items.find((i) => i.id === state.workshop.selectedId);
      triggerWorkshopPrimaryAction(item);
    });

    document.getElementById("ws-btn-browser").addEventListener("click", () => {
      if (isExternalDiscoverSource(state.discoverSource)) {
        const ext = state.external[state.discoverSource];
        const item = ext && ext.items.find((i) => i.id === ext.selectedId);
        if (item && item.sourceUrl) post({ cmd: "openExternalUrl", url: item.sourceUrl });
        return;
      }
      const item = state.workshop.items.find((i) => i.id === state.workshop.selectedId);
      if (item) post({ cmd: "openSteamWorkshopBrowser", id: item.id });
    });
    const wsDlBtn = document.getElementById("ws-btn-steam-downloads");
    if (wsDlBtn) {
      wsDlBtn.addEventListener("click", () => {
        post({ cmd: "openExternalUrl", url: "steam://open/downloads" });
      });
    }

    document.querySelectorAll("#discover-source-pivot .win-seg").forEach((btn) => {
      btn.addEventListener("click", () => setDiscoverSource(btn.dataset.discoverSrc));
    });
    document.getElementById("btn-ws-guide-help").addEventListener("click", () => {
      state.workshopGuideForceShow = !state.workshopGuideForceShow;
      if (state.settings && !state.settings.workshopNoticeDismissed) {
        state.workshopGuideForceShow = true;
      }
      renderWorkshopGuideBanner();
    });
    document.getElementById("btn-ws-guide-dismiss").addEventListener("click", () => {
      state.workshopGuideForceShow = false;
      if (state.settings) state.settings.workshopNoticeDismissed = true;
      renderWorkshopGuideBanner();
      post({ cmd: "dismissWorkshopNotice" });
    });
    document.querySelectorAll("[data-jump-src]").forEach((btn) => {
      btn.addEventListener("click", () => setDiscoverSource(btn.dataset.jumpSrc));
    });

    document.getElementById("btn-header-update").addEventListener("click", () => {
      state.updateModalOpen = true;
      renderUpdateBanner();
    });
    document.getElementById("btn-upd-close").addEventListener("click", () => {
      state.updateModalOpen = false;
      renderUpdateBanner();
    });
    document.getElementById("update-modal").addEventListener("click", (e) => {
      if (e.target && e.target.id === "update-modal") {
        state.updateModalOpen = false;
        renderUpdateBanner();
      }
    });
    document.getElementById("btn-update-install").addEventListener("click", () => {
      if (!state.updateInfo) return;
      state.updateProgress = {
        stage: "connecting",
        percent: 0,
        downloadedBytes: 0,
        totalBytes: state.updateInfo.msiSizeBytes || 0,
        message: "Connecting to GitHub Releases…",
      };
      renderUpdateBanner();
      post({
        cmd: "installUpdate",
        msi_url: state.updateInfo.msiUrl || null,
        msi_name: state.updateInfo.msiName || null,
        release_url: state.updateInfo.releaseUrl || null,
      });
    });
    document.getElementById("btn-update-notes").addEventListener("click", () => {
      if (state.updateInfo && state.updateInfo.releaseUrl) {
        post({ cmd: "openExternalUrl", url: state.updateInfo.releaseUrl });
      }
    });
    document.getElementById("btn-update-dismiss").addEventListener("click", () => {
      state.updateModalOpen = false;
      renderUpdateBanner();
    });
    document.getElementById("btn-check-updates").addEventListener("click", () => {
      state.updateAutoPromptedVersion = null;
      state.updateProgress = null;
      post({ cmd: "checkForUpdates" });
    });
    document.getElementById("btn-open-logs").addEventListener("click", () => {
      post({ cmd: "openLogsFolder" });
    });

    document.querySelectorAll("#density-group .win-seg").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.density = btn.dataset.density;
        document.querySelectorAll("#density-group .win-seg").forEach((b) => {
          b.classList.toggle("is-active", b === btn);
        });
        renderGrid();
      });
    });

    const searchInp = document.getElementById("search-input");
    const searchClear = document.getElementById("search-clear");
    searchInp.addEventListener("input", () => {
      state.search = searchInp.value;
      searchClear.hidden = state.search.length === 0;
      renderGrid();
    });
    searchClear.addEventListener("click", () => {
      state.search = "";
      searchInp.value = "";
      searchClear.hidden = true;
      renderGrid();
    });

    document.getElementById("sort-select").addEventListener("change", (e) => {
      state.sortBy = e.target.value;
      renderGrid();
    });

    document.getElementById("btn-refresh").addEventListener("click", () => post({ cmd: "refreshLibrary" }));
    document.getElementById("btn-refresh-displays").addEventListener("click", () => post({ cmd: "refreshLibrary" }));
    document.getElementById("btn-pause").addEventListener("click", () => post({ cmd: "togglePause" }));
    document.getElementById("btn-mute").addEventListener("click", () => post({ cmd: "toggleMute" }));
    document.getElementById("btn-reload").addEventListener("click", () => post({ cmd: "reloadWallpaper" }));
    document.getElementById("btn-next-wp").addEventListener("click", () => post({ cmd: "nextWallpaper" }));
    document.getElementById("btn-next-wallpaper-now").addEventListener("click", () => post({ cmd: "nextWallpaper" }));

    document.querySelectorAll("#display-mode-pivot .win-seg").forEach((btn) => {
      btn.addEventListener("click", () => {
        const mode = btn.dataset.displayMode;
        if (mode) post({ cmd: "setDisplayMode", mode });
      });
    });

    const displaysDefMonSel = document.getElementById("displays-default-monitor");
    if (displaysDefMonSel) {
      displaysDefMonSel.addEventListener("change", () => {
        state.inspectorMonitorOverridden = false;
        post({ cmd: "setDefaultMonitor", monitor_key: displaysDefMonSel.value || "default" });
      });
    }

    const inspMonSel = document.getElementById("insp-monitor");
    if (inspMonSel) {
      inspMonSel.addEventListener("change", () => {
        state.inspectorMonitorOverridden = true;
      });
    }

    document.querySelectorAll("#settings-subnav .settings-subtab").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.settingsTab = btn.dataset.settingsTab || "quality";
        renderSettingsTab();
      });
    });

    const wpAlignSel = document.getElementById("wp-alignment");
    const wpSpeedInp = document.getElementById("wp-speed");
    const wpSpeedVal = document.getElementById("wp-speed-val");
    function pushWallpaperDisplay() {
      const wp = selectedWallpaper();
      if (!wp) return;
      post({
        cmd: "saveWallpaperDisplay",
        path: wp.path,
        alignment: wpAlignSel.value || "cover",
        playback_speed: Number(wpSpeedInp.value) || 1.0,
        apply_now: true,
      });
    }
    wpAlignSel.addEventListener("change", pushWallpaperDisplay);
    wpSpeedInp.addEventListener("input", () => {
      wpSpeedVal.textContent = `${Number(wpSpeedInp.value).toFixed(2)}×`;
      updateSliderFill(wpSpeedInp);
    });
    wpSpeedInp.addEventListener("change", pushWallpaperDisplay);

    const wpPlSel = document.getElementById("wp-playlist-select");
    wpPlSel.addEventListener("change", () => syncInspectorPlaylistButton(selectedWallpaper()));
    document.getElementById("btn-wp-playlist-toggle").addEventListener("click", () => {
      const wp = selectedWallpaper();
      if (wp && wpPlSel.value) toggleWallpaperInPlaylist(wpPlSel.value, wp);
    });

    const ruleExeInp = document.getElementById("app-rule-exe");
    const ruleActionSel = document.getElementById("app-rule-action");
    document.getElementById("btn-add-app-rule").addEventListener("click", () => {
      addOrUpdateAppRule(ruleExeInp.value, ruleActionSel.value || "pause");
      ruleExeInp.value = "";
    });
    ruleExeInp.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        addOrUpdateAppRule(ruleExeInp.value, ruleActionSel.value || "pause");
        ruleExeInp.value = "";
      }
    });
    document.querySelectorAll("#app-rule-chips .quick-chip").forEach((chip) => {
      chip.addEventListener("click", () => {
        addOrUpdateAppRule(chip.dataset.quickExe, chip.dataset.quickAction || "pause");
      });
    });

    const plNameInp = document.getElementById("playlist-new-name");
    function createNamedPlaylist() {
      const name = (plNameInp.value || "").trim();
      if (!name) return;
      const slug = `pl_${Date.now().toString(36)}_${Math.random().toString(36).slice(2, 6)}`;
      state.playlistsDraft.push({ id: slug, name, items: [] });
      if (!state.activePlaylistIdDraft) state.activePlaylistIdDraft = slug;
      plNameInp.value = "";
      post({
        cmd: "savePlaylists",
        playlists: state.playlistsDraft,
        active_playlist_id: state.activePlaylistIdDraft,
      });
    }
    document.getElementById("btn-create-playlist").addEventListener("click", createNamedPlaylist);
    plNameInp.addEventListener("keydown", (e) => {
      if (e.key === "Enter") {
        e.preventDefault();
        createNamedPlaylist();
      }
    });
    document.getElementById("set-active-playlist").addEventListener("change", (e) => {
      state.activePlaylistIdDraft = e.target.value || null;
      post({
        cmd: "savePlaylists",
        playlists: state.playlistsDraft,
        active_playlist_id: state.activePlaylistIdDraft,
      });
    });

    document.getElementById("btn-insp-fav").addEventListener("click", () => {
      const wp = selectedWallpaper();
      if (wp) post({ cmd: "toggleFavorite", path: wp.path });
    });

    document.getElementById("btn-apply").addEventListener("click", () => applySelectedWallpaper(true));
    document.getElementById("btn-stop").addEventListener("click", () => post({ cmd: "stopWallpaper" }));
    document.getElementById("btn-open-folder").addEventListener("click", () => {
      const wp = selectedWallpaper();
      if (wp) post({ cmd: "openFolder", path: wp.path });
    });

    document.getElementById("btn-save-props").addEventListener("click", () => {
      const wp = selectedWallpaper();
      if (!wp) return;
      post({ cmd: "saveWallpaperProperties", path: wp.path, overrides: state.draftProps, apply_now: true });
    });

    const wpAudioEnabled = document.getElementById("wp-audio-enabled");
    const wpAudioVol = document.getElementById("wp-audio-vol");
    const wpAudioVolVal = document.getElementById("wp-audio-vol-val");
    const wpAudioVolRow = document.getElementById("wp-audio-vol-row");

    wpAudioEnabled.addEventListener("change", () => {
      const wp = selectedWallpaper();
      if (!wp) return;
      const muted = !wpAudioEnabled.checked;
      wpAudioVolRow.classList.toggle("is-muted-row", muted);
      post({
        cmd: "saveWallpaperAudio",
        path: wp.path,
        muted,
        volume: wp.audioVolume != null ? wp.audioVolume : null,
        apply_now: true,
      });
    });

    wpAudioVol.addEventListener("input", () => {
      wpAudioVolVal.textContent = `${wpAudioVol.value}%`;
      updateSliderFill(wpAudioVol);
    });

    wpAudioVol.addEventListener("change", () => {
      const wp = selectedWallpaper();
      if (!wp) return;
      const vol = Math.max(0, Math.min(100, Number(wpAudioVol.value) || 0));
      const muted = !wpAudioEnabled.checked || vol === 0;
      if (vol === 0) {
        wpAudioEnabled.checked = false;
        wpAudioVolRow.classList.add("is-muted-row");
      }
      post({
        cmd: "saveWallpaperAudio",
        path: wp.path,
        muted,
        volume: vol,
        apply_now: true,
      });
    });

    document.getElementById("btn-reset-props").addEventListener("click", () => {
      const wp = selectedWallpaper();
      if (!wp) return;
      state.draftProps = {};
      post({ cmd: "resetWallpaperProperties", path: wp.path, apply_now: true });
    });

    // Settings quality presets + granular controls
    document.querySelectorAll("#quality-presets .win-seg").forEach((btn) => {
      btn.addEventListener("click", () => {
        if (btn.disabled) return;
        applyQualityPresetToSettingsForm(btn.dataset.preset);
      });
    });

    document.querySelectorAll("#set-render-scale .win-seg").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.qualityDraft.renderScalePercent = Number(btn.dataset.scale) || 100;
        state.qualityDraft.preset = detectMatchingQualityPreset();
        syncQualityPresetButtons();
      });
    });

    document.querySelectorAll("#set-particle-density .win-seg").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.qualityDraft.particleDensityPercent = Number(btn.dataset.density) || 100;
        state.qualityDraft.preset = detectMatchingQualityPreset();
        syncQualityPresetButtons();
      });
    });

    for (const id of ["set-bloom", "set-shadow-quality", "set-reflections", "set-ssao"]) {
      document.getElementById(id).addEventListener("change", () => {
        state.qualityDraft.preset = detectMatchingQualityPreset();
        syncQualityPresetButtons();
      });
    }

    document.querySelectorAll("#fps-presets .win-seg").forEach((btn) => {
      btn.addEventListener("click", () => {
        const fps = Number(btn.dataset.fps);
        document.getElementById("set-fps").value = String(fps);
        syncFpsPresetButtons(fps);
        state.qualityDraft.preset = detectMatchingQualityPreset();
        syncQualityPresetButtons();
      });
    });
    document.getElementById("set-fps").addEventListener("input", (e) => {
      syncFpsPresetButtons(Number(e.target.value));
      state.qualityDraft.preset = detectMatchingQualityPreset();
      syncQualityPresetButtons();
    });
    const volInp = document.getElementById("set-volume");
    volInp.addEventListener("input", () => {
      document.getElementById("set-volume-val").textContent = `${volInp.value}%`;
      updateSliderFill(volInp);
    });

    document.getElementById("btn-run-wizard").addEventListener("click", () => {
      openOnboardingFromSettings(state.settings);
    });

    // First-run onboarding wizard wiring
    document.querySelectorAll("#ob-preset-grid .ob-preset-card").forEach((card) => {
      card.addEventListener("click", () => {
        const preset = card.dataset.obPreset;
        if (!QUALITY_PRESETS[preset]) return;
        state.onboarding.preset = preset;
        state.onboarding.fps = QUALITY_PRESETS[preset].targetFps;
        renderOnboarding();
      });
    });
    document.querySelectorAll("#ob-fps-pivot .win-seg").forEach((btn) => {
      btn.addEventListener("click", () => {
        state.onboarding.fps = Number(btn.dataset.obFps) || 30;
        renderOnboarding();
      });
    });
    document.getElementById("ob-pause-fs").addEventListener("change", (e) => { state.onboarding.pauseFs = e.target.checked; });
    document.getElementById("ob-pause-max").addEventListener("change", (e) => { state.onboarding.pauseMax = e.target.checked; });
    document.getElementById("ob-pause-bat").addEventListener("change", (e) => { state.onboarding.pauseBat = e.target.checked; });
    document.getElementById("ob-close-tray").addEventListener("change", (e) => { state.onboarding.closeTray = e.target.checked; });
    document.getElementById("ob-start-windows").addEventListener("change", (e) => { state.onboarding.startWindows = e.target.checked; });

    document.getElementById("ob-btn-back").addEventListener("click", () => {
      if (state.onboarding.step > 1) {
        state.onboarding.step -= 1;
        renderOnboarding();
      }
    });
    document.getElementById("ob-btn-next").addEventListener("click", () => {
      if (state.onboarding.step < 3) {
        state.onboarding.step += 1;
        renderOnboarding();
      } else {
        finishOnboarding(false);
      }
    });
    document.getElementById("ob-btn-discover").addEventListener("click", () => finishOnboarding(true));
    document.getElementById("ob-btn-skip").addEventListener("click", () => finishOnboarding(false));

    document.getElementById("btn-browse-assets").addEventListener("click", () => post({ cmd: "browseFolder", target: "weAssets" }));
    const locateAssetsBtn = document.getElementById("btn-locate-we-assets");
    if (locateAssetsBtn) {
      locateAssetsBtn.addEventListener("click", () => {
        switchView("settings");
        switchSettingsTab("general");
      });
    }
    document.getElementById("btn-browse-dir").addEventListener("click", () => post({ cmd: "browseFolder", target: "extraDir" }));
    document.getElementById("btn-open-config-dir").addEventListener("click", () => {
      if (state.configPath) post({ cmd: "openFolder", path: state.configPath });
    });

    document.getElementById("btn-save-settings").addEventListener("click", () => {
      const fps = Math.max(1, Math.min(240, Number(document.getElementById("set-fps").value) || 30));
      const vol = Math.max(0, Math.min(100, Number(volInp.value) || 0));
      const weAssets = document.getElementById("set-we-assets").value.trim();
      const matchedPreset = detectMatchingQualityPreset();
      state.inspectorMonitorOverridden = false;
      post({
        cmd: "saveSettings",
        quality_preset: matchedPreset,
        target_fps: fps,
        render_scale_percent: Number(state.qualityDraft.renderScalePercent) || 100,
        particle_density_percent: Number(state.qualityDraft.particleDensityPercent) || 100,
        bloom_enabled: document.getElementById("set-bloom").checked,
        shadow_quality: document.getElementById("set-shadow-quality").value || "high",
        reflections_enabled: document.getElementById("set-reflections").checked,
        ssao_enabled: document.getElementById("set-ssao").checked,
        master_volume: vol,
        muted: document.getElementById("set-muted").checked,
        pause_on_fullscreen: document.getElementById("set-pause-fs").checked,
        pause_on_maximized: document.getElementById("set-pause-max").checked,
        pause_on_battery_saver: document.getElementById("set-pause-bat").checked,
        pause_on_battery: document.getElementById("set-pause-battery").checked,
        mute_on_other_audio: document.getElementById("set-mute-other-audio").checked,
        default_monitor: (document.getElementById("set-default-monitor") && document.getElementById("set-default-monitor").value) || "default",
        global_hotkeys_enabled: document.getElementById("set-global-hotkeys").checked,
        high_perf_gpu: document.getElementById("set-gpu").value === "high",
        close_to_tray: document.getElementById("set-close-tray").checked,
        start_with_windows: document.getElementById("set-start-windows").checked,
        check_for_updates: document.getElementById("set-check-updates").checked,
        playlist_interval_minutes: Number(document.getElementById("set-playlist-interval").value) || 0,
        playlist_favorites_only: document.getElementById("set-playlist-fav").checked,
        playlist_shuffle: document.getElementById("set-playlist-shuffle").checked,
        we_assets_override: weAssets.length > 0 ? weAssets : null,
        extra_library_dirs: state.extraDirsDraft,
      });
    });

    window.addEventListener("keydown", (e) => {
      const tag = (e.target && e.target.tagName) ? e.target.tagName.toLowerCase() : "";
      const typing = tag === "input" || tag === "textarea" || tag === "select";
      if (e.key === "Escape") {
        closeContextMenu();
        closeImportMenu();
        if (document.activeElement === searchInp) {
          state.search = "";
          searchInp.value = "";
          searchClear.hidden = true;
          searchInp.blur();
          renderGrid();
        }
      } else if (e.key === "/" && !typing) {
        e.preventDefault();
        if (state.view === "discover") wsSearchInp.focus();
        else {
          if (state.view !== "installed" && state.view !== "favorites") switchView("installed");
          searchInp.focus();
        }
      } else if (e.key === " " && !typing && state.status.activePath) {
        e.preventDefault();
        post({ cmd: "togglePause" });
      }
    });

    window.addEventListener("blur", () => stopHoverAnimation());
    document.querySelectorAll(".grid-scroll").forEach((el) => {
      el.addEventListener("scroll", () => stopHoverAnimation(), { passive: true });
    });

    window.addEventListener("resize", () => {
      closeContextMenu();
      closeImportMenu();
      if (state.view === "displays") renderDisplays();
    });
  }

  document.addEventListener("DOMContentLoaded", () => {
    wireEvents();
    post({ cmd: "bootstrap" });
  });
})();
