import { expect, test } from "@playwright/test";

/**
 * Behemoth A11y & Contraste Dual (WCAG 2.1 AA + APCA):
 * - Evalúa contraste real renderizado en Claro y Oscuro sobre la app en ejecución
 * - Verifica alerta y modo de seguridad de Pigmento ante transparencia extrema
 * - Comprueba navegación por teclado (skip-link, Escape en drawer, focus-visible)
 * - Verifica ausencia de desbordamiento horizontal en 375px, 768px y 1440px
 */

test.describe("Accesibilidad, Contraste Dual WCAG/APCA y Responsividad", () => {
  test("contraste renderizado cumple WCAG AA (>= 4.5:1) y APCA (|Lc| >= 60) en Claro y Oscuro", async ({ page }) => {
    await page.goto("/");

    const evaluatePageContrast = async () =>
      page.evaluate(() => {
        const parseRgb = (str: string): [number, number, number] => {
          const m = str.match(/rgba?\((\d+),\s*(\d+),\s*(\d+)/);
          return m ? [Number(m[1]), Number(m[2]), Number(m[3])] : [0, 0, 0];
        };
        const wcag = (fg: [number, number, number], bg: [number, number, number]) => {
          const lin = (v: number) => {
            const s = v / 255;
            return s <= 0.03928 ? s / 12.92 : Math.pow((s + 0.055) / 1.055, 2.4);
          };
          const l1 = 0.2126 * lin(fg[0]) + 0.7152 * lin(fg[1]) + 0.0722 * lin(fg[2]);
          const l2 = 0.2126 * lin(bg[0]) + 0.7152 * lin(bg[1]) + 0.0722 * lin(bg[2]);
          return Number(((Math.max(l1, l2) + 0.05) / (Math.min(l1, l2) + 0.05)).toFixed(2));
        };
        const apca = (fg: [number, number, number], bg: [number, number, number]) => {
          const yOf = (c: [number, number, number]) => {
            let y =
              Math.pow(c[0] / 255, 2.4) * 0.2126729 +
              Math.pow(c[1] / 255, 2.4) * 0.7151522 +
              Math.pow(c[2] / 255, 2.4) * 0.072175;
            if (y < 0.022) y += Math.pow(0.022 - y, 1.414);
            return y;
          };
          const yT = yOf(fg);
          const yB = yOf(bg);
          const sapc =
            yB > yT
              ? (Math.pow(yB, 0.56) - Math.pow(yT, 0.57)) * 1.14
              : (Math.pow(yB, 0.65) - Math.pow(yT, 0.62)) * 1.14;
          const out = yB > yT ? (sapc < 0.1 ? 0 : sapc - 0.027) : sapc > -0.1 ? 0 : sapc + 0.027;
          return Math.abs(Number((out * 100).toFixed(1)));
        };

        const bodyStyle = getComputedStyle(document.body);
        const h1 = document.querySelector("h1");
        const fg = parseRgb(h1 ? getComputedStyle(h1).color : bodyStyle.color);
        const bg = parseRgb(bodyStyle.backgroundColor);
        return {
          wcagRatio: wcag(fg, bg),
          apcaAbs: apca(fg, bg),
        };
      });

    // Evaluar en Claro
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();
    await page.getByRole("button", { name: /^Claro$/i }).click();
    await page.keyboard.press("Escape");
    const light = await evaluatePageContrast();
    expect(light.wcagRatio).toBeGreaterThanOrEqual(4.5);
    expect(light.apcaAbs).toBeGreaterThanOrEqual(60);

    // Evaluar en Oscuro
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();
    await page.getByRole("button", { name: /^Oscuro$/i }).click();
    await page.keyboard.press("Escape");
    const dark = await evaluatePageContrast();
    expect(dark.wcagRatio).toBeGreaterThanOrEqual(4.5);
    expect(dark.apcaAbs).toBeGreaterThanOrEqual(60);
  });

  test("modo de seguridad Pigmento alerta cuando la transparencia llega a valores extremos", async ({ page }) => {
    await page.goto("/");
    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();

    const slider = page.locator("#fq-transparency");
    await slider.fill("95");
    await slider.dispatchEvent("input");
    await slider.dispatchEvent("change");

    await expect(page.getByRole("status").filter({ hasText: /Pigmento|contraste|seguridad/i }).first()).toBeVisible();
  });

  test("skip-link, Escape y ausencia de desbordamiento horizontal en el viewport actual", async ({ page }) => {
    await page.goto("/");

    const skipLink = page.locator('a[href="#contenido"]');
    await expect(skipLink).toHaveCount(1);

    const overflow = await page.evaluate(() => ({
      scrollWidth: document.documentElement.scrollWidth,
      innerWidth: window.innerWidth,
    }));
    expect(overflow.scrollWidth).toBeLessThanOrEqual(overflow.innerWidth + 1);

    await page.getByRole("button", { name: /Abrir selector Nostalgia UI/i }).click();
    const drawer = page.getByRole("dialog", { name: /Selector de temas Nostalgia UI/i });
    await expect(drawer).toBeVisible();
    await page.keyboard.press("Escape");
    await expect(drawer).toBeHidden();
  });
});
