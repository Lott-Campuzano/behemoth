import { expect, test } from "@playwright/test";

/**
 * Behemoth E2E — Controles Globales y Personalización de La Freqüencia / Nostalgia UI:
 * 1. Alcance global de `--ui-opacity` en navbar, drawer, modal, cards, paneles y reproductor.
 * 2. Alcance global de `--ui-radius` y `--ui-radius-media` en botones, contenedores, portadas,
 *    miniaturas, avatares y embeds.
 * 3. Independencia estricta de `data-font-preset` (Serifa) respecto a `data-theme` + reset.
 * 4. Presencia de los 30 presets con reemplazos (Nintendo Wii/GameCube/Xbox Original) y
 *    desambiguaciones (BeOS (Acapulco), webOS Palm (Madero)).
 * 5. Controles de Fractal (24 tipos de cristal) y Bokeh (7 modos) + persistencia sin FOUC.
 */

test.describe("Controles globales Nostalgia UI en La Freqüencia", () => {
  test("el selector expone los 30 presets canónicos con reemplazos y desambiguaciones", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();

    const drawer = page.getByRole("dialog", { name: /Selector de temas Nostalgia UI/i });
    await expect(drawer).toBeVisible();
    await expect(drawer.getByText(/30 temas/i)).toBeVisible();

    for (const expectedLabel of [
      "Editorial Clásico (Portales)",
      "Nintendo Wii (Metepec)",
      "Nintendo GameCube (Ixtapan)",
      "Xbox Original (1ra Gen) (Toluca)",
      "BeOS (Acapulco)",
      "webOS Palm (Madero)",
      "Deezer Style (Tampico)",
      "FL Studio (Altamira)",
      "Framer (Chiapas)",
      "Apple Music style (Veracruz)",
    ]) {
      await expect(drawer.getByRole("button", { name: new RegExp(expectedLabel.replace(/[()]/g, "\\$&"), "i") })).toBeVisible();
    }
  });

  test("--ui-opacity afecta globalmente navbar, drawer, cards, paneles y reproductor", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();

    const slider = page.locator("#fq-transparency");
    await slider.fill("55");
    await slider.dispatchEvent("input");
    await slider.dispatchEvent("change");

    const metrics = await page.evaluate(() => {
      const rootStyle = getComputedStyle(document.documentElement);
      const uiOpacity = Number.parseFloat(rootStyle.getPropertyValue("--ui-opacity").trim());

      const alphaOf = (selector: string) => {
        const el = document.querySelector(selector);
        if (!el) return null;
        const bg = getComputedStyle(el).backgroundColor;
        const m = bg.match(/rgba?\([^,]+,[^,]+,[^,]+(?:,\s*([0-9.]+))?\)/);
        return m ? (m[1] ? Number.parseFloat(m[1]) : 1) : null;
      };

      return {
        uiOpacity,
        navbarAlpha: alphaOf("header"),
        drawerAlpha: alphaOf('[role="dialog"]'),
        playerAlpha: alphaOf(".ipod-chassis"),
        panelAlpha: alphaOf(".fq-surface, .panel"),
      };
    });

    expect(metrics.uiOpacity).toBeLessThan(0.75);
    expect(metrics.navbarAlpha).not.toBeNull();
    expect(metrics.navbarAlpha!).toBeLessThan(0.9);
    expect(metrics.drawerAlpha).not.toBeNull();
    expect(metrics.drawerAlpha!).toBeLessThan(0.9);
    expect(metrics.playerAlpha).not.toBeNull();
    expect(metrics.playerAlpha!).toBeLessThan(0.9);
    expect(metrics.panelAlpha).not.toBeNull();
    expect(metrics.panelAlpha!).toBeLessThan(0.9);
  });

  test("--ui-radius y --ui-radius-media afectan contenedores, botones, portadas, miniaturas y avatares", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();

    const cornerSlider = page.locator("#fq-corner-radius");
    await cornerSlider.fill("85");
    await cornerSlider.dispatchEvent("input");
    await cornerSlider.dispatchEvent("change");

    const mediaSlider = page.locator("#fq-media-radius");
    await mediaSlider.fill("75");
    await mediaSlider.dispatchEvent("input");
    await mediaSlider.dispatchEvent("change");

    const radii = await page.evaluate(() => {
      const rootStyle = getComputedStyle(document.documentElement);
      const uiRadius = Number.parseFloat(rootStyle.getPropertyValue("--ui-radius"));
      const uiRadiusMedia = Number.parseFloat(rootStyle.getPropertyValue("--ui-radius-media"));
      const playerRadius = Number.parseFloat(getComputedStyle(document.querySelector(".ipod-chassis")!).borderTopLeftRadius);
      const mediaEl = document.querySelector('[data-ui-media="true"]');
      const mediaRadius = mediaEl ? Number.parseFloat(getComputedStyle(mediaEl).borderTopLeftRadius) : null;
      return { uiRadius, uiRadiusMedia, playerRadius, mediaRadius };
    });

    expect(radii.uiRadius).toBeGreaterThanOrEqual(18);
    expect(radii.uiRadiusMedia).toBeGreaterThanOrEqual(14);
    expect(radii.playerRadius).toBeGreaterThanOrEqual(18);
    if (radii.mediaRadius !== null) {
      expect(radii.mediaRadius).toBeGreaterThanOrEqual(14);
    }
  });

  test("data-font-preset (Serifa) es independiente de data-theme, soporta reset y persiste sin FOUC", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();

    const drawer = page.getByRole("dialog", { name: /Selector de temas Nostalgia UI/i });
    await drawer.getByRole("button", { name: /Windows 95 \(Ixtapita\)/i }).click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "windows-95");

    const fontSelect = page.locator("#serifa-font-preset");
    await fontSelect.selectOption("framer");

    await expect(page.locator("html")).toHaveAttribute("data-theme", "windows-95");
    await expect(page.locator("html")).toHaveAttribute("data-font-preset", "framer");

    // Recarga: debe persistir sin FOUC
    await page.reload();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "windows-95");
    await expect(page.locator("html")).toHaveAttribute("data-font-preset", "framer");

    // Reset de tipografía cruzada sin cambiar data-theme
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();
    await page.getByRole("button", { name: /Restablecer tipografía/i }).click();
    await expect(page.locator("html")).toHaveAttribute("data-theme", "windows-95");
    await expect(page.locator("html")).toHaveAttribute("data-font-preset", "theme-default");
  });

  test("controles de Fractal (24 cristales) y Bokeh (7 modos) actualizan atributos en raíz", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();

    const fractalSelect = page.locator("#fractal-glass-select");
    await expect(fractalSelect.locator("option")).toHaveCount(24);
    await fractalSelect.selectOption("diacroico");

    const bokehSelect = page.locator("#bokeh-mode-select");
    await expect(bokehSelect.locator("option")).toHaveCount(7);
    await bokehSelect.selectOption("de-lente");

    await expect(page.locator("html")).toHaveAttribute("data-fractal-glass", "diacroico");
    await expect(page.locator("html")).toHaveAttribute("data-bokeh-mode", "de-lente");
  });
});
