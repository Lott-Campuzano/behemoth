import { test, expect, type Page } from "@playwright/test";

/* Flujos de interfaz de FLMX: filtros del catálogo, kit local, tema,
   formularios y fallback sin backend. */

let clientErrors: string[] = [];

test.beforeEach(async ({ page }) => {
  clientErrors = [];
  page.on("pageerror", (error) => clientErrors.push(`pageerror: ${error.message}`));
  page.on("console", (message) => {
    if (message.type() !== "error") return;
    const text = message.text();
    if (/Failed to load resource/i.test(text)) return;
    clientErrors.push(`console: ${text}`);
  });
});

test.afterEach(() => {
  expect(clientErrors, `Errores de consola/página:\n${clientErrors.join("\n")}`).toEqual([]);
});

async function openKit(page: Page) {
  const width = page.viewportSize()?.width ?? 1440;
  if (width < 640) {
    const nav = page.locator("#mobile-nav");
    if (!(await nav.isVisible())) await page.locator("[data-menu-toggle]").click();
    await expect(nav).toBeVisible();
    await page.locator("#kit-open-mobile").click();
    await expect(nav).not.toBeVisible();
  } else {
    await page.locator("#kit-open").click();
  }
  await expect(page.locator("#kit-dialog")).toBeVisible();
}

test.describe("catálogo y filtros", () => {
  test("deep link ?c=fonts filtra por categoría y actualiza chips y URL", async ({ page }) => {
    await page.goto("catalogo/?c=fonts");
    const chip = page.locator('[data-filter-category="fonts"]');
    await expect(chip).toHaveAttribute("aria-pressed", "true");

    const state = await page.evaluate(() => {
      const cards = [...document.querySelectorAll<HTMLElement>("[data-asset-card]")];
      const visible = cards.filter((card) => !card.hidden);
      return {
        total: cards.length,
        visible: visible.length,
        categories: [...new Set(visible.map((card) => card.dataset.category))],
        count: document.querySelector("#catalog-count")?.textContent?.trim() || "",
      };
    });
    expect(state.total).toBe(1000);
    expect(state.visible).toBeGreaterThan(0);
    expect(state.visible).toBeLessThan(1000);
    expect(state.categories).toEqual(["fonts"]);
    expect(state.count).toBe(`${state.visible} recursos`);

    await page.locator('[data-filter-category="code"]').click();
    await expect(page).toHaveURL(/[?&]c=code/);
    await expect(page.locator('[data-filter-category="code"]')).toHaveAttribute("aria-pressed", "true");
    await expect(page.locator('[data-filter-category="fonts"]')).toHaveAttribute("aria-pressed", "false");
    const categories = await page.evaluate(() => [
      ...new Set(
        [...document.querySelectorAll<HTMLElement>("[data-asset-card]")]
          .filter((card) => !card.hidden)
          .map((card) => card.dataset.category),
      ),
    ]);
    expect(categories).toEqual(["code"]);
  });

  test("búsqueda filtra por tokens, sin resultados muestra vacío y reset limpia todo", async ({ page }) => {
    await page.goto("catalogo/");
    const search = page.locator("#catalog-search");
    const visibleCount = () =>
      page.evaluate(() => [...document.querySelectorAll<HTMLElement>("[data-asset-card]")].filter((card) => !card.hidden).length);

    await search.fill("inter");
    await expect.poll(visibleCount).toBeGreaterThan(0);
    await expect(page).toHaveURL(/[?&]q=inter/);
    const searchState = await page.evaluate(() => {
      const visible = [...document.querySelectorAll<HTMLElement>("[data-asset-card]")].filter((card) => !card.hidden);
      return {
        count: visible.length,
        allMatch: visible.every((card) => (card.dataset.search || "").includes("inter")),
        label: document.querySelector("#catalog-count")?.textContent?.trim() || "",
      };
    });
    expect(searchState.count).toBeLessThan(1000);
    expect(searchState.allMatch).toBe(true);
    expect(searchState.label).toBe(`${searchState.count} recursos`);

    await search.fill("zzzz-no-existe-xyz");
    await expect(page.locator("#catalog-empty")).toBeVisible();
    await expect(page.locator("#catalog-reset")).toBeVisible();
    await expect.poll(visibleCount).toBe(0);
    await expect(page.locator("#catalog-count")).toHaveText("0 recursos");

    await page.locator("#catalog-reset-empty").click();
    await expect.poll(visibleCount).toBe(1000);
    await expect(page.locator("#catalog-empty")).not.toBeVisible();
    await expect(page.locator("#catalog-reset")).not.toBeVisible();
    await expect(page).not.toHaveURL(/\?/);
    await expect(search).toHaveValue("");
  });
});

test.describe("kit local", () => {
  test("añadir, persistir, abrir con Escape y vaciar kit", async ({ page }) => {
    await page.goto("catalogo/");
    const button = page.locator("[data-kit]").first();
    const id = await button.getAttribute("data-kit");
    const title = await button.getAttribute("data-title");
    expect(id).toBeTruthy();
    expect(title).toBeTruthy();

    await expect(button).toHaveAttribute("aria-pressed", "false");
    await button.click();
    await expect(button).toHaveAttribute("aria-pressed", "true");
    await expect(button).toHaveAttribute("aria-label", new RegExp(`Quitar ${title as string}`));
    await expect(page.locator("#kit-count")).toHaveText("1");
    expect(await page.evaluate(() => localStorage.getItem("flmx-kit-v1"))).toBe(JSON.stringify([id]));

    await page.reload();
    await expect(page.locator("#kit-count")).toHaveText("1");
    const reloaded = page.locator(`[data-kit="${id}"]`);
    await expect(reloaded).toHaveAttribute("aria-pressed", "true");

    await openKit(page);
    await expect(page.locator("#kit-list")).toContainText(title as string);
    await expect(page.locator("#kit-list")).toContainText("Quitar");
    await expect(page.locator("#kit-empty")).not.toBeVisible();

    await page.keyboard.press("Escape");
    await expect(page.locator("#kit-dialog")).not.toBeVisible();

    await openKit(page);
    await page.locator("#kit-clear").click();
    await expect(page.locator("#kit-status")).toHaveText("Kit vacío.");
    await expect(page.locator("#kit-count")).toHaveText("0");
    await expect(page.locator("#kit-empty")).toBeVisible();
    expect(await page.evaluate(() => localStorage.getItem("flmx-kit-v1"))).toBe("[]");

    await page.locator("#kit-dialog .dialog-close").click();
    await expect(page.locator("#kit-dialog")).not.toBeVisible();
    await expect(page.locator(`[data-kit="${id}"]`)).toHaveAttribute("aria-pressed", "false");
  });
});

test.describe("solicitudes sin backend", () => {
  test("si window.open devuelve null, /pedir/ muestra el texto copiable", async ({ page }) => {
    await page.goto("pedir/");
    const form = page.locator("#upload-form");
    await form.locator('[name="title"]').fill("Recurso de prueba");
    await form.locator('[name="category"]').selectOption({ index: 1 });
    await form.locator('[name="license"]').selectOption("MIT");
    await form.locator('[name="link"]').fill("https://example.com/recurso");
    await form.locator('[name="description"]').fill("Descripción de prueba para la solicitud de carga.");
    await form.locator('input[type="checkbox"][required]').check();
    await page.evaluate(() => {
      window.open = () => null;
    });
    await form.locator('button[type="submit"]').click();

    const dialog = page.locator("#fallback-dialog");
    await expect(dialog).toBeVisible();
    const text = await page.locator("#fallback-text").inputValue();
    expect(text).toContain("Solicitud de carga");
    expect(text).toContain("Recurso de prueba");
    expect(text).toContain("https://example.com/recurso");
    expect(text).toContain("Enviada desde FLMX");
    await expect(page.locator("#fallback-status")).toHaveAttribute("role", "status");
    await expect(page.locator("#upload-status")).toContainText("Copia la solicitud");

    await dialog.locator(".dialog-close").click();
    await expect(dialog).not.toBeVisible();
  });

  test("formulario vacío no abre solicitud ni diálogo", async ({ page }) => {
    await page.goto("pedir/");
    await page.locator('#upload-form button[type="submit"]').click();
    await expect(page.locator("#fallback-dialog")).not.toBeVisible();
    const invalid = await page.evaluate(
      () => !(document.querySelector("#upload-form") as HTMLFormElement).checkValidity(),
    );
    expect(invalid).toBe(true);
  });
});
