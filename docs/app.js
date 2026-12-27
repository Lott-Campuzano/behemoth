(() => {
  "use strict";

  const root = document.documentElement;
  const STORAGE_KEY = "behemoth-theme";
  const themeToggle = document.getElementById("theme-toggle");
  const menuToggle = document.getElementById("menu-toggle");
  const nav = document.getElementById("nav-principal");
  const header = document.querySelector(".site-header");
  const backToTop = document.getElementById("back-to-top");
  const toast = document.getElementById("toast");
  let toastTimer = 0;

  /* ---------- Tema claro / oscuro ---------- */
  const systemDark = window.matchMedia("(prefers-color-scheme: dark)");

  function storedTheme() {
    try {
      const value = localStorage.getItem(STORAGE_KEY);
      return value === "light" || value === "dark" ? value : null;
    } catch {
      return null;
    }
  }

  const themeColorMeta = document.getElementById("theme-color");

  function effectiveTheme() {
    const explicit = root.dataset.theme;
    if (explicit === "light" || explicit === "dark") return explicit;
    return "light";
  }

  function syncThemeButton() {
    if (!themeToggle) return;
    const isDark = effectiveTheme() === "dark";
    const next = isDark ? "claro" : "oscuro";
    themeToggle.setAttribute("aria-label", `Cambiar al tema ${next}`);
    themeToggle.setAttribute("title", `Cambiar al tema ${next}`);
    if (themeColorMeta) {
      themeColorMeta.setAttribute("content", isDark ? "#101114" : "#ecebe6");
    }
  }

  function applyTheme(theme) {
    root.dataset.theme = theme === "dark" ? "dark" : "light";
    syncThemeButton();
  }

  applyTheme(storedTheme());

  if (themeToggle) {
    themeToggle.addEventListener("click", () => {
      const next = effectiveTheme() === "dark" ? "light" : "dark";
      applyTheme(next);
      try {
        localStorage.setItem(STORAGE_KEY, next);
      } catch {
        /* Almacenamiento bloqueado: el tema sigue funcionando en esta sesión. */
      }
    });
  }

  if (typeof systemDark.addEventListener === "function") {
    systemDark.addEventListener("change", syncThemeButton);
  }

  /* ---------- Menú móvil ---------- */
  function closeMenu() {
    if (!nav || !menuToggle) return;
    nav.classList.remove("is-open");
    menuToggle.setAttribute("aria-expanded", "false");
    menuToggle.setAttribute("aria-label", "Abrir menú de navegación");
  }

  if (menuToggle && nav) {
    menuToggle.addEventListener("click", () => {
      const open = nav.classList.toggle("is-open");
      menuToggle.setAttribute("aria-expanded", String(open));
      menuToggle.setAttribute("aria-label", open ? "Cerrar menú de navegación" : "Abrir menú de navegación");
    });

    nav.querySelectorAll("a").forEach((link) => {
      link.addEventListener("click", closeMenu);
    });

    document.addEventListener("keydown", (event) => {
      if (event.key === "Escape") closeMenu();
    });

    document.addEventListener("click", (event) => {
      if (!nav.classList.contains("is-open")) return;
      if (nav.contains(event.target) || menuToggle.contains(event.target)) return;
      closeMenu();
    });
  }

  /* ---------- Sombra del encabezado y botón "volver arriba" ---------- */
  let ticking = false;

  function onScroll() {
    const y = window.scrollY;
    if (header) header.classList.toggle("is-scrolled", y > 12);
    if (backToTop) backToTop.classList.toggle("is-visible", y > 700);
    ticking = false;
  }

  function requestScrollUpdate() {
    if (ticking) return;
    ticking = true;
    window.requestAnimationFrame(onScroll);
  }

  window.addEventListener("scroll", requestScrollUpdate, { passive: true });
  onScroll();

  /* ---------- Pestañas de sistema operativo ---------- */
  document.querySelectorAll('[role="tablist"]').forEach((tablist) => {
    const tabs = Array.from(tablist.querySelectorAll('[role="tab"]'));
    if (tabs.length === 0) return;

    function activateTab(tab, moveFocus) {
      tabs.forEach((item) => {
        const selected = item === tab;
        item.setAttribute("aria-selected", String(selected));
        item.tabIndex = selected ? 0 : -1;
        item.classList.toggle("is-active", selected);
        const panel = document.getElementById(item.getAttribute("aria-controls"));
        if (panel) panel.hidden = !selected;
      });
      syncScrollRegions();
      if (moveFocus) tab.focus();
    }

    tabs.forEach((tab, index) => {
      tab.addEventListener("click", () => activateTab(tab, false));
      tab.addEventListener("keydown", (event) => {
        let nextIndex = index;
        if (event.key === "ArrowRight") nextIndex = (index + 1) % tabs.length;
        else if (event.key === "ArrowLeft") nextIndex = (index - 1 + tabs.length) % tabs.length;
        else if (event.key === "Home") nextIndex = 0;
        else if (event.key === "End") nextIndex = tabs.length - 1;
        else return;
        event.preventDefault();
        activateTab(tabs[nextIndex], true);
      });
    });
  });

  /* ---------- Copiar comandos ---------- */
  function showToast(message) {
    if (!toast) return;
    toast.textContent = message;
    toast.classList.add("is-visible");
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => toast.classList.remove("is-visible"), 2200);
  }

  function fallbackCopy(text) {
    const area = document.createElement("textarea");
    area.value = text;
    area.setAttribute("readonly", "");
    area.style.position = "fixed";
    area.style.top = "-1000px";
    area.style.opacity = "0";
    document.body.appendChild(area);
    area.select();
    const ok = document.execCommand("copy");
    area.remove();
    if (!ok) throw new Error("No se pudo copiar");
  }

  document.querySelectorAll("[data-copy]").forEach((button) => {
    button.addEventListener("click", async () => {
      const target = document.getElementById(button.dataset.copy);
      if (!target) return;
      const text = target.innerText.replace(/\s+$/g, "");
      const original = button.dataset.label || button.textContent;
      button.dataset.label = original;
      try {
        if (navigator.clipboard && window.isSecureContext) {
          await navigator.clipboard.writeText(text);
        } else {
          fallbackCopy(text);
        }
        button.textContent = "Copiado";
        button.classList.add("is-copied");
        showToast("Comando copiado al portapapeles");
        window.setTimeout(() => {
          button.textContent = original;
          button.classList.remove("is-copied");
        }, 1800);
      } catch {
        showToast("No se pudo copiar. Selecciona el texto manualmente.");
      }
    });
  });

  /* ---------- Filtro de comandos ---------- */
  const filterInput = document.getElementById("command-filter");
  const tableRows = Array.from(document.querySelectorAll("#commands-table tbody tr[data-command]"));
  const emptyRow = document.getElementById("commands-empty");
  const commandCount = document.getElementById("command-count");

  function normalize(value) {
    return value
      .normalize("NFD")
      .replace(/[\u0300-\u036f]/g, "")
      .toLowerCase();
  }

  if (filterInput && tableRows.length > 0) {
    const updateCommands = () => {
      const query = normalize(filterInput.value.trim());
      let visible = 0;
      tableRows.forEach((row) => {
        const haystack = normalize(`${row.dataset.command || ""} ${row.textContent}`);
        const matches = query === "" || haystack.includes(query);
        row.hidden = !matches;
        if (matches) visible += 1;
      });
      if (emptyRow) emptyRow.hidden = visible !== 0;
      if (commandCount) {
        commandCount.textContent =
          query === ""
            ? `${tableRows.length} comandos disponibles`
            : `${visible} de ${tableRows.length} comandos`;
      }
    };

    filterInput.addEventListener("input", updateCommands);
    updateCommands();
  }

  /* ---------- Galería de capturas ---------- */
  const lightbox = document.getElementById("lightbox");
  const lightboxImage = document.getElementById("lightbox-img");
  const lightboxCaption = document.getElementById("lightbox-caption");
  const lightboxClose = document.getElementById("lightbox-close");
  let lightboxTrigger = null;

  if (lightbox && lightboxImage && typeof lightbox.showModal === "function") {
    document.querySelectorAll("[data-lightbox]").forEach((trigger) => {
      trigger.addEventListener("click", () => {
        const preview = trigger.querySelector("img");
        lightboxTrigger = trigger;
        lightboxImage.src = trigger.dataset.src || (preview ? preview.src : "");
        lightboxImage.alt = preview ? preview.alt : "Captura de Behemoth";
        if (lightboxCaption) lightboxCaption.textContent = trigger.dataset.caption || "";
        lightbox.showModal();
        document.body.classList.add("lightbox-open");
      });
    });

    const closeLightbox = () => {
      if (lightbox.open) lightbox.close();
    };

    if (lightboxClose) lightboxClose.addEventListener("click", closeLightbox);

    lightbox.addEventListener("click", (event) => {
      if (event.target === lightbox) closeLightbox();
    });

    lightbox.addEventListener("close", () => {
      document.body.classList.remove("lightbox-open");
      if (lightboxTrigger) lightboxTrigger.focus();
    });
  }

  /* ---------- Enlace activo en la navegación ---------- */
  const navLinks = Array.from(document.querySelectorAll("#nav-principal a[href^='#']"));
  const sections = navLinks
    .map((link) => document.querySelector(link.getAttribute("href")))
    .filter((section) => section !== null);

  if (sections.length > 0 && "IntersectionObserver" in window) {
    const setActive = (id) => {
      navLinks.forEach((link) => {
        const active = link.getAttribute("href") === `#${id}`;
        link.classList.toggle("is-active", active);
        if (active) link.setAttribute("aria-current", "location");
        else link.removeAttribute("aria-current");
      });
    };

    const observer = new IntersectionObserver(
      (entries) => {
        const visible = entries
          .filter((entry) => entry.isIntersecting)
          .sort((a, b) => b.intersectionRatio - a.intersectionRatio);
        if (visible.length > 0) setActive(visible[0].target.id);
      },
      { rootMargin: "-35% 0px -55% 0px", threshold: [0, 0.15, 0.35] }
    );

    sections.forEach((section) => observer.observe(section));
  }

  /* ---------- Regiones desplazables accesibles ---------- */
  const scrollRegions = Array.from(document.querySelectorAll(".terminal pre, .code-block pre, .table-wrap"));

  function syncScrollRegions() {
    scrollRegions.forEach((region) => {
      const scrollable = region.scrollWidth > region.clientWidth + 1;
      if (scrollable) {
        if (!region.hasAttribute("tabindex")) region.setAttribute("tabindex", "0");
        if (!region.hasAttribute("role")) region.setAttribute("role", "region");
        if (!region.hasAttribute("aria-label")) {
          const block = region.closest(".code-block, .terminal");
          const label = block ? block.querySelector(".code-label, .terminal-title") : null;
          const name = label
            ? label.textContent.trim()
            : region.classList.contains("table-wrap")
              ? "Tabla de comandos"
              : "Contenido desplazable";
          region.setAttribute("aria-label", name);
        }
      } else {
        region.removeAttribute("tabindex");
        region.removeAttribute("role");
        region.removeAttribute("aria-label");
      }
    });
  }

  syncScrollRegions();
  window.addEventListener("resize", syncScrollRegions);

  /* ---------- Filtro de ayuda (ayuda.html) ---------- */
  const helpFilter = document.getElementById("help-filter");
  const helpClear = document.getElementById("help-clear");
  const helpCount = document.getElementById("help-count");
  const helpEmpty = document.getElementById("help-empty");
  const helpItems = Array.from(document.querySelectorAll("[data-help-item]"));

  function updateHelpFilter() {
    if (!helpFilter || !helpItems.length) return;
    const q = helpFilter.value.trim().toLowerCase();
    let visible = 0;
    helpItems.forEach((item) => {
      const match = !q || item.textContent.toLowerCase().includes(q);
      item.hidden = !match;
      if (match) visible += 1;
      if (q && match) item.open = true;
    });
    if (helpCount) {
      helpCount.textContent =
        visible === 1 ? "1 solución disponible" : `${visible} soluciones disponibles`;
    }
    if (helpEmpty) helpEmpty.hidden = visible > 0;
  }

  if (helpFilter && helpItems.length) {
    helpFilter.addEventListener("input", updateHelpFilter);
    if (helpClear) {
      helpClear.addEventListener("click", () => {
        helpFilter.value = "";
        updateHelpFilter();
        helpFilter.focus();
      });
    }
  }

  /* ---------- Año del pie de página ---------- */
  const year = document.getElementById("current-year");
  if (year) year.textContent = String(new Date().getFullYear());
})();
