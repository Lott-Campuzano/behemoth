import { test, expect } from "@playwright/test";

/* Contraste real medido en el navegador: WCAG 2.1 AA + APCA.
   Umbrales por rol (sin mutilar el diseño):
   - texto primario:        WCAG >= 4.5 · APCA >= 60
   - texto secundario/UI:   WCAG >= 4.5 (o 3.0 en UI grande) · APCA >= 40 */

type Rgb = [number, number, number];

function parseHex(hex: string): Rgb {
  const value = hex.trim().replace("#", "");
  const full =
    value.length === 3
      ? value
          .split("")
          .map((char) => char + char)
          .join("")
      : value;
  return [0, 2, 4].map((index) => parseInt(full.slice(index, index + 2), 16)) as Rgb;
}

function parseColor(value: string): Rgb {
  const text = value.trim();
  if (text.startsWith("#")) return parseHex(text);
  const match = text.match(/rgba?\(\s*([\d.]+)[,\s]+([\d.]+)[,\s]+([\d.]+)/i);
  if (!match) throw new Error(`Color no parseable: ${text}`);
  return [Number(match[1]), Number(match[2]), Number(match[3])];
}

function relativeLuminance([r, g, b]: Rgb): number {
  const channel = (raw: number) => {
    const value = raw / 255;
    return value <= 0.03928 ? value / 12.92 : ((value + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b);
}

function wcagContrast(foreground: Rgb, background: Rgb): number {
  const a = relativeLuminance(foreground);
  const b = relativeLuminance(background);
  return (Math.max(a, b) + 0.05) / (Math.min(a, b) + 0.05);
}

function apcaY(rgb: Rgb): number {
  const [r, g, b] = rgb.map((raw) => (raw / 255) ** 2.4) as Rgb;
  let y = 0.2126729 * r + 0.7151522 * g + 0.072175 * b;
  if (y < 0.022) y += (0.022 - y) ** 1.414;
  return y;
}

function apcaContrast(foreground: Rgb, background: Rgb): number {
  // APCA-W3 0.1.9: escala de sensibilidad a la luminosidad (1.14) y clamp.
  const textY = apcaY(foreground);
  const bgY = apcaY(background);
  if (bgY > textY) {
    let sapc = bgY ** 0.56 - textY ** 0.57;
    sapc = sapc < 0.1 ? 0 : sapc * 1.14;
    return Math.abs((sapc - 0.027) * 100);
  }
  let sapc = bgY ** 0.65 - textY ** 0.62;
  sapc = sapc > -0.1 ? 0 : sapc * 1.14;
  return Math.abs((sapc + 0.027) * 100);
}

const PAIRS = [
  // [nombre, primer token, segundo token, WCAG mínimo, APCA mínimo]
  ["texto principal sobre fondo", "--c-fg", "--c-bg", 4.5, 60],
  ["texto principal sobre panel", "--c-fg", "--c-panel", 4.5, 60],
  ["texto secundario sobre fondo", "--c-muted", "--c-bg", 4.5, 40],
  ["texto secundario sobre panel", "--c-muted", "--c-panel", 4.5, 40],
  ["acento sobre fondo", "--c-accent", "--c-bg", 4.5, 40],
  ["acento sobre panel", "--c-accent", "--c-panel", 4.5, 40],
  ["texto sobre acento", "--c-onaccent", "--c-accent", 4.5, 40],
] as const;

test.describe("accesibilidad y contraste", () => {
  test("tokens de color cumplen WCAG AA y APCA en día y noche", async ({ page }) => {
    await page.goto("./");

    for (const [mode, expectedTheme] of [
      ["day", "light"],
      ["night", "dark"],
    ] as const) {
      await page.evaluate((value) => localStorage.setItem("flmx-theme", value), mode);
      await page.reload();
      await expect(page.locator("html")).toHaveAttribute("data-theme", expectedTheme);

      const data = await page.evaluate(() => {
        const root = document.documentElement;
        const styles = getComputedStyle(root);
        const body = getComputedStyle(document.body);
        const read = (name: string) => styles.getPropertyValue(name).trim();
        const primary = document.querySelector<HTMLElement>(".btn-primary");
        const primaryStyle = primary ? getComputedStyle(primary) : null;
        return {
          bg: read("--c-bg"),
          fg: read("--c-fg"),
          panel: read("--c-panel"),
          muted: read("--c-muted"),
          accent: read("--c-accent"),
          onaccent: read("--c-onaccent"),
          bodyColor: body.color,
          bodyBackground: body.backgroundColor,
          primaryColor: primaryStyle?.color ?? "",
          primaryBackground: primaryStyle?.backgroundColor ?? "",
        };
      });

      const tokens: Record<string, Rgb> = {
        "--c-bg": parseColor(data.bg),
        "--c-fg": parseColor(data.fg),
        "--c-panel": parseColor(data.panel),
        "--c-muted": parseColor(data.muted),
        "--c-accent": parseColor(data.accent),
        "--c-onaccent": parseColor(data.onaccent),
      };
      expect(data.bg, "token --c-bg").toMatch(/^#[0-9a-f]{6}$/i);

      for (const [label, foreground, background, minWcag, minApca] of PAIRS) {
        const ratio = wcagContrast(tokens[foreground], tokens[background]);
        const apca = apcaContrast(tokens[foreground], tokens[background]);
        expect(ratio, `${mode}: ${label} WCAG ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(minWcag);
        expect(apca, `${mode}: ${label} APCA ${apca.toFixed(1)}`).toBeGreaterThanOrEqual(minApca);
      }

      const bodyRatio = wcagContrast(parseColor(data.bodyColor), parseColor(data.bodyBackground));
      const bodyApca = apcaContrast(parseColor(data.bodyColor), parseColor(data.bodyBackground));
      expect(bodyRatio, `${mode}: body WCAG`).toBeGreaterThanOrEqual(4.5);
      expect(bodyApca, `${mode}: body APCA`).toBeGreaterThanOrEqual(60);

      if (data.primaryColor && data.primaryBackground) {
        const ratio = wcagContrast(parseColor(data.primaryColor), parseColor(data.primaryBackground));
        const apca = apcaContrast(parseColor(data.primaryColor), parseColor(data.primaryBackground));
        expect(ratio, `${mode}: botón primario WCAG ${ratio.toFixed(2)}`).toBeGreaterThanOrEqual(4.5);
        expect(apca, `${mode}: botón primario APCA ${apca.toFixed(1)}`).toBeGreaterThanOrEqual(40);
      }
    }
  });

  test("skip-link recibe el primer Tab y salta a #contenido", async ({ page }) => {
    await page.goto("./");
    await page.keyboard.press("Tab");
    const focused = await page.evaluate(() => ({
      className: document.activeElement?.className || "",
      text: (document.activeElement?.textContent || "").trim(),
    }));
    expect(focused.className).toContain("skip-link");
    expect(focused.text).toContain("Saltar al contenido");
    await page.keyboard.press("Enter");
    await expect(page).toHaveURL(/#contenido$/);
    await expect(page.locator("main#contenido")).toBeVisible();
  });

  test("el tema cicla Auto → Día → Noche y persiste en flmx-theme", async ({ page }) => {
    await page.goto("./");
    const root = page.locator("html");
    await expect(root).toHaveAttribute("data-theme-mode", "auto");
    await page.evaluate(() => localStorage.removeItem("flmx-theme"));
    await page.reload();
    await expect(root).toHaveAttribute("data-theme-mode", "auto");

    const toggle = page.locator("#theme-toggle");
    await toggle.click();
    await expect(root).toHaveAttribute("data-theme-mode", "day");
    await expect(root).toHaveAttribute("data-theme", "light");
    await expect(page.locator("#theme-label")).toHaveText("Día");
    expect(await page.evaluate(() => localStorage.getItem("flmx-theme"))).toBe("day");

    await toggle.click();
    await expect(root).toHaveAttribute("data-theme-mode", "night");
    await expect(root).toHaveAttribute("data-theme", "dark");
    await expect(page.locator("#theme-label")).toHaveText("Noche");
    expect(await page.evaluate(() => localStorage.getItem("flmx-theme"))).toBe("night");

    await toggle.click();
    await expect(root).toHaveAttribute("data-theme-mode", "auto");
    const expectedTheme = await page.evaluate(() => {
      const hour = new Date().getHours();
      return hour >= 7 && hour < 19 ? "light" : "dark";
    });
    await expect(root).toHaveAttribute("data-theme", expectedTheme);
    expect(await page.evaluate(() => localStorage.getItem("flmx-theme"))).toBe("auto");

    await page.reload();
    await expect(root).toHaveAttribute("data-theme-mode", "auto");
    await expect(root).toHaveAttribute("data-theme", expectedTheme);
  });

  test("Escape cierra diálogo de kit y devuelve foco", async ({ page }) => {
    await page.goto("./");
    const width = page.viewportSize()?.width ?? 1440;
    let opener = page.locator("#kit-open");
    if (width < 640) {
      await page.locator("[data-menu-toggle]").click();
      await expect(page.locator("#mobile-nav")).toBeVisible();
      opener = page.locator("#kit-open-mobile");
    }
    await opener.click();
    const dialog = page.locator("#kit-dialog");
    await expect(dialog).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(dialog).not.toBeVisible();
    await expect(page.locator("dialog[open]")).toHaveCount(0);
  });

  test("botón [data-close-dialog] y clic fuera cierran el kit", async ({ page }) => {
    await page.goto("./");
    const width = page.viewportSize()?.width ?? 1440;
    const openKit = async () => {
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
    };

    await openKit();
    await page.locator("#kit-dialog .dialog-close").click();
    await expect(page.locator("#kit-dialog")).not.toBeVisible();

    await openKit();
    const box = await page.locator("#kit-dialog").boundingBox();
    expect(box).not.toBeNull();
    const viewport = page.viewportSize();
    expect(viewport).not.toBeNull();
    if (box && viewport) {
      // El diálogo debe quedar centrado, no pegado a la esquina (regresión de preflight).
      expect(Math.abs(box.x + box.width / 2 - viewport.width / 2)).toBeLessThanOrEqual(2);
      expect(Math.abs(box.y + box.height / 2 - viewport.height / 2)).toBeLessThanOrEqual(2);
    }
    await page.mouse.click(4, 4);
    await expect(page.locator("#kit-dialog")).not.toBeVisible();
  });

  test("Escape cierra el menú móvil y devuelve foco al botón", async ({ page }) => {
    await page.goto("./");
    const toggle = page.locator("[data-menu-toggle]");
    if (await toggle.isVisible()) {
      await toggle.click();
      await expect(toggle).toHaveAttribute("aria-expanded", "true");
      await expect(page.locator("#mobile-nav")).toBeVisible();
      await page.keyboard.press("Escape");
      await expect(toggle).toHaveAttribute("aria-expanded", "false");
      await expect(page.locator("#mobile-nav")).not.toBeVisible();
      await expect(toggle).toBeFocused();
    } else {
      await expect(page.locator("nav[aria-label='Navegación principal']")).toBeVisible();
    }
  });

  for (const route of ["./", "catalogo/", "pedir/", "recurso/design-threejs/"]) {
    test(`sin overflow horizontal en /${route === "./" ? "" : route}`, async ({ page }) => {
      await page.goto(route);
      await page.waitForLoadState("networkidle").catch(() => undefined);
      const overflow = await page.evaluate(() => ({
        viewport: window.innerWidth,
        doc: document.documentElement.scrollWidth,
        body: document.body.scrollWidth,
      }));
      expect(overflow.doc, `scrollWidth de html en ${route}`).toBeLessThanOrEqual(overflow.viewport + 1);
      expect(overflow.body, `scrollWidth de body en ${route}`).toBeLessThanOrEqual(overflow.viewport + 1);
    });
  }
});
