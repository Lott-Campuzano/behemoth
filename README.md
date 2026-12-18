# Behemoth (`@lott-campuzano/behemoth`)

Programa automatizado de pruebas de **La Freqüencia**: Playwright E2E multi-pantalla (`1440px`, `768px`, `375px`), contraste dual **WCAG 2.1 AA + APCA**, verificación de controles globales (`--ui-opacity`, `--ui-radius`, `--ui-radius-media`, `data-font-preset`) y compuerta de calidad/seguridad ISO/IEC 25010 & 27001.

> **Regla estricta de versionado:** `behemoth` es independiente y **no hereda la numeración de versiones ni releases de La Freqüencia**.

---

## Instalación con Wrench

```bash
wrench install behemoth
```

## Suites incluidas

- [`playwright.config.ts`](./playwright.config.ts): proyectos `desktop-1440`, `tablet-768` y `mobile-375`, autodetección de Google Chrome / Chromium y `BASE_URL` configurable.
- [`tests/customizer-globals.spec.ts`](./tests/customizer-globals.spec.ts):
  - Presencia de los **30 presets canónicos** (incluyendo reemplazos `Nintendo Wii (Metepec)`, `Nintendo GameCube (Ixtapan)`, `Xbox Original (1ra Gen) (Toluca)` y desambiguaciones `BeOS (Acapulco)` y `webOS Palm (Madero)`).
  - Alcance real de `--ui-opacity` en `navbar`, `drawer`, `modal`, `cards`, `paneles` y `reproductor`.
  - Alcance real de `--ui-radius` y `--ui-radius-media` en botones, contenedores, portadas, miniaturas, fotos, avatares y embeds.
  - Independencia total de `data-font-preset` (Serifa) respecto a `data-theme`, botón reset y persistencia sin FOUC.
  - Controles de **Fractal** (24 cristales) y **Bokeh** (7 modos).
- [`tests/a11y-contrast.spec.ts`](./tests/a11y-contrast.spec.ts):
  - Contraste computado real **WCAG 2.1 AA (`>= 4.5:1`)** y **APCA (`|Lc| >= 60`)** en modo Claro y Oscuro.
  - Alerta y modo seguridad **Pigmento** ante transparencia extrema.
  - `skip-link`, `Escape`, foco visible y cero desbordamiento horizontal multi-pantalla.
- [`tests/behemoth-contract.test.ts`](./tests/behemoth-contract.test.ts): verificación offline rápida de configuración, cobertura de specs y aislamiento de versiones.

## Ejecución

```bash
# Verificación de contratos offline (Node 22+)
npm test

# Suite E2E completa contra La Freqüencia en ejecución
BASE_URL=http://127.0.0.1:3000 npm run test:e2e
```

## Licencia

MIT — Lott-Campuzano.
